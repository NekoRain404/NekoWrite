use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexSave, "Guardar…"),
        RawMessage::plain(TexSavePending, "Esperando una ubicación para guardar…"),
        RawMessage::plain(TexSaveRunning, "Guardando…"),
        RawMessage::plain(TexSaveSaved, "Guardado en el archivo seleccionado."),
        RawMessage::plain(
            TexSaveStillDirty,
            "Se guardó la versión capturada; las ediciones posteriores siguen sin guardarse.",
        ),
        RawMessage::plain(
            TexSaveCancelled,
            "Se canceló el guardado; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            TexSaveExists,
            "El archivo seleccionado ya existe; no se sobrescribió nada.",
        ),
        RawMessage::plain(
            TexSaveNotCreated,
            "No se pudo guardar el archivo; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            TexSaveNotTex,
            "El nombre del archivo seleccionado debe terminar en .tex; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            TexSaveUnknown,
            "No se pudo confirmar el guardado; es posible que el archivo se haya creado o no. Guardar y cerrar están bloqueados porque el resultado es desconocido.",
        ),
        RawMessage::plain(TexSaveBound, "No hay cambios sin guardar."),
        RawMessage::plain(
            TexSaveBlocked,
            "No se puede guardar mientras otra operación está en curso.",
        ),
        RawMessage::plain(
            TexSaveNotStarted,
            "No se pudo iniciar el guardado; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            TexSaveStale,
            "No se pudo aplicar el resultado del guardado porque la pestaña cambió; es posible que el archivo se haya creado o no. Compruébalo antes de reintentar.",
        ),
        RawMessage::plain(TexSaveBoundAction, "Guardar"),
        RawMessage::plain(TexSaveReplaced, "Guardado en el archivo."),
        RawMessage::plain(
            TexSaveReplaceCancelled,
            "Se canceló el guardado; no se sobrescribió nada.",
        ),
        RawMessage::plain(
            TexSaveReplaceUnknown,
            "No se pudo confirmar el guardado; es posible que el archivo se haya reemplazado o no. Guardar y cerrar están bloqueados porque el resultado es desconocido.",
        ),
        RawMessage::plain(
            TexSaveReplaceNotStarted,
            "No se pudo iniciar el guardado; no se sobrescribió nada.",
        ),
        RawMessage::plain(
            TexSaveReplaceStale,
            "No se pudo aplicar el resultado del guardado porque la pestaña cambió; es posible que el archivo se haya reemplazado o no. Compruébalo antes de reintentar.",
        ),
        RawMessage::plain(
            TexSaveReplacedStale,
            "El archivo se reemplazó, pero la pestaña cambió antes de aplicar el guardado; esta pestaña no se marcó como guardada.",
        ),
        RawMessage::plain(
            TexSaveNoBaseline,
            "No se puede guardar este archivo porque su línea base verificada no está disponible; no se sobrescribió nada.",
        ),
        RawMessage::plain(
            TexSaveChanged,
            "El archivo cambió en disco desde la última vez que se guardó; no se sobrescribió nada. Tus cambios siguen sin guardar.",
        ),
        RawMessage::plain(
            TexSaveMissing,
            "El archivo guardado o su carpeta ya no existe; no se sobrescribió nada. Tus cambios siguen sin guardar.",
        ),
        RawMessage::plain(
            TexSaveUnsafe,
            "El archivo guardado o su carpeta no es seguro para reemplazarlo; no se sobrescribió nada. Tus cambios siguen sin guardar.",
        ),
        RawMessage::plain(
            TexSavePermission,
            "No se pudo sobrescribir el archivo: permiso denegado; no se sobrescribió nada. Tus cambios siguen sin guardar.",
        ),
        RawMessage::plain(
            TexSaveReplaceFailed,
            "No se pudo sobrescribir el archivo debido a un error del sistema operativo; no se sobrescribió nada. Tus cambios siguen sin guardar.",
        ),
        RawMessage::plain(
            TexSaveTooLarge,
            "El documento supera el límite de guardado de 8 MiB; no se sobrescribió nada.",
        ),
    ]
}
