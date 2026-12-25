use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(
            NoteHomeMarkdownNotice,
            "Código fuente de Markdown: crea una pestaña, abre una copia en memoria o abre un archivo de Markdown desde el disco. Guardar un archivo abierto desde el disco actualiza ese archivo tras una comprobación de seguridad; usa Guardar una copia para crear un archivo nuevo.",
        ),
        RawMessage::plain(
            NoteTemplatesNotice,
            "Las plantillas no están conectadas en este fragmento (no hay bóveda ni catálogo). Las pestañas de Markdown siguen abiertas mientras visitas la página de plantillas; crea o abre una desde Inicio.",
        ),
        RawMessage::plain(
            NoteOpenMemoryLabel,
            "Abrir archivo Markdown (solo en memoria)…",
        ),
        RawMessage::plain(NoteOpenPending, "Esperando la selección de un archivo…"),
        RawMessage::plain(
            NoteOpenCancelled,
            "No se seleccionó ningún archivo; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(NoteOpenReading, "Leyendo el archivo seleccionado…"),
        RawMessage::plain(
            NoteNewFailed,
            "No se pudo abrir una nueva pestaña en memoria: la secuencia de documentos en memoria está agotada.",
        ),
        RawMessage::plain(
            NoteOpenedCopyNotice,
            "Abierto solo como copia en memoria; el archivo original no se modifica. Guardar escribe un archivo nuevo y nunca sobrescribe el original.",
        ),
        RawMessage::plain(
            NoteOpenedDiskNotice,
            "Abierto desde el archivo original. Guardar vuelve a escribir en este archivo tras una comprobación de seguridad; usa Guardar una copia para crear un archivo nuevo.",
        ),
        RawMessage::plain(NoteEditorLabel, "Código fuente de Markdown"),
        RawMessage::plain(NoteEditorPlaceholder, "Escribe código fuente de Markdown…"),
        RawMessage::plain(
            NoteMemorySourceTitle,
            "Código fuente en memoria (sin guardar)",
        ),
        RawMessage::plain(NoteDocumentSourceTitle, "Código fuente del documento"),
        RawMessage::plain(
            NoteEditRejected,
            "Edición rechazada; el código fuente se restauró al último texto en memoria aceptado.",
        ),
        RawMessage::plain(NoteRevision, "Revisión {revision}"),
        RawMessage::plain(NoteUntitledMd, "MD sin título"),
        RawMessage::plain(NoteUntitledMdx, "MDX sin título"),
        RawMessage::plain(
            NoteInputPending,
            "Primero termina (Enter) o cancela (Esc) la composición del método de entrada.",
        ),
        RawMessage::plain(
            NoteOpenTooLargeMemory,
            "El archivo seleccionado supera el límite de 8 MiB solo en memoria; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteOpenNotMarkdown,
            "El archivo seleccionado no es un archivo .md o .mdx; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteOpenInvalidText,
            "El archivo seleccionado no es texto UTF-8 válido; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteOpenUnreadable,
            "No se pudo leer el archivo seleccionado; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteOpenStateChanged,
            "No se abrió el archivo porque cambió el estado de la ventana; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteOpenTicketExhausted,
            "No se pudo iniciar la selección de archivo porque el ticket en memoria está agotado; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteOpenSequenceExhausted,
            "No se pudo abrir una nueva pestaña en memoria: la secuencia de documentos en memoria está agotada.",
        ),
        RawMessage::plain(
            NoteDiskDialogUnavailable,
            "El diálogo de archivos no está disponible; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskPathInvalid,
            "La ruta seleccionada no se puede usar como archivo de Markdown; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskTooLarge,
            "El archivo seleccionado supera el límite de apertura de 8 MiB; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskMissing,
            "El archivo seleccionado ya no existe; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskUnsafe,
            "La ruta seleccionada no es un archivo normal seguro; no se abrió y no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskUnsafePath,
            "La ruta seleccionada contiene un enlace simbólico; no se siguió y no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskParentMissing,
            "La carpeta del archivo seleccionado ya no existe; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskParentNotDirectory,
            "El elemento padre del archivo seleccionado no es un directorio; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskPermission,
            "No se pudo leer el archivo seleccionado: permiso denegado; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskUnsupported,
            "Este sistema no puede abrir de forma segura el archivo seleccionado; no se intentó ninguna alternativa y no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskChanged,
            "El archivo seleccionado cambió mientras se leía; no se abrió ninguna pestaña. Vuelve a abrirlo para intentarlo de nuevo.",
        ),
        RawMessage::plain(
            NoteDiskSequenceExhausted,
            "No se pudo abrir una nueva pestaña de archivo: la secuencia de documentos en memoria está agotada.",
        ),
        RawMessage::plain(
            NoteDiskBusy,
            "Otra operación de archivo aún se está terminando; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskFormatConflict,
            "El archivo seleccionado ya está abierto con otro formato de Markdown; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            NoteDiskWorkerPanic,
            "El proceso de apertura de archivos se detuvo inesperadamente; no se añadió ninguna pestaña.",
        ),
    ]
}
