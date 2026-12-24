use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 3] = [
    PluralBranch::new(One, "{count} elemento seleccionado"),
    PluralBranch::new(Many, "{count} elementos seleccionados"),
    PluralBranch::new(Other, "{count} elementos seleccionados"),
];

pub(super) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(SettingsTitle, "Configuración"),
        RawMessage::plain(ColorSchemeTitle, "Esquema de color"),
        RawMessage::plain(ColorSystem, "Sistema"),
        RawMessage::plain(ColorLight, "Claro"),
        RawMessage::plain(ColorDark, "Oscuro"),
        RawMessage::plain(LanguageTitle, "Idioma"),
        RawMessage::plain(LanguageSystem, "Sistema"),
        RawMessage::plain(LanguageEnglish, "English"),
        RawMessage::plain(LanguageChineseSimplified, "简体中文"),
        RawMessage::plain(LanguageChineseTraditional, "繁體中文"),
        RawMessage::plain(LanguageJapanese, "日本語"),
        RawMessage::plain(LanguageKorean, "한국어"),
        RawMessage::plain(LanguageSpanish, "Español"),
        RawMessage::plain(
            LanguageRefreshHint,
            "Los cambios de idioma del sistema solo se aplican al volver a esta ventana o usar Actualizar.",
        ),
        RawMessage::plain(LanguageRefresh, "Actualizar"),
        RawMessage::plain(LanguageUnknownOption, "Otro: {tag} (respaldo en inglés)"),
        RawMessage::plain(LanguageOtherOption, "Otro: {tag}"),
        RawMessage::plain(SettingsOpen, "Configuración…"),
        RawMessage::plain(Retry, "Reintentar guardado"),
        RawMessage::plain(Close, "Cerrar"),
        RawMessage::plain(
            StatusRootUnavailable,
            "Autoriza una carpeta de datos para cambiar y guardar el esquema de color. La configuración está desactivada.",
        ),
        RawMessage::plain(StatusLoading, "Cargando configuración guardada…"),
        RawMessage::plain(
            StatusDefault,
            "Se usa el esquema de color predeterminado. Los cambios crearán settings.json.",
        ),
        RawMessage::plain(
            StatusLoaded,
            "Esquema de color cargado desde la carpeta de datos.",
        ),
        RawMessage::plain(StatusSavingColor, "Guardando esquema de color…"),
        RawMessage::plain(StatusSavingLocale, "Guardando idioma…"),
        RawMessage::plain(
            StatusSavedColor,
            "Esquema de color guardado en la carpeta de datos.",
        ),
        RawMessage::plain(StatusSavedLocale, "Idioma guardado en la carpeta de datos."),
        RawMessage::plain(
            StatusFailedColor,
            "El esquema de color se aplicó en esta sesión, pero no se guardó; esta escritura no modificó settings.json.",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "El idioma se aplicó en esta sesión, pero no se guardó; esta escritura no modificó settings.json.",
        ),
        RawMessage::plain(
            StatusUncertain,
            "El resultado del guardado es incierto; el esquema de color solo se aplica en esta sesión. El archivo guardado no se volvió a modificar.",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json no es válido; no se modificó. En esta sesión se usa el esquema del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json usa un esquema no compatible; no se modificó. En esta sesión se usa el esquema del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "No se pudo leer settings.json de forma segura; no se modificó. En esta sesión se usa el esquema del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "Los permisos de la carpeta de datos no son seguros para la configuración; está desactivada y se usa el esquema del sistema.",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "La autorización de la carpeta de datos ya no es válida; el esquema volvió a Sistema y la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "La configuración es de solo lectura; la apariencia y el idioma usan Sistema en esta sesión.",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
