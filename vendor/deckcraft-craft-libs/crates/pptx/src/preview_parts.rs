//! Shared graph-role and XML counting helpers for the strict preview audit.

use std::collections::HashSet;

use craft_opc::normalize;
use craft_xml::{El, Local, value};

use crate::Error;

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
    pub max_diagram_decode_bytes: usize,
    pub max_kept_parts: usize,
    pub max_kept_total_bytes: usize,
    pub max_tag_bytes: usize,
    pub max_embedded_fonts: usize,
    pub max_embedded_font_bytes: usize,
    pub max_raw_bytes: usize,
}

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
        .map(|pt| {
            let i = pt.attr_local("idx").and_then(value::to_u32_lossy).unwrap_or(0) as usize;
            i.saturating_add(1)
        })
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
fn direct_value_slot(el: &El) -> usize {
    let container = matches!(el.local(), "tx" | "cat" | "xVal" | "val" | "yVal" | "bubbleSize" | "plus" | "minus");
    let cached = ["strCache", "numCache", "strLit", "numLit", "multiLvlStrCache"].iter().any(|name| el.find(Local(name)).is_some());
    usize::from(container && el.child(Local("v")).is_some() && !cached)
}

pub(crate) fn count_chart_slots(root: &El) -> usize {
    fn walk(el: &El) -> usize {
        let mut n = direct_value_slot(el);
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

/// Lightweight structural equivalent of `read_chart_xml` / `read_chartex_xml` success, after
/// `mc:AlternateContent` has been resolved. It never builds a Chart model or copies raw XML:
/// the audit only needs to know whether the parser will model the frame or keep it opaque.
pub(crate) fn chart_layout_is_modeled(root: &El, chartex: bool) -> bool {
    if !root.is(Local("chartSpace")) {
        return false;
    }
    if chartex {
        return chartex_layout_is_modeled(root);
    }
    let Some(chart) = root.child(Local("chart")) else { return false };
    let Some(plot_area) = chart.child(Local("plotArea")) else { return false };
    const GROUPS: [&str; 16] = [
        "barChart",
        "bar3DChart",
        "lineChart",
        "line3DChart",
        "areaChart",
        "area3DChart",
        "pieChart",
        "pie3DChart",
        "ofPieChart",
        "doughnutChart",
        "scatterChart",
        "bubbleChart",
        "radarChart",
        "stockChart",
        "surfaceChart",
        "surface3DChart",
    ];
    plot_area.elements().any(|g| GROUPS.contains(&g.local()))
}

fn chartex_layout_is_modeled(root: &El) -> bool {
    let Some(chart_data) = root.child(Local("chartData")) else { return false };
    let data_ids: HashSet<&str> = chart_data.children(Local("data")).take(64).map(|d| d.attr_local("id").unwrap_or("0")).collect();
    let Some(chart) = root.child(Local("chart")) else { return false };
    let Some(region) = chart.child(Local("plotArea")).and_then(|area| area.child(Local("plotAreaRegion"))) else {
        return false;
    };
    let mut has_kind = false;
    for series in region.children(Local("series")).take(1000) {
        let layout = series.attr_local("layoutId").unwrap_or("");
        if layout == "paretoLine" {
            has_kind = true;
            continue;
        }
        if !matches!(layout, "waterfall" | "funnel" | "treemap" | "sunburst" | "clusteredColumn" | "boxWhisker" | "regionMap") {
            return false;
        }
        if series.attr_local("hidden").and_then(value::to_bool) == Some(true) {
            continue;
        }
        let data_id = series.child(Local("dataId")).and_then(|id| id.attr_local("val")).unwrap_or("0");
        if !data_ids.contains(data_id) {
            return false;
        }
        has_kind = true;
    }
    has_kind
}
