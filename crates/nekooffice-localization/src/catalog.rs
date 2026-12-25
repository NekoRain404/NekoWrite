//! Validated resource catalogs and display-time rendering. Validation is the
//! only constructor for a usable catalog; rendering never caches sentences.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::language_tag::LanguageTag;
use crate::message::{Message, MessageArg, MessageId, RawMessage, RawTemplate};
use crate::plural::{PluralCategory, plural_category};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogError {
    UnsupportedVersion(u32),
    DuplicateId(MessageId),
    DuplicateLocale(LanguageTag),
    BadTemplate(String),
    ArgumentMismatch(MessageId),
    MissingOther(MessageId),
    UnexpectedPlural(MessageId),
    DuplicatePluralCategory(MessageId, PluralCategory),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for CatalogError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    Arguments(MessageId),
    MissingCritical(MessageId),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for RenderError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    segments: Vec<Segment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Segment {
    Literal(String),
    Argument(String),
}

impl Template {
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut segments = Vec::new();
        let mut literal = String::new();
        let mut chars = source.char_indices().peekable();
        while let Some((_, ch)) = chars.next() {
            match ch {
                '{' => {
                    if !literal.is_empty() {
                        segments.push(Segment::Literal(std::mem::take(&mut literal)));
                    }
                    let mut name = String::new();
                    let mut closed = false;
                    for (_, next) in chars.by_ref() {
                        if next == '}' {
                            closed = true;
                            break;
                        }
                        if next == '{' {
                            return Err("nested template placeholder".to_owned());
                        }
                        if !(next.is_ascii_alphanumeric() || next == '_') {
                            return Err("invalid template placeholder".to_owned());
                        }
                        name.push(next);
                    }
                    if !closed || name.is_empty() {
                        return Err("unclosed template placeholder".to_owned());
                    }
                    segments.push(Segment::Argument(name));
                }
                '}' => return Err("unmatched closing brace".to_owned()),
                other => literal.push(other),
            }
        }
        if !literal.is_empty() {
            segments.push(Segment::Literal(literal));
        }
        Ok(Self { segments })
    }

    fn argument_names(&self) -> BTreeSet<&str> {
        self.segments
            .iter()
            .filter_map(|segment| match segment {
                Segment::Argument(name) => Some(name.as_str()),
                Segment::Literal(_) => None,
            })
            .collect()
    }

    pub fn render(&self, message: &Message) -> Result<String, RenderError> {
        if !matches_arguments(self, message) {
            return Err(RenderError::Arguments(message.id));
        }
        Ok(self.render_unchecked(message))
    }

    fn render_unchecked(&self, message: &Message) -> String {
        let mut output = String::new();
        for segment in &self.segments {
            match segment {
                Segment::Literal(text) => output.push_str(text),
                Segment::Argument(name) => {
                    if let Some((_, value)) =
                        message.args.iter().find(|(key, _)| *key == name.as_str())
                    {
                        match value {
                            MessageArg::Text(text) => output.push_str(text),
                            MessageArg::Count(count) => output.push_str(&count.to_string()),
                        }
                    }
                }
            }
        }
        output
    }
}

fn matches_arguments(template: &Template, message: &Message) -> bool {
    let expected = template.argument_names();
    let schema = message.id.argument_names();
    if expected.len() != schema.len()
        || !schema.iter().all(|name| expected.contains(name))
        || message.args.len() != schema.len()
    {
        return false;
    }
    let actual: BTreeSet<&str> = message.args.iter().map(|(name, _)| *name).collect();
    if actual.len() != schema.len() || !schema.iter().all(|name| actual.contains(name)) {
        return false;
    }
    message.args.iter().all(|(key, value)| {
        schema.contains(key)
            && match message.id {
                MessageId::SelectionCount | MessageId::NoteSearchCount => {
                    matches!(value, MessageArg::Count(_))
                }
                _ => matches!(value, MessageArg::Text(_)),
            }
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Plain(Template),
    Plural(BTreeMap<PluralCategory, Template>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    locale: LanguageTag,
    version: u32,
    entries: BTreeMap<MessageId, Entry>,
}

impl Catalog {
    pub fn new(
        locale: LanguageTag,
        version: u32,
        raw: &[RawMessage],
    ) -> Result<Self, CatalogError> {
        if version != 1 {
            return Err(CatalogError::UnsupportedVersion(version));
        }
        let mut entries = BTreeMap::new();
        for message in raw {
            if entries.contains_key(&message.id) {
                return Err(CatalogError::DuplicateId(message.id));
            }
            let entry = validate_entry(message)?;
            entries.insert(message.id, entry);
        }
        Ok(Self {
            locale,
            version,
            entries,
        })
    }

    pub fn locale(&self) -> &LanguageTag {
        &self.locale
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn contains(&self, id: MessageId) -> bool {
        self.entries.contains_key(&id)
    }

    pub(crate) fn render(&self, message: &Message) -> Result<Option<String>, RenderError> {
        let Some(entry) = self.entries.get(&message.id) else {
            return Ok(None);
        };
        let template = match entry {
            Entry::Plain(template) => template,
            Entry::Plural(branches) => {
                let count = message.args.iter().find_map(|(name, value)| {
                    (*name == "count")
                        .then_some(value)
                        .and_then(|value| match value {
                            MessageArg::Count(count) => Some(*count),
                            MessageArg::Text(_) => None,
                        })
                });
                let Some(count) = count else {
                    return Err(RenderError::Arguments(message.id));
                };
                let category = plural_category(self.locale.as_str(), count);
                branches
                    .get(&category)
                    .or_else(|| branches.get(&PluralCategory::Other))
                    .expect("validated plural has other")
            }
        };
        template.render(message).map(Some)
    }
}

fn validate_entry(message: &RawMessage) -> Result<Entry, CatalogError> {
    match message.template {
        RawTemplate::Plain(text) => {
            if message.id.plural() {
                return Err(CatalogError::UnexpectedPlural(message.id));
            }
            let template = validate_template(message.id, text)?;
            Ok(Entry::Plain(template))
        }
        RawTemplate::Plural(branches) => {
            if !message.id.plural() {
                return Err(CatalogError::UnexpectedPlural(message.id));
            }
            let mut validated = BTreeMap::new();
            for branch in branches {
                if validated.contains_key(&branch.category) {
                    return Err(CatalogError::DuplicatePluralCategory(
                        message.id,
                        branch.category,
                    ));
                }
                validated.insert(
                    branch.category,
                    validate_template(message.id, branch.template)?,
                );
            }
            if !validated.contains_key(&PluralCategory::Other) {
                return Err(CatalogError::MissingOther(message.id));
            }
            Ok(Entry::Plural(validated))
        }
    }
}

fn validate_template(id: MessageId, source: &str) -> Result<Template, CatalogError> {
    let template = Template::parse(source).map_err(CatalogError::BadTemplate)?;
    let expected = template.argument_names();
    let schema = id.argument_names();
    if expected.len() == schema.len() && schema.iter().all(|name| expected.contains(name)) {
        Ok(template)
    } else {
        Err(CatalogError::ArgumentMismatch(id))
    }
}
