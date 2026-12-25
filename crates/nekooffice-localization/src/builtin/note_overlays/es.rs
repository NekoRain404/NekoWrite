use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const SEARCH_COUNT: [PluralBranch; 3] = [
    PluralBranch::new(One, "{count} coincidencia"),
    PluralBranch::new(Many, "{count} coincidencias"),
    PluralBranch::new(Other, "{count} coincidencias"),
];

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSearchLabel, "Buscar en pestañas de Markdown abiertas"),
        RawMessage::plain(
            NoteSearchPlaceholder,
            "Buscar en pestañas de Markdown abiertas",
        ),
        RawMessage::plain(NoteSearchClear, "Limpiar"),
        RawMessage::plain(NoteSearchNoTabs, "No hay pestañas de Markdown abiertas."),
        RawMessage::plain(
            NoteSearchEmptyQuery,
            "Escribe para buscar en las pestañas de Markdown abiertas.",
        ),
        RawMessage::plain(
            NoteSearchNoResults,
            "No hay coincidencias en las pestañas de Markdown abiertas.",
        ),
        RawMessage::plural(NoteSearchCount, &SEARCH_COUNT),
        RawMessage::plain(
            NoteSearchTruncated,
            "Mostrando las primeras {limit} de {total} coincidencias.",
        ),
        RawMessage::plain(NoteSearchPositionTitle, "Título"),
        RawMessage::plain(NoteSearchPositionLine, "Línea {line}"),
        RawMessage::plain(
            NoteSearchResultAccessible,
            "#{display} {title}; {position}; {snippet}",
        ),
        RawMessage::plain(NotePaletteLabel, "Paleta de comandos"),
        RawMessage::plain(NotePaletteInputLabel, "Escribe un comando"),
        RawMessage::plain(NotePalettePlaceholder, "Escribe un comando"),
        RawMessage::plain(
            NotePaletteNoCommands,
            "No hay comandos disponibles en este momento.",
        ),
        RawMessage::plain(NotePaletteNoMatches, "No hay comandos coincidentes."),
        RawMessage::plain(NotePaletteStale, "Ese comando no está disponible ahora."),
        RawMessage::plain(NoteCommandNewMd, "Nuevo Markdown (.md)"),
        RawMessage::plain(NoteCommandSave, "Guardar"),
        RawMessage::plain(NoteCommandCloseTab, "Cerrar pestaña"),
        RawMessage::plain(
            NoteCommandSearchTabs,
            "Buscar en pestañas de Markdown abiertas",
        ),
    ]
}
