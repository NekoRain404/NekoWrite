//! SmartArt diagram budget and opacity audit, cached once per part target.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use craft_drawingml::xmlx;
use craft_opc::Rels;
use craft_xml::{El, Local};

use crate::Error;
use crate::package::{Doc, Package};
use crate::preview_limits::Audit;
use crate::preview_parts::{Role, norm};

/// Cached SmartArt parsing results. Data/drawings are parsed at most once per part target;
/// `budgeted` only holds `(data, drawing)` pairs whose reference bytes passed the budget.
#[derive(Default)]
pub(crate) struct DiagramAudit {
    pub(crate) bytes: usize,
    pub(crate) data: HashMap<String, Option<Arc<Doc>>>,
    pub(crate) drawings: HashMap<String, Option<Arc<Doc>>>,
    pub(crate) budgeted: HashSet<(String, String)>,
    pub(crate) modeled: HashMap<(String, String), bool>,
    pub(crate) drawing_paths: HashSet<String>,
    /// Parser shape-tree depth for the drawing document's `spTree` children (`outer depth + 1`).
    pub(crate) drawing_depth: HashMap<String, usize>,
}

impl Audit<'_> {
    pub(crate) fn load_process_doc(&mut self, path: &str, role: Role, rels: &Rels) -> Option<Arc<Doc>> {
        if role == Role::Diagram {
            let key = norm(path);
            return if self.diagrams.drawing_paths.contains(&key) { self.diagram_drawing_doc(path) } else { self.diagram_data_doc(path) };
        }
        let mut doc = self.pkg.xml(path)?;
        if role.shape_doc() {
            crate::read::resolve_loaded_mc(&mut doc, rels);
        }
        Some(Arc::new(doc))
    }

    pub(crate) fn diagram_part_scan_depth(&self, path: &str) -> usize {
        let key = norm(path);
        if !self.diagrams.drawing_paths.contains(&key) {
            return 0;
        }
        // Unknown outer depth: treat as past the SmartArt depth limit so inner frames count raw.
        self.diagrams.drawing_depth.get(&key).copied().unwrap_or(9)
    }

    pub(crate) fn scan_diagram_refs(&mut self, root: &El, rels: &Rels, depth: usize) -> Result<(), Error> {
        fn walk(el: &El, rels: &Rels, audit: &mut Audit<'_>, depth: usize) -> Result<(), Error> {
            if el.local() == "graphicFrame"
                && let Some(gd) = diagram_data(el)
            {
                audit.count_diagram_ref(gd, rels, depth)?;
            }
            let next = if el.local() == "grpSp" { depth.saturating_add(1) } else { depth };
            for child in el.elements() {
                walk(child, rels, audit, next)?;
            }
            Ok(())
        }
        walk(root, rels, self, depth)
    }

    fn count_diagram_ref(&mut self, gd: &El, rels: &Rels, depth: usize) -> Result<(), Error> {
        // The parser returns before touching the diagram when the shape tree is too deep.
        if depth > 8 {
            return Ok(());
        }
        let Some(rel_ids) = gd.child(Local("relIds")) else { return Ok(()) };
        let Some(dm) = rels.by_id(rel_ids.attr_local("r:dm").unwrap_or("")) else { return Ok(()) };
        if dm.external {
            return Ok(());
        }
        let data_bytes = self.pkg.get(&dm.target).map_or(0, |b| b.len());
        let before = self.diagrams.bytes;
        if before.saturating_add(data_bytes) > self.limits.max_diagram_decode_bytes {
            return Err(Error::Limit("diagram decode bytes".into()));
        }
        let data = self.diagram_data_doc(&dm.target);
        let mut total = before.saturating_add(data_bytes);
        let Some(data) = data else {
            self.diagrams.bytes = total;
            return Ok(());
        };
        let Some(drawing_id) = data.root.find(Local("dataModelExt")).and_then(|x| x.attr_local("relId")) else {
            self.diagrams.bytes = total;
            return Ok(());
        };
        let Some(rel) = rels.by_id(drawing_id).filter(|r| !r.external) else {
            self.diagrams.bytes = total;
            return Ok(());
        };
        let drawing_bytes = self.pkg.get(&rel.target).map_or(0, |b| b.len());
        total = total.saturating_add(drawing_bytes);
        if total > self.limits.max_diagram_decode_bytes {
            return Err(Error::Limit("diagram decode bytes".into()));
        }
        self.diagrams.bytes = total;
        let data_key = norm(&dm.target);
        let drawing_key = norm(&rel.target);
        let base = depth.saturating_add(1);
        self.diagrams.drawing_depth.entry(drawing_key.clone()).and_modify(|d| *d = (*d).max(base)).or_insert(base);
        self.diagrams.budgeted.insert((data_key, drawing_key));
        Ok(())
    }

    fn diagram_data_doc(&mut self, target: &str) -> Option<Arc<Doc>> {
        let key = norm(target);
        if let Some(cached) = self.diagrams.data.get(&key) {
            return cached.clone();
        }
        crate::note_preview_diagram_data_parse();
        let doc = self.pkg.xml(target).map(Arc::new);
        self.diagrams.data.insert(key, doc.clone());
        doc
    }

    fn diagram_drawing_doc(&mut self, target: &str) -> Option<Arc<Doc>> {
        let key = norm(target);
        if let Some(cached) = self.diagrams.drawings.get(&key) {
            return cached.clone();
        }
        crate::note_preview_diagram_drawing_parse();
        let doc = self.pkg.xml(target).map(|mut doc| {
            xmlx::resolve_mc(&mut doc.root);
            Arc::new(doc)
        });
        self.diagrams.drawings.insert(key, doc.clone());
        doc
    }

    pub(crate) fn diagram_is_modeled(&mut self, gd: &El, rels: &Rels, depth: usize) -> bool {
        if depth > 8 || gd.child(Local("tbl")).is_some() {
            return false;
        }
        let Some(rel_ids) = gd.child(Local("relIds")) else { return false };
        let Some(dm) = rels.by_id(rel_ids.attr_local("r:dm").unwrap_or("")).filter(|r| !r.external) else {
            return false;
        };
        let data_key = norm(&dm.target);
        let Some(data) = self.diagrams.data.get(&data_key).and_then(|doc| doc.clone()) else {
            return false;
        };
        let Some(drawing_id) = data.root.find(Local("dataModelExt")).and_then(|x| x.attr_local("relId")) else {
            return false;
        };
        let Some(drawing_rel) = rels.by_id(drawing_id).filter(|r| !r.external) else { return false };
        let pair = (data_key, norm(&drawing_rel.target));
        if !self.diagrams.budgeted.contains(&pair) {
            return false;
        }
        if let Some(&modeled) = self.diagrams.modeled.get(&pair) {
            return modeled;
        }
        let modeled = match self.diagram_drawing_doc(&drawing_rel.target) {
            None => false,
            Some(drawing) => {
                let drawing_rels = self.pkg.rels(&drawing_rel.target);
                if let Some(tree) = drawing.root.child(Local("spTree")) {
                    tree.elements().any(|e| match e.local() {
                        "sp" | "pic" | "grpSp" | "cxnSp" | "graphicFrame" => true,
                        "contentPart" => content_part_modeled(self.pkg, &drawing_rels, e),
                        "AlternateContent" => model_alternate_modeled(self.pkg, &drawing_rels, e),
                        _ => false,
                    })
                } else {
                    false
                }
            }
        };
        self.diagrams.modeled.insert(pair, modeled);
        modeled
    }
}

fn diagram_data(frame: &El) -> Option<&El> {
    let gd = frame.path(&[Local("graphic"), Local("graphicData")])?;
    if gd.child(Local("tbl")).is_some() {
        return None;
    }
    if gd.attr_local("uri").is_some_and(|uri| uri.ends_with("/diagram")) { Some(gd) } else { None }
}

fn model3d_rel(rel: &craft_opc::Rel) -> bool {
    !rel.external && (rel.kind() == "model3d" || rel.target.to_ascii_lowercase().ends_with(".glb"))
}

fn content_part_modeled(pkg: &Package, rels: &Rels, el: &El) -> bool {
    el.attr_local("r:id")
        .filter(|s| !s.is_empty())
        .and_then(|id| rels.by_id(id))
        .filter(|rel| model3d_rel(rel))
        .is_some_and(|rel| pkg.get(&rel.target).is_some())
}

fn find_content_part(el: &El, depth: usize) -> Option<&El> {
    if depth > 16 {
        return None;
    }
    if el.is(Local("contentPart")) {
        return Some(el);
    }
    el.elements().find_map(|c| find_content_part(c, depth + 1))
}

fn model_alternate_modeled(pkg: &Package, rels: &Rels, el: &El) -> bool {
    if el.children(Local("Choice")).find_map(|ch| find_content_part(ch, 0)).is_some_and(|content| content_part_modeled(pkg, rels, content)) {
        return true;
    }
    el.child(Local("Fallback")).is_some_and(|fb| fb.elements().any(|c| c.is(Local("pic"))))
}
