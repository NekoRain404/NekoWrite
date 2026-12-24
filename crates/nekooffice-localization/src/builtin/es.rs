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
            "Autorice una carpeta de datos para cambiar y guardar la configuración de apariencia. La configuración está desactivada.",
        ),
        RawMessage::plain(StatusLoading, "Cargando configuración guardada…"),
        RawMessage::plain(
            StatusDefault,
            "Se está usando la configuración de apariencia predeterminada. Los cambios crearán settings.json.",
        ),
        RawMessage::plain(
            StatusLoaded,
            "Configuración de apariencia cargada desde la carpeta de datos.",
        ),
        RawMessage::plain(
            StatusSavingColor,
            "Guardando la configuración de apariencia…",
        ),
        RawMessage::plain(StatusSavingLocale, "Guardando idioma…"),
        RawMessage::plain(
            StatusSavedColor,
            "Configuración de apariencia guardada en la carpeta de datos.",
        ),
        RawMessage::plain(StatusSavedLocale, "Idioma guardado en la carpeta de datos."),
        RawMessage::plain(
            StatusFailedColor,
            "La apariencia se aplicó en esta sesión, pero no se guardó; esta escritura no modificó settings.json.",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "El idioma se aplicó en esta sesión, pero no se guardó; esta escritura no modificó settings.json.",
        ),
        RawMessage::plain(
            StatusUncertain,
            "El resultado del guardado es incierto; la configuración de apariencia solo se aplica en esta sesión. El archivo guardado no se volvió a modificar.",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json no es válido; no se modificó. En esta sesión se usa la apariencia integrada y las reglas de movimiento del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json usa un esquema no compatible; no se modificó. En esta sesión se usa la apariencia integrada y las reglas de movimiento del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "No se pudo leer settings.json de forma segura; no se modificó. En esta sesión se usa la apariencia integrada y las reglas de movimiento del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "Los permisos de la carpeta de datos no son seguros para la configuración; la configuración está desactivada y se usa la apariencia integrada con las reglas de movimiento del sistema.",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "La autorización de la carpeta de datos ya no está vigente; se restauraron la apariencia integrada y las reglas de movimiento del sistema para esta sesión y la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "La configuración es de solo lectura; en esta sesión se usa la apariencia integrada con las reglas de movimiento del sistema.",
        ),
        RawMessage::plain(ThemeTitle, "Tema"),
        RawMessage::plain(ThemeBuiltin, "Integrado"),
        RawMessage::plain(ReducedMotionTitle, "Reducir movimiento"),
        RawMessage::plain(ReducedMotionOnSystem, "Activado (sistema)"),
        RawMessage::plain(ReducedMotionOffSystem, "Desactivado (sistema)"),
        RawMessage::plain(
            ReducedMotionUnavailable,
            "Activado — no se pudo leer la configuración del sistema",
        ),
        RawMessage::plain(
            ReducedMotionLoading,
            "Cargando la configuración de movimiento del sistema…",
        ),
        RawMessage::plain(
            ThemeUnavailableWarning,
            "El tema guardado \"{id}\" no está disponible. Se está usando el tema integrado. Se conservará hasta que elija un tema.",
        ),
        RawMessage::plain(
            SystemColorUnknownInitialWarning,
            "El esquema de color del sistema no está disponible. Se usará Claro en esta sesión.",
        ),
        RawMessage::plain(
            SystemColorUnknownKeepingLastWarning,
            "No se pudo leer el esquema de color del sistema. Se mantiene el último esquema conocido hasta que se pueda volver a leer.",
        ),
        RawMessage::plain(
            MotionUnknownWarning,
            "No se pudo leer la configuración de reducción de movimiento del sistema; el movimiento está desactivado.",
        ),
        RawMessage::plain(
            SubscriptionUnavailableWarning,
            "Los cambios del sistema pueden no actualizarse hasta que esta ventana vuelva a tener el foco.",
        ),
        RawMessage::plain(
            TokenFallbackWarning,
            "Faltan algunos colores del tema; se están usando colores alternativos seguros.",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
