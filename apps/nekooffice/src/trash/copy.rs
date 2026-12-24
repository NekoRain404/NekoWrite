//! Structured recycle-bin copy. Views render at display time so a language
//! change updates visible feedback without caching translated sentences.

use nekooffice_localization::{Message, MessageId};

use crate::selector::text_for;
use crate::snapshot::LocaleSnapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TrashMessage {
    pub(crate) id: MessageId,
    pub(crate) arg: Option<String>,
}

impl TrashMessage {
    pub(crate) fn plain(id: MessageId) -> Self {
        Self { id, arg: None }
    }

    pub(crate) fn with(id: MessageId, value: impl Into<String>) -> Self {
        Self {
            id,
            arg: Some(value.into()),
        }
    }

    pub(crate) fn render(&self, snapshot: &LocaleSnapshot) -> String {
        let message = match &self.arg {
            Some(value) => Message::with_text(
                self.id,
                self.id.argument_name().unwrap_or("name"),
                value.clone(),
            ),
            None => Message::new(self.id),
        };
        text_for(snapshot, message)
    }
}

/// Format UTC seconds as a readable civil timestamp without adding a clock
/// or timezone dependency to the UI layer.
pub(crate) fn format_unix_time(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let day_seconds = seconds % 86_400;
    let hour = day_seconds / 3_600;
    let minute = (day_seconds % 3_600) / 60;
    let second = day_seconds % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}
