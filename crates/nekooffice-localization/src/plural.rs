//! Integer plural categories frozen for this slice's six catalog languages.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

pub fn plural_category(locale: &str, count: i64) -> PluralCategory {
    if count < 0 {
        return PluralCategory::Other;
    }
    let count = count as u64;
    match locale {
        "en" => {
            if count == 1 {
                PluralCategory::One
            } else {
                PluralCategory::Other
            }
        }
        "es" => {
            if count == 1 {
                PluralCategory::One
            } else if count != 0 && count.is_multiple_of(1_000_000) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        _ => PluralCategory::Other,
    }
}
