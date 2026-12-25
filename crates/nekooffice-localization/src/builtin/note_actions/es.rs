use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSaveCopyAction, "Guardar una copia en un archivo nuevo…"),
        RawMessage::plain(
            NoteSaveCopyPending,
            "Esperando la ruta de un archivo nuevo…",
        ),
        RawMessage::plain(NoteSaveCopyRunning, "Guardando una copia…"),
        RawMessage::plain(
            NoteCopySaved,
            "Se guardó una copia en el archivo nuevo seleccionado. Este documento y su estado de guardado no cambiaron.",
        ),
        RawMessage::plain(
            NoteCopySavedPromptSingle,
            "Se guardó una copia en el archivo nuevo seleccionado. Esta pestaña aún tiene cambios sin guardar; elige Descartar para cerrar o Cancelar para conservarla.",
        ),
        RawMessage::plain(
            NoteCopySavedPromptWindow,
            "Se guardó una copia en el archivo nuevo seleccionado. Esta pestaña aún tiene cambios sin guardar; elige Descartar para continuar cerrando o Cancelar para conservarla.",
        ),
        RawMessage::plain(
            NoteCopyCancelled,
            "Se canceló el guardado de la copia; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyDialogUnavailable,
            "El diálogo de guardado no está disponible; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyPathInvalid,
            "La ruta seleccionada no se puede usar como archivo nuevo; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyExtension,
            "El nombre del archivo seleccionado debe terminar en .md o .mdx; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyTooLarge,
            "La nota supera el límite de copia de 8 MiB; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyTargetExists,
            "El archivo seleccionado ya existe; no se sobrescribió nada.",
        ),
        RawMessage::plain(
            NoteCopyTargetConflict,
            "La ruta seleccionada no se pudo usar de forma segura como archivo nuevo; no se sobrescribió ni escribió nada.",
        ),
        RawMessage::plain(
            NoteCopyParentMissing,
            "La carpeta del archivo seleccionado ya no existe; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyParentNotDirectory,
            "El elemento padre del archivo seleccionado no es un directorio; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopySymlink,
            "La ruta seleccionada es un enlace simbólico o contiene uno; no se siguió y no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyPermission,
            "No se pudo escribir en la carpeta seleccionada: permiso denegado; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyUnsupported,
            "La apertura segura de solo creación requerida no es compatible aquí; no se intentó ninguna alternativa y no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyOsError,
            "No se pudo escribir la copia por un error del sistema operativo; no se creó ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyCancelledPrePublish,
            "Se canceló el guardado de la copia antes de publicar el archivo; no se creó ningún archivo nuevo.",
        ),
        RawMessage::plain(
            NoteCopyNotPublished,
            "No se pudo escribir la copia; no se creó ningún archivo nuevo.",
        ),
        RawMessage::plain(
            NoteCopyUnconfirmed,
            "No se pudo confirmar la copia; el archivo seleccionado puede existir o no. Comprueba la ruta antes de reintentar.",
        ),
        RawMessage::plain(
            NoteCopyStateChanged,
            "La copia no se inició porque cambió el estado de la ventana; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyBusy,
            "Otra operación de copia aún se está terminando; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyTicketExhausted,
            "No se pudo iniciar el guardado de una copia porque el ticket en memoria está agotado; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            NoteCopyWorkerPanic,
            "El proceso de copia se detuvo inesperadamente. El archivo seleccionado puede existir o no; comprueba la ruta.",
        ),
        RawMessage::plain(NoteUndo, "Deshacer"),
        RawMessage::plain(NoteRedo, "Rehacer"),
        RawMessage::plain(
            NoteHistoryRevisionExhausted,
            "No se pudo cambiar el texto porque la secuencia de revisiones está agotada; el historial no cambió.",
        ),
        RawMessage::plain(NoteRenameAction, "Renombrar…"),
        RawMessage::plain(NoteRenameInputLabel, "Título del documento"),
        RawMessage::plain(NoteRenameConfirm, "Guardar título"),
        RawMessage::plain(NoteRenameEmpty, "Introduce un título; el título no cambió."),
        RawMessage::plain(
            NoteRenameTooLong,
            "El título es demasiado largo; el título no cambió.",
        ),
        RawMessage::plain(
            NoteRenameTabMissing,
            "La pestaña ya no está abierta; el título no cambió.",
        ),
    ]
}
