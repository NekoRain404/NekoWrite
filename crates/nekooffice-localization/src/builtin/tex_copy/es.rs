use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexCopyAction, "Guardar una copia…"),
        RawMessage::plain(TexCopyPending, "Esperando una ruta para el nuevo archivo…"),
        RawMessage::plain(TexCopyRunning, "Guardando una copia…"),
        RawMessage::plain(
            TexCopySaved,
            "Se guardó una copia del origen tal como estaba al iniciar esta acción en el nuevo archivo seleccionado. Esta pestaña y su estado de guardado no cambiaron.",
        ),
        RawMessage::plain(
            TexCopyCancelled,
            "Se canceló el guardado de la copia; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            TexCopyNotCreated,
            "No se pudo escribir la copia; no se creó ningún archivo nuevo.",
        ),
        RawMessage::plain(
            TexCopyUnknown,
            "No se pudo confirmar la copia; es posible que el archivo seleccionado exista o no. Comprueba la ruta antes de reintentar. Esta pestaña no cambió.",
        ),
        RawMessage::plain(
            TexCopyNotStarted,
            "No se pudo iniciar la copia; no se escribió ningún archivo.",
        ),
    ]
}
