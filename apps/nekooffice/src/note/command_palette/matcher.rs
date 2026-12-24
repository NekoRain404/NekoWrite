//! Stable command filtering: Unicode lowercase, trimmed whitespace tokens.

use super::super::note_commands::NoteCommandId;

pub(super) fn clamp_query(raw: &str) -> String {
    raw.chars().take(super::copy::MAX_QUERY_SCALARS).collect()
}

pub(super) fn filter_commands(commands: &[NoteCommandId], raw_query: &str) -> Vec<NoteCommandId> {
    let query = raw_query.trim().to_lowercase();
    if query.is_empty() {
        return commands.to_vec();
    }
    let tokens = query.split_whitespace().collect::<Vec<_>>();
    commands
        .iter()
        .copied()
        .filter(|command| tokens.iter().all(|token| matches_command(*command, token)))
        .collect()
}

fn matches_command(command: NoteCommandId, token: &str) -> bool {
    command.label().to_lowercase().contains(token)
        || command
            .keywords()
            .iter()
            .any(|keyword| keyword.contains(token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_fixed_order_and_matches_unicode_lowercase_tokens() {
        let all = NoteCommandId::ALL;
        assert_eq!(filter_commands(&all, ""), all);
        assert_eq!(filter_commands(&all, "  SAVE  "), vec![NoteCommandId::Save]);
        assert_eq!(
            filter_commands(&all, "open tabs"),
            vec![NoteCommandId::SearchTabs]
        );
        assert_eq!(filter_commands(&all, "new md"), vec![NoteCommandId::NewMd]);
        assert_eq!(filter_commands(&all, "Ä"), Vec::<NoteCommandId>::new());
        assert_eq!(filter_commands(&all, "note"), vec![NoteCommandId::NewMd]);
    }

    #[test]
    fn query_limit_is_256_scalars() {
        let raw = "é".repeat(300);
        assert_eq!(clamp_query(&raw).chars().count(), 256);
    }
}
