//! Stable message identities and structured arguments. Services and views keep
//! ids and arguments until display time; no translated sentence is cached.

use crate::plural::PluralCategory;

pub use crate::message_id::MessageId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageArg {
    Text(String),
    Count(i64),
}

impl MessageArg {
    pub fn count(name: &'static str, count: i64) -> (&'static str, Self) {
        (name, Self::Count(count))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: MessageId,
    pub args: Vec<(&'static str, MessageArg)>,
}

impl Message {
    pub fn new(id: MessageId) -> Self {
        Self {
            id,
            args: Vec::new(),
        }
    }

    pub fn with_text(id: MessageId, name: &'static str, value: impl Into<String>) -> Self {
        Self {
            id,
            args: vec![(name, MessageArg::Text(value.into()))],
        }
    }

    pub fn with_texts(id: MessageId, args: &[(&'static str, &str)]) -> Self {
        Self {
            id,
            args: args
                .iter()
                .map(|(name, value)| (*name, MessageArg::Text((*value).to_owned())))
                .collect(),
        }
    }

    pub fn count(id: MessageId, count: i64) -> Self {
        Self {
            id,
            args: vec![("count", MessageArg::Count(count))],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluralBranch {
    pub category: PluralCategory,
    pub template: &'static str,
}

impl PluralBranch {
    pub const fn new(category: PluralCategory, template: &'static str) -> Self {
        Self { category, template }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum RawTemplate {
    Plain(&'static str),
    Plural(&'static [PluralBranch]),
}

#[derive(Clone, Copy, Debug)]
pub struct RawMessage {
    pub id: MessageId,
    pub template: RawTemplate,
}

impl RawMessage {
    pub const fn plain(id: MessageId, text: &'static str) -> Self {
        Self {
            id,
            template: RawTemplate::Plain(text),
        }
    }

    pub const fn plural(id: MessageId, branches: &'static [PluralBranch]) -> Self {
        Self {
            id,
            template: RawTemplate::Plural(branches),
        }
    }
}
