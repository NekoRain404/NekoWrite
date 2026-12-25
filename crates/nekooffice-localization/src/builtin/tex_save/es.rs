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
        RawMessage::plain(
            TexSaveBound,
            "Este archivo ya se creó; en este corte no se pueden realizar más guardados.",
        ),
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
    ]
}
