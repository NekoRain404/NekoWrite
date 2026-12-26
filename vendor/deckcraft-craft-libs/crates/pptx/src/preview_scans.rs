//! Category scans over loaded XML and relationships for the strict preview audit.

use std::collections::HashMap;

use craft_drawingml::chart::write::sidecar_part;
use craft_drawingml::xmlx;
use craft_opc::Rels;
use craft_xml::{El, Local};

use crate::Error;
use crate::preview_limits::Audit;
use crate::preview_parts::{TAG_PAIR_COST, chart_layout_is_modeled, count_chart_slots, keepable, norm, require_dir};

impl Audit<'_> {
    pub(crate) fn reject_if_external(&self, rel: &craft_opc::Rel, owner: &str) -> Result<(), Error> {
        if rel.external {
            return Err(Error::Unsupported(format!("external relationship {} from {owner} is not allowed in preview", rel.kind())));
        }
        Ok(())
    }

    pub(crate) fn scan_tags(&mut self, root: &El, rels: &Rels) -> Result<(), Error> {
        fn walk(el: &El, rels: &Rels, audit: &mut Audit<'_>) -> Result<(), Error> {
            if el.local() == "custDataLst" {
                for tags in el.children(Local("tags")).take(100) {
                    let Some(rid) = tags.attr_local("r:id") else { continue };
                    let Some(rel) = rels.by_id(rid) else { continue };
                    audit.reject_if_external(rel, "tags")?;
                    require_dir(&rel.target, "ppt/tags/")?;
                    audit.add_tag_part(&rel.target);
                    if let Some(doc) = audit.pkg.xml(&rel.target) {
                        for tag in doc.root.children(Local("tag")).take(10_000) {
                            let Some(name) = tag.attr_local("name") else { continue };
                            let val = tag.attr_local("val").unwrap_or("");
                            let n = audit.tag_bytes.saturating_add(TAG_PAIR_COST + name.len() + val.len());
                            if n > audit.limits.max_tag_bytes {
                                return Err(Error::Limit("tags".into()));
                            }
                            audit.tag_bytes = n;
                        }
                    }
                    if audit.tag_bytes > audit.limits.max_tag_bytes {
                        return Err(Error::Limit("tags".into()));
                    }
                }
            }
            for child in el.elements() {
                walk(child, rels, audit)?;
            }
            Ok(())
        }
        walk(root, rels, self)
    }

    pub(crate) fn scan_fonts(&mut self, pres: &El, rels: &Rels) -> Result<(), Error> {
        let Some(list) = pres.child(Local("embeddedFontLst")) else { return Ok(()) };
        for e in list.children(Local("embeddedFont")) {
            for slot in ["regular", "bold", "italic", "boldItalic"] {
                let Some(id) = e.child(Local(slot)).and_then(|s| s.attr_local("r:id")) else { continue };
                let Some(rel) = rels.by_id(id) else { continue };
                self.reject_if_external(rel, "embeddedFont")?;
                require_dir(&rel.target, "ppt/fonts/")?;
                self.add_font(&rel.target)?;
            }
        }
        Ok(())
    }

    pub(crate) fn scan_chart_refs(&mut self, root: &El, rels: &Rels) -> Result<(), Error> {
        fn walk(el: &El, rels: &Rels, audit: &mut Audit<'_>) -> Result<(), Error> {
            if el.local() == "chart"
                && let Some(rid) = el.attr_local("r:id")
                && let Some(rel) = rels.by_id(rid)
            {
                audit.reject_if_external(rel, "chart")?;
                let key = require_dir(&rel.target, "ppt/charts/")?;
                if let Some(bytes) = audit.pkg.get(&rel.target) {
                    audit.chart_bytes = audit.chart_bytes.saturating_add(bytes.len());
                    if audit.chart_bytes > audit.limits.max_chart_decode_bytes {
                        return Err(Error::Limit("chart decode bytes".into()));
                    }
                    let points = if let Some(points) = audit.chart_points_cache.get(&key) {
                        *points
                    } else {
                        let points = audit.pkg.xml(&rel.target).map(|doc| count_chart_slots(&doc.root)).unwrap_or(0);
                        audit.chart_points_cache.insert(key.clone(), points);
                        points
                    };
                    audit.chart_points = audit.chart_points.saturating_add(points);
                    if audit.chart_points > audit.limits.max_chart_points {
                        return Err(Error::Limit("chart points".into()));
                    }
                    if audit.chart_checked.insert(key.clone()) {
                        let stats = audit.chart_sidecar_stats(&key)?;
                        audit.chart_sidecars.insert(key.clone(), stats);
                    }
                    if let Some((parts, bytes)) = audit.chart_sidecars.get(&key) {
                        audit.kept_parts = audit.kept_parts.saturating_add(*parts);
                        audit.kept_bytes = audit.kept_bytes.saturating_add(*bytes);
                        if audit.kept_parts > audit.limits.max_kept_parts || audit.kept_bytes > audit.limits.max_kept_total_bytes {
                            return Err(Error::Limit("kept parts".into()));
                        }
                    }
                }
            }
            for child in el.elements() {
                walk(child, rels, audit)?;
            }
            Ok(())
        }
        walk(root, rels, self)
    }

    fn chart_sidecar_stats(&self, chart: &str) -> Result<(usize, usize), Error> {
        let mut parts = 0usize;
        let mut bytes = 0usize;
        let mut seen: HashMap<String, bool> = HashMap::from([(norm(chart), true)]);
        let chart_rels_path = craft_opc::rels_path(chart);
        if let Some(rels_bytes) = self.pkg.get(&chart_rels_path) {
            const CT_RELS: &str = "application/vnd.openxmlformats-package.relationships+xml";
            let rname = self.pkg.original_name(&chart_rels_path).unwrap_or(&chart_rels_path).trim_start_matches('/').to_string();
            parts = parts.saturating_add(1);
            bytes = bytes.saturating_add(rels_bytes.len().saturating_add(rname.len()).saturating_add(CT_RELS.len()));
            if parts > self.limits.max_kept_parts || bytes > self.limits.max_kept_total_bytes {
                return Err(Error::Limit("kept parts".into()));
            }
        }
        let rels = self.pkg.rels(chart);
        for rel in &rels.list {
            if rel.external {
                return Err(Error::Unsupported(format!("external chart relationship {} is not allowed in preview", rel.kind())));
            }
            if !safe_chart_rel(rel) {
                continue;
            }
            if self.copy_chart_part(&rel.target, &mut parts, &mut bytes, &mut seen, 0)? {
                bytes = bytes.saturating_add(rel.id.len() + rel.ty.len() + rel.target_raw.len() + rel.target.len());
                if parts > self.limits.max_kept_parts || bytes > self.limits.max_kept_total_bytes {
                    return Err(Error::Limit("kept parts".into()));
                }
            }
        }
        Ok((parts, bytes))
    }

    fn copy_chart_part(
        &self,
        part: &str,
        parts: &mut usize,
        bytes: &mut usize,
        seen: &mut HashMap<String, bool>,
        depth: usize,
    ) -> Result<bool, Error> {
        if depth > 8 || *parts >= 256 {
            return Ok(false);
        }
        let key = norm(part);
        if let Some(&ok) = seen.get(&key) {
            return Ok(ok);
        }
        if !sidecar_part(part) {
            seen.insert(key, false);
            return Ok(false);
        }
        let Some(data) = self.pkg.get(part) else {
            seen.insert(key, false);
            return Ok(false);
        };
        let name = self.pkg.original_name(part).unwrap_or(part).trim_start_matches('/').to_string();
        if !sidecar_part(&name) {
            seen.insert(key, false);
            return Ok(false);
        }
        let content_type = self.pkg.content_type(part).unwrap_or_default();
        *parts = parts.saturating_add(1);
        *bytes = bytes.saturating_add(data.len().saturating_add(name.len()).saturating_add(content_type.len()));
        if *parts > self.limits.max_kept_parts || *bytes > self.limits.max_kept_total_bytes {
            return Err(Error::Limit("kept parts".into()));
        }
        seen.insert(key, true);
        let rp = craft_opc::rels_path(part);
        if sidecar_part(&rp)
            && seen.get(&norm(&rp)).is_none()
            && let Some(rels_bytes) = self.pkg.get(&rp)
        {
            const CT_RELS: &str = "application/vnd.openxmlformats-package.relationships+xml";
            seen.insert(norm(&rp), true);
            let rname = self.pkg.original_name(&rp).unwrap_or(&rp).trim_start_matches('/').to_string();
            *parts = parts.saturating_add(1);
            *bytes = bytes.saturating_add(rels_bytes.len().saturating_add(rname.len()).saturating_add(CT_RELS.len()));
            if *parts > self.limits.max_kept_parts || *bytes > self.limits.max_kept_total_bytes {
                return Err(Error::Limit("kept parts".into()));
            }
            let mut targets = Vec::new();
            for rel in self.pkg.rels(part).list {
                if rel.external {
                    return Err(Error::Unsupported(format!("external chart sidecar relationship {} is not allowed in preview", rel.kind())));
                }
                targets.push(rel.target);
            }
            for target in targets {
                let _ = self.copy_chart_part(&target, parts, bytes, seen, depth + 1)?;
            }
        }
        Ok(true)
    }

    fn frame_is_opaque(&mut self, frame: &El, rels: &Rels, depth: usize) -> bool {
        let Some(gd) = frame.path(&[Local("graphic"), Local("graphicData")]) else {
            return true;
        };
        if gd.child(Local("tbl")).is_some() {
            return false;
        }
        let uri = gd.attr_local("uri").unwrap_or("");
        if let Some(chart) = gd.child(Local("chart")) {
            let rid = chart.attr_local("r:id").unwrap_or("");
            if let Some(rel) = rels.by_id(rid).filter(|rel| !rel.external) {
                let key = norm(&rel.target);
                let chartex = uri.ends_with("/chartex");
                let modeled = if let Some(&modeled) = self.chart_modeled.get(&(key.clone(), chartex)) {
                    modeled
                } else if self.chart_checked.contains(&key) && self.pkg.get(&rel.target).is_some() {
                    // Chart budgets have already passed for this target. Inspect structure only:
                    // building the Chart model here would duplicate parser work before raw limits.
                    let modeled = self.pkg.xml(&rel.target).is_some_and(|mut doc| {
                        xmlx::resolve_mc(&mut doc.root);
                        chart_layout_is_modeled(&doc.root, chartex)
                    });
                    self.chart_modeled.insert((key, chartex), modeled);
                    modeled
                } else {
                    false
                };
                if modeled {
                    return false;
                }
            }
        }
        if uri.ends_with("/diagram") && self.diagram_is_modeled(gd, rels, depth) {
            return false;
        }
        true
    }

    pub(crate) fn scan_raw_xml(&mut self, root: &El, rels: &Rels, depth: usize) -> Result<(), Error> {
        fn walk(el: &El, rels: &Rels, audit: &mut Audit<'_>, depth: usize) -> Result<(), Error> {
            if matches!(el.local(), "extLst" | "scene3d" | "sp3d") {
                audit.add_raw_len(el.to_xml().len())?;
            } else if el.local() == "graphicFrame" && audit.frame_is_opaque(el, rels, depth) {
                audit.add_raw_len(el.to_xml().len())?;
            }
            let next = if el.local() == "grpSp" { depth.saturating_add(1) } else { depth };
            for child in el.elements() {
                walk(child, rels, audit, next)?;
            }
            Ok(())
        }
        walk(root, rels, self, depth)
    }

    pub(crate) fn add_kept_from_rels(&mut self, owner: &str, rel: &craft_opc::Rel) -> Result<(), Error> {
        let name = rel.target.as_str();
        if !keepable(name) {
            return Err(Error::Malformed(format!("kept relationship target {name} is outside allowed kept parts")));
        }
        self.add_kept_part(name)?;
        let rp = craft_opc::rels_path(name);
        if let Some(rel_bytes) = self.pkg.get(&rp) {
            self.add_kept_name(&rp, rel_bytes.len())?;
            let sub_rels = self.pkg.rels(name);
            for sub in &sub_rels.list {
                if sub.external {
                    return Err(Error::Unsupported(format!("external kept relationship {} is not allowed in preview", sub.kind())));
                }
                if !keepable(&sub.target) {
                    return Err(Error::Malformed(format!("kept sub-relationship target {} is outside allowed kept parts", sub.target)));
                }
                self.add_kept_part(&sub.target)?;
            }
        }
        let _ = owner;
        Ok(())
    }

    fn add_kept_part(&mut self, name: &str) -> Result<(), Error> {
        if let Some(bytes) = self.pkg.get(name) {
            self.add_kept_name(name, bytes.len())?;
        }
        Ok(())
    }

    fn add_kept_name(&mut self, name: &str, bytes: usize) -> Result<(), Error> {
        let key = norm(name);
        if !self.kept_seen.insert(key) {
            return Ok(());
        }
        self.kept_parts = self.kept_parts.saturating_add(1);
        self.kept_bytes = self.kept_bytes.saturating_add(bytes);
        if self.kept_parts > self.limits.max_kept_parts || self.kept_bytes > self.limits.max_kept_total_bytes {
            return Err(Error::Limit("kept parts".into()));
        }
        Ok(())
    }

    pub(crate) fn add_raw_part(&mut self, name: &str) -> Result<(), Error> {
        let key = norm(name);
        if self.raw_seen.insert(key)
            && let Some(bytes) = self.pkg.get(name)
        {
            self.add_raw_len(bytes.len())?;
        }
        Ok(())
    }

    pub(crate) fn add_raw_len(&mut self, len: usize) -> Result<(), Error> {
        self.raw_bytes = self.raw_bytes.saturating_add(len);
        if self.raw_bytes > self.limits.max_raw_bytes {
            return Err(Error::Limit("raw model bytes".into()));
        }
        Ok(())
    }
}

fn safe_chart_rel(rel: &craft_opc::Rel) -> bool {
    [&rel.id, &rel.ty, &rel.target_raw]
        .iter()
        .all(|s| !s.is_empty() && s.len() <= 4096 && !s.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '\'')))
}
