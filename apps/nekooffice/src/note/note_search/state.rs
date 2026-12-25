//! Search display messages and pure display-state helpers shared by the modal view.

use nekooffice_localization::{Message, MessageId};

use super::matcher::{MAX_SEARCH_RESULTS, SearchHit, SearchPosition, normalized_query};

pub(crate) fn query_active(raw: &str) -> bool {
    normalized_query(raw).is_some()
}

pub(crate) fn clear_visible(raw: &str) -> bool {
    !raw.trim().is_empty()
}

pub(crate) fn count_message(tabs_open: bool, query_active: bool, total: usize) -> Option<Message> {
    if !tabs_open || !query_active || total == 0 {
        return None;
    }
    if total <= MAX_SEARCH_RESULTS {
        return Some(Message::count(MessageId::NoteSearchCount, total as i64));
    }
    let limit = MAX_SEARCH_RESULTS.to_string();
    let total = total.to_string();
    Some(Message::with_texts(
        MessageId::NoteSearchTruncated,
        &[("limit", limit.as_str()), ("total", total.as_str())],
    ))
}

pub(crate) fn empty_message(tabs_open: bool, query_active: bool) -> Option<Message> {
    if !tabs_open {
        Some(Message::new(MessageId::NoteSearchNoTabs))
    } else if !query_active {
        Some(Message::new(MessageId::NoteSearchEmptyQuery))
    } else {
        None
    }
}

pub(crate) fn no_results(tabs_open: bool, query_active: bool, total: usize) -> bool {
    tabs_open && query_active && total == 0
}

pub(crate) fn position_message(position: SearchPosition) -> Message {
    match position {
        SearchPosition::Title => Message::new(MessageId::NoteSearchPositionTitle),
        SearchPosition::Line(line) => {
            Message::with_text(MessageId::NoteSearchPositionLine, "line", line.to_string())
        }
    }
}

pub(crate) fn result_accessible_message(hit: &SearchHit, position: &str) -> Message {
    let display = hit.display.to_string();
    Message::with_texts(
        MessageId::NoteSearchResultAccessible,
        &[
            ("display", display.as_str()),
            ("title", hit.title.as_str()),
            ("position", position),
            ("snippet", hit.snippet.as_str()),
        ],
    )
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
