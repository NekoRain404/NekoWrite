//! Shared graph-role and XML counting helpers for the strict preview audit.

use craft_opc::normalize;
use craft_xml::{El, Local, value};

use crate::Error;

pub(crate) const TAG_PAIR_COST: usize = std::mem::size_of::<(String, String)>();

pub(crate) const KEPT_RELS: [(&str, bool); 3] = [
    ("http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml", false),
    ("http://schemas.microsoft.com/office/2020/02/relationships/classificationlabels", true),
    ("http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties", true),
];

pub(crate) const MEDIA_DIRS: [&str; 2] = ["ppt/media/", "ppt/embeddings/"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Slide,
    Layout,
    Master,
    Notes,
    NotesMaster,
    HandoutMaster,
    Diagram,
    Theme,
    Drawing,
    Meta,
}

impl Role {
    pub(crate) fn dir(self) -> &'static str {
        match self {
            Role::Slide => "ppt/slides/",
            Role::Layout => "ppt/slideLayouts/",
            Role::Master => "ppt/slideMasters/",
            Role::Notes => "ppt/notesSlides/",
            Role::NotesMaster => "ppt/notesMasters/",
            Role::HandoutMaster => "ppt/handoutMasters/",
            Role::Diagram => "ppt/diagrams/",
            Role::Theme => "ppt/theme/",
            Role::Drawing => "ppt/drawings/",
            Role::Meta => "",
        }
    }

    pub(crate) fn shape_doc(self) -> bool {
        matches!(self, Role::Slide | Role::Layout | Role::Master | Role::Notes | Role::NotesMaster | Role::HandoutMaster | Role::Diagram)
    }
}

pub(crate) fn norm(name: &str) -> String {
    normalize(name)
}

pub(crate) fn path_in(name: &str, dir: &str) -> bool {
    let n = norm(name);
    let d = dir.to_ascii_lowercase();
    n.starts_with(&d) && n.len() > d.len() && !n.split('/').any(|s| s.is_empty() || s == ".")
}

pub(crate) fn require_dir(name: &str, dir: &str) -> Result<String, Error> {
    if path_in(name, dir) { Ok(norm(name)) } else { Err(Error::Malformed(format!("relationship target {name} is outside allowed directory {dir}"))) }
}

pub(crate) fn require_exact(name: &str, expected: &str) -> Result<(), Error> {
    if norm(name) == expected { Ok(()) } else { Err(Error::Malformed(format!("relationship target {name} is not the allowed part {expected}"))) }
}

pub(crate) fn require_media(name: &str) -> Result<String, Error> {
    if MEDIA_DIRS.iter().any(|dir| path_in(name, dir)) {
        Ok(norm(name))
    } else {
        Err(Error::Malformed(format!("media relationship target {name} is outside allowed media directories")))
    }
}

pub(crate) fn keepable(name: &str) -> bool {
    let n = norm(name);
    !n.is_empty()
        && !n.contains("..")
        && !n.starts_with("ppt/")
        && n != "docprops/core.xml"
        && n != "docprops/app.xml"
        && !n.starts_with("[content_types]")
}

fn is_shape(el: &El) -> bool {
    matches!(el.local(), "sp" | "pic" | "grpSp" | "cxnSp" | "graphicFrame" | "contentPart")
}

pub(crate) fn count_shapes(el: &El, shapes: &mut usize, text: &mut usize) {
    if is_shape(el) {
        *shapes = shapes.saturating_add(1);
    }
    if el.local() == "t" {
        *text = text.saturating_add(el.text().len());
    }
    for child in el.elements() {
        count_shapes(child, shapes, text);
    }
}

fn max_pt_index(el: &El) -> usize {
    el.children(Local("pt"))
        .filter_map(|pt| pt.attr_local("idx").and_then(value::to_u32_lossy))
        .map(|i| (i as usize).saturating_add(1))
        .max()
        .unwrap_or(0)
}

fn cache_slots(el: &El) -> usize {
    let declared = el.child(Local("ptCount")).and_then(|count| count.attr_local("val")).and_then(value::to_u32_lossy).unwrap_or(0) as usize;
    declared.max(max_pt_index(el))
}

fn level_slots(el: &El) -> usize {
    let declared = el
        .attr_local("ptCount")
        .and_then(value::to_u32_lossy)
        .or_else(|| el.child(Local("ptCount")).and_then(|count| count.attr_local("val")).and_then(value::to_u32_lossy))
        .unwrap_or(0) as usize;
    declared.max(max_pt_index(el))
}

/// Decoded chart slots following the parser: each standard cache and each `cx:lvl` expands by
/// `max(ptCount, max(pt.idx)+1)` (fractional/whitespace numbers via `to_u32_lossy`), and the chart
/// itself counts one slot. Caches/levels are summed before the presentation-wide budget applies.
pub(crate) fn count_chart_slots(root: &El) -> usize {
    fn walk(el: &El) -> usize {
        let mut n = 0usize;
        if matches!(el.local(), "strCache" | "numCache" | "strLit" | "numLit") {
            n = n.saturating_add(cache_slots(el));
        } else if el.local() == "lvl" {
            n = n.saturating_add(level_slots(el));
        }
        for child in el.elements() {
            n = n.saturating_add(walk(child));
        }
        n
    }
    1usize.saturating_add(walk(root))
}
