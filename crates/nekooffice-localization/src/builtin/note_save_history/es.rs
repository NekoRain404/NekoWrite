use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        NoteSaveHistoryAction => "Historial de guardado…",
        NoteSaveHistoryTitle => "Historial de guardado",
        NoteSaveHistoryDescription => "Versiones guardadas antes de que se sobrescribiera este archivo. Restaurar crea una copia nueva; no cambia el archivo actual ni esta pestaña.",
        NoteSaveHistoryEmpty => "Todavía no hay versiones guardadas para este archivo.",
        NoteSaveHistoryLoading => "Cargando el historial de guardado…",
        NoteSaveHistoryUnavailable => "El historial de guardado no está disponible para la carpeta de datos actual. No se cambió ningún archivo.",
        NoteSaveHistoryLoadFailed => "No se pudo cargar el historial de guardado. Inténtalo de nuevo.",
        NoteSaveHistoryEarlierPath => "Historial de una ruta anterior — confirma antes de restaurar",
        NoteSaveHistoryConfirm => "Estas versiones pueden pertenecer a otro archivo en esta ruta. Restaurar como copia de todos modos…",
        NoteSaveHistoryUnreconciled => "Sin reconciliar — conservado por seguridad",
        NoteSaveHistoryProtected => "Protegido",
        NoteSaveHistoryRestore => "Restaurar como copia…",
        NoteSaveHistoryRestoreConfirm => "Restaurar como copia de todos modos…",
        NoteSaveHistoryRestoring => "Restaurando la versión del historial…",
        NoteSaveHistoryRetry => "Reintentar",
        NoteSaveHistoryTicketExhausted => "No se pudo iniciar la operación del historial porque el ticket en memoria está agotado.",
        NoteSaveHistoryVersionRow => "Versión {sequence} · {bytes} bytes · {captured_at_ms} ms",
        NoteSaveHistoryCurrentDocument => "Documento actual",
        NoteSaveHistoryRestoreTargetExists => "Ya existe un archivo en esa ubicación. Elige un nombre nuevo; no se sobrescribió nada.",
        NoteSaveHistoryRestoreExpired => "Esta versión del historial ya no está disponible; vuelve a abrir el historial de guardado.",
        NoteSaveHistoryRestoreIntegrity => "Esta versión del historial no superó la comprobación de integridad y no se restauró.",
        NoteSaveHistoryRestoreCancelled => "Se canceló la restauración; no se creó ninguna copia.",
        NoteSaveHistoryRestoreStale => "La versión del historial o el documento seleccionado cambió; no se creó ninguna copia.",
        NoteSaveHistoryRestoreCreateFailed => "No se pudo crear la copia. El archivo y la pestaña actuales no cambiaron.",
        NoteSaveHistoryRestoreTooLarge => "Esta versión del historial supera el límite de copia actual de 8 MB y no se restauró.",
        NoteSaveHistoryRestoreDialogFailed => "El diálogo de restauración no está disponible; no se creó ninguna copia.",
        NoteSaveHistoryRestoreExtension => "El nombre de archivo seleccionado debe terminar en .md o .mdx; no se creó ninguna copia.",
        NoteSaveHistoryRestorePathInvalid => "La ruta seleccionada no se puede usar como archivo nuevo; no se creó ninguna copia.",
        NoteSaveHistoryRestoreReadbackMismatch => "La copia se creó en la ubicación seleccionada, pero su contenido no coincidía con la versión del historial seleccionada; no se abrió. La copia se conservó.",
        NoteSaveHistoryRestoreReadbackUnverified => "La copia se creó en la ubicación seleccionada, pero no se pudo verificar; no se abrió. La copia se conservó.",
        NoteSaveHistoryRestoreOpenFailed => "La copia se creó en la ubicación seleccionada, pero no se pudo abrir en una pestaña nueva. La copia se conservó. El archivo y la pestaña actuales no cambiaron.",
        NoteSaveHistoryRestoreBusy => "Otra operación de archivo aún se está terminando; no se creó ninguna copia.",
    }
}
