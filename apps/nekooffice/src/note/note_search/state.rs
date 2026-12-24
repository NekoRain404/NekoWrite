//! Search copy and pure display-state helpers shared by the modal view.

use super::matcher::{MAX_SEARCH_RESULTS, normalized_query};

pub(crate) const SEARCH_LABEL: &str = "Search open Markdown tabs";
pub(crate) const SEARCH_PLACEHOLDER: &str = "Search open Markdown tabs";
pub(crate) const SEARCH_CLEAR: &str = "Clear";
pub(crate) const SEARCH_CLOSE: &str = "Close";
pub(crate) const NO_TABS: &str = "No Markdown tabs are open.";
pub(crate) const EMPTY_QUERY: &str = "Type to search open Markdown tabs.";
pub(crate) const NO_RESULTS: &str = "No matches in open Markdown tabs.";

pub(crate) fn query_active(raw: &str) -> bool {
    normalized_query(raw).is_some()
}

pub(crate) fn clear_visible(raw: &str) -> bool {
    !raw.trim().is_empty()
}

pub(crate) fn count_line(tabs_open: bool, query_active: bool, total: usize) -> Option<String> {
    if !tabs_open || !query_active || total == 0 {
        return None;
    }
    Some(match total {
        1 => "1 match".to_owned(),
        2..=MAX_SEARCH_RESULTS => format!("{total} matches"),
        _ => format!("Showing first {MAX_SEARCH_RESULTS} of {total} matches."),
    })
}

pub(crate) fn empty_line(tabs_open: bool, query_active: bool) -> Option<&'static str> {
    if !tabs_open {
        Some(NO_TABS)
    } else if !query_active {
        Some(EMPTY_QUERY)
    } else {
        None
    }
}

pub(crate) fn no_results(tabs_open: bool, query_active: bool, total: usize) -> bool {
    tabs_open && query_active && total == 0
}

pub(crate) fn move_selection(current: Option<usize>, len: usize, delta: i32) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let current = current.unwrap_or(0).min(len - 1);
    Some(if delta < 0 {
        current.saturating_sub(1)
    } else {
        (current + 1).min(len - 1)
    })
}
