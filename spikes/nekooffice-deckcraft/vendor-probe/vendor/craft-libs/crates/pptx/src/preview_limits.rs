//! Strict model-budget audit over the real relationship graph, before model construction.

use std::collections::{HashMap, HashSet, VecDeque};

use craft_opc::Rels;
use craft_xml::Local;

use crate::Error;
use crate::package::Package;

/// Presentation model budgets for the strict read-only preview. OPC entry/byte limits live in
/// `craft_opc::Limits`; this struct covers the model that would otherwise be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelLimits {
    pub max_slides: usize,
    pub max_shapes_per_slide: usize,
    pub max_shapes_total: usize,
    pub max_text_bytes_per_slide: usize,
    pub max_text_bytes_total: usize,
    pub max_media_bytes: u64,
    pub max_chart_points: usize,
    pub max_chart_decode_bytes: usize,
    pub max_kept_parts: usize,
    pub max_kept_total_bytes: usize,
    pub max_tag_bytes: usize,
    pub max_embedded_fonts: usize,
    pub max_embedded_font_bytes: usize,
    pub max_raw_bytes: usize,
}

use crate::preview_parts::{KEPT_RELS, Role, count_shapes, keepable, norm, require_dir, require_exact, require_media};

pub(crate) struct Audit<'a> {
    pub(crate) pkg: &'a Package,
    pub(crate) limits: &'a ModelLimits,
    shapes_total: usize,
    text_total: usize,
    slide_counts: HashMap<String, (usize, usize)>,
    media_seen: HashSet<String>,
    media_bytes: u64,
    pub(crate) chart_points: usize,
    pub(crate) chart_bytes: usize,
    pub(crate) chart_points_cache: HashMap<String, usize>,
    pub(crate) chart_sidecars: HashMap<String, (usize, usize)>,
    pub(crate) kept_seen: HashSet<String>,
    pub(crate) kept_parts: usize,
    pub(crate) kept_bytes: usize,
    pub(crate) tag_seen: HashSet<String>,
    pub(crate) tag_bytes: usize,
    font_seen: HashSet<String>,
    fonts: usize,
    font_bytes: usize,
    pub(crate) raw_seen: HashSet<String>,
    pub(crate) raw_bytes: usize,
    visited: HashSet<String>,
    pub(crate) chart_checked: HashSet<String>,
}

impl<'a> Audit<'a> {
    fn new(pkg: &'a Package, limits: &'a ModelLimits) -> Self {
        Self {
            pkg,
            limits,
            shapes_total: 0,
            text_total: 0,
            slide_counts: HashMap::new(),
            media_seen: HashSet::new(),
            media_bytes: 0,
            chart_points: 0,
            chart_bytes: 0,
            chart_points_cache: HashMap::new(),
            chart_sidecars: HashMap::new(),
            kept_seen: HashSet::new(),
            kept_parts: 0,
            kept_bytes: 0,
            tag_seen: HashSet::new(),
            tag_bytes: 0,
            font_seen: HashSet::new(),
            fonts: 0,
            font_bytes: 0,
            raw_seen: HashSet::new(),
            raw_bytes: 0,
            visited: HashSet::new(),
            chart_checked: HashSet::new(),
        }
    }
}

pub(crate) fn audit(pkg: &Package, limits: &ModelLimits) -> Result<(), Error> {
    Audit::new(pkg, limits).run()
}

impl Audit<'_> {
    fn run(&mut self) -> Result<(), Error> {
        let mut queue = VecDeque::new();
        let root_rels = self.pkg.rels("");
        self.visit_rels("", &root_rels, &mut queue, None, true)?;
        let pres_path = root_rels.first("officeDocument").map(|r| r.target.clone()).unwrap_or_else(|| "ppt/presentation.xml".into());
        require_exact(&pres_path, "ppt/presentation.xml")?;
        let pres_doc = self.pkg.xml(&pres_path).ok_or_else(|| Error::Malformed(format!("missing or unreadable presentation part {pres_path}")))?;
        let pres_el = &pres_doc.root;
        let pres_rels = self.pkg.rels(&pres_path);
        self.visit_rels(&pres_path, &pres_rels, &mut queue, None, true)?;
        self.scan_tags(pres_el, &pres_rels)?;
        self.scan_fonts(pres_el, &pres_rels)?;
        self.scan_raw_xml(pres_el)?;

        let mut slide_count = 0usize;
        if let Some(list) = pres_el.child(Local("sldIdLst")) {
            for s in list.children(Local("sldId")) {
                slide_count = slide_count.saturating_add(1);
                if slide_count > self.limits.max_slides {
                    return Err(Error::Limit("slides".into()));
                }
                let rid = s.attr_local("r:id").unwrap_or("");
                let rel = pres_rels.by_id(rid).ok_or_else(|| Error::Malformed(format!("slide relationship {rid} is missing")))?;
                self.reject_if_external(rel, &pres_path)?;
                require_dir(&rel.target, Role::Slide.dir())?;
                queue.push_back((rel.target.clone(), Role::Slide, None));
            }
        }
        if slide_count == 0 {
            return Err(Error::Malformed("presentation has no slides".into()));
        }
        let mut master_count = 0usize;
        if let Some(list) = pres_el.child(Local("sldMasterIdLst")) {
            for m in list.children(Local("sldMasterId")) {
                master_count = master_count.saturating_add(1);
                let rid = m.attr_local("r:id").unwrap_or("");
                if let Some(rel) = pres_rels.by_id(rid) {
                    self.reject_if_external(rel, &pres_path)?;
                    require_dir(&rel.target, Role::Master.dir())?;
                    queue.push_back((rel.target.clone(), Role::Master, None));
                }
            }
        }
        if master_count == 0 {
            for rel in pres_rels.all("slideMaster") {
                self.reject_if_external(rel, &pres_path)?;
                require_dir(&rel.target, Role::Master.dir())?;
                queue.push_back((rel.target.clone(), Role::Master, None));
            }
        }

        while let Some((path, role, owner_slide)) = queue.pop_front() {
            if !self.visited.insert(norm(&path)) {
                continue;
            }
            self.process_doc(&path, role, owner_slide.as_deref(), &mut queue)?;
        }
        Ok(())
    }

    fn process_doc(
        &mut self,
        path: &str,
        role: Role,
        owner_slide: Option<&str>,
        queue: &mut VecDeque<(String, Role, Option<String>)>,
    ) -> Result<(), Error> {
        if role != Role::Meta {
            require_dir(path, role.dir())?;
        }
        let doc = self.pkg.xml(path);
        if role != Role::Meta && doc.is_none() {
            // Missing or unreadable slides are reported as lost; unreadable other parts are left to
            // the parser, which has the same behavior and bounds.
            return Ok(());
        }
        if let Some(doc) = &doc {
            if role.shape_doc() {
                let (mut shapes, mut text) = (0usize, 0usize);
                count_shapes(&doc.root, &mut shapes, &mut text);
                self.add_shapes(role, path, owner_slide, shapes, text)?;
                self.scan_raw_xml(&doc.root)?;
            }
        }
        if role == Role::Diagram {
            self.add_media(path)?;
        }
        if role == Role::Theme || role == Role::Drawing {
            self.add_raw_part(path)?;
        }
        let rels = self.pkg.rels(path);
        let next_owner = if role == Role::Slide { Some(path) } else { owner_slide };
        self.visit_rels(path, &rels, queue, next_owner, false)?;
        if let Some(doc) = &doc
            && role.shape_doc()
        {
            self.scan_chart_refs(&doc.root, &rels)?;
            self.scan_tags(&doc.root, &rels)?;
        }
        Ok(())
    }

    fn add_shapes(&mut self, role: Role, path: &str, owner_slide: Option<&str>, shapes: usize, text: usize) -> Result<(), Error> {
        self.shapes_total = self.shapes_total.saturating_add(shapes);
        self.text_total = self.text_total.saturating_add(text);
        if self.shapes_total > self.limits.max_shapes_total {
            return Err(Error::Limit("total shapes".into()));
        }
        if self.text_total > self.limits.max_text_bytes_total {
            return Err(Error::Limit("total text bytes".into()));
        }
        let slide = if role == Role::Slide { Some(path) } else { owner_slide };
        if let Some(slide) = slide {
            let entry = self.slide_counts.entry(norm(slide)).or_default();
            entry.0 = entry.0.saturating_add(shapes);
            entry.1 = entry.1.saturating_add(text);
            if entry.0 > self.limits.max_shapes_per_slide {
                return Err(Error::Limit(format!("{slide}: shapes per slide")));
            }
            if entry.1 > self.limits.max_text_bytes_per_slide {
                return Err(Error::Limit(format!("{slide}: text per slide")));
            }
        }
        Ok(())
    }

    pub(crate) fn reject_if_external(&self, rel: &craft_opc::Rel, owner: &str) -> Result<(), Error> {
        if rel.external {
            return Err(Error::Unsupported(format!("external relationship {} from {owner} is not allowed in preview", rel.kind())));
        }
        Ok(())
    }

    fn visit_rels(
        &mut self,
        owner: &str,
        rels: &Rels,
        queue: &mut VecDeque<(String, Role, Option<String>)>,
        owner_slide: Option<&str>,
        allow_kept: bool,
    ) -> Result<(), Error> {
        for rel in &rels.list {
            self.reject_if_external(rel, owner)?;
            let kind = rel.kind();
            let target = rel.target.as_str();
            let kept_rule = KEPT_RELS.iter().find(|(ty, _)| *ty == rel.ty);
            if let Some((_, from_root)) = kept_rule {
                if !allow_kept || *from_root != owner.is_empty() {
                    if !keepable(target) {
                        return Err(Error::Malformed(format!("kept relationship target {target} is outside allowed kept parts")));
                    }
                    continue;
                }
                self.add_kept_from_rels(owner, rel)?;
                continue;
            }
            match kind {
                "officeDocument" => require_exact(target, "ppt/presentation.xml")?,
                "slide" => {
                    require_dir(target, Role::Slide.dir())?;
                    queue.push_back((target.to_string(), Role::Slide, None));
                }
                "slideMaster" => {
                    require_dir(target, Role::Master.dir())?;
                    queue.push_back((target.to_string(), Role::Master, None));
                }
                "slideLayout" => {
                    require_dir(target, Role::Layout.dir())?;
                    queue.push_back((target.to_string(), Role::Layout, None));
                }
                "notesSlide" => {
                    require_dir(target, Role::Notes.dir())?;
                    queue.push_back((target.to_string(), Role::Notes, owner_slide.map(str::to_string)));
                }
                "notesMaster" => {
                    require_dir(target, Role::NotesMaster.dir())?;
                    queue.push_back((target.to_string(), Role::NotesMaster, None));
                }
                "handoutMaster" => {
                    require_dir(target, Role::HandoutMaster.dir())?;
                    queue.push_back((target.to_string(), Role::HandoutMaster, None));
                }
                "diagramData" | "diagramDrawing" => {
                    require_dir(target, Role::Diagram.dir())?;
                    queue.push_back((target.to_string(), Role::Diagram, owner_slide.map(str::to_string)));
                }
                "vmlDrawing" => {
                    require_dir(target, Role::Drawing.dir())?;
                    queue.push_back((target.to_string(), Role::Drawing, owner_slide.map(str::to_string)));
                }
                "theme" => {
                    require_dir(target, Role::Theme.dir())?;
                    queue.push_back((target.to_string(), Role::Theme, None));
                }
                "chart" | "chartex" => {
                    require_dir(target, "ppt/charts/")?;
                }
                "image" | "audio" | "video" | "media" | "model3d" | "oleObject" | "package" => {
                    require_media(target)?;
                    self.add_media(target)?;
                }
                "tags" => {
                    require_dir(target, "ppt/tags/")?;
                    self.add_tag_part(target);
                }
                "font" => {
                    require_dir(target, "ppt/fonts/")?;
                    self.add_font(target)?;
                }
                "comments" => {
                    require_dir(target, "ppt/comments/")?;
                    self.add_raw_part(target)?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                "hyperlink" => {
                    require_dir(target, Role::Slide.dir())?;
                }
                "tableStyles" => {
                    require_exact(target, "ppt/tablestyles.xml")?;
                    self.add_raw_part(target)?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                "viewProps" => {
                    require_exact(target, "ppt/viewprops.xml")?;
                    self.add_raw_part(target)?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                "presProps" => {
                    require_exact(target, "ppt/presprops.xml")?;
                    self.add_raw_part(target)?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                "core-properties" => {
                    require_exact(target, "docprops/core.xml")?;
                    self.add_raw_part(target)?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                "extended-properties" => {
                    require_exact(target, "docprops/app.xml")?;
                    self.add_raw_part(target)?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                "commentAuthors" => {
                    require_exact(target, "ppt/commentauthors.xml")?;
                    self.add_raw_part(target)?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                "authors" => {
                    require_exact(target, "ppt/authors.xml")?;
                    self.add_raw_part(target)?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                "thumbnail" => {
                    require_exact(target, "docprops/thumbnail.jpeg")?;
                    queue.push_back((target.to_string(), Role::Meta, None));
                }
                _ => {
                    // Unknown relationship types are allowed only when they point at a media
                    // directory (opaque/embedded object bytes are loaded as media); anything else
                    // would escape the role directories and is refused before model construction.
                    require_media(target)?;
                    self.add_media(target)?;
                }
            }
        }
        Ok(())
    }

    fn add_media(&mut self, name: &str) -> Result<(), Error> {
        let key = norm(name);
        if self.media_seen.insert(key) {
            if let Some(bytes) = self.pkg.get(name) {
                self.media_bytes = self.media_bytes.saturating_add(bytes.len() as u64);
            }
        }
        if self.media_bytes > self.limits.max_media_bytes {
            return Err(Error::Limit("media bytes".into()));
        }
        Ok(())
    }

    pub(crate) fn add_font(&mut self, name: &str) -> Result<(), Error> {
        let key = norm(name);
        if !self.font_seen.insert(key) {
            return Ok(());
        }
        if let Some(bytes) = self.pkg.get(name) {
            self.fonts = self.fonts.saturating_add(1);
            self.font_bytes = self.font_bytes.saturating_add(bytes.len());
        }
        if self.fonts > self.limits.max_embedded_fonts || self.font_bytes > self.limits.max_embedded_font_bytes {
            return Err(Error::Limit("embedded fonts".into()));
        }
        Ok(())
    }

    pub(crate) fn add_tag_part(&mut self, name: &str) {
        let key = norm(name);
        if !self.tag_seen.insert(key) {
            return;
        }
        if let Some(bytes) = self.pkg.get(name) {
            self.tag_bytes = self.tag_bytes.saturating_add(bytes.len());
        }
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
