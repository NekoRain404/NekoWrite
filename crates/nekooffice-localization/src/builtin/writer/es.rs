use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenWriter, "Abrir DOCX/ODT…"),
        RawMessage::plain(WriterOpenPending, "Esperando un archivo DOCX u ODT…"),
        RawMessage::plain(WriterOpenReading, "Leyendo la vista previa de DOCX/ODT…"),
        RawMessage::plain(
            WriterOpenCancelled,
            "Apertura cancelada; no se creó ninguna pestaña.",
        ),
        RawMessage::plain(
            WriterOpenUnsupported,
            "Esta vista previa solo puede abrir archivos .docx y .odt.",
        ),
        RawMessage::plain(
            WriterOpenTooLarge,
            "El documento seleccionado supera los límites de tamaño o archivo de la vista previa; no se creó ninguna pestaña.",
        ),
        RawMessage::plain(
            WriterOpenInvalid,
            "El archivo seleccionado no es un documento DOCX u ODT válido; no se creó ninguna pestaña.",
        ),
        RawMessage::plain(
            WriterOpenPasswordProtected,
            "Esta vista previa no admite documentos protegidos con contraseña; no se creó ninguna pestaña.",
        ),
        RawMessage::plain(
            WriterOpenStateChanged,
            "No se pudo abrir el documento porque la ventana cambió; no se creó ninguna pestaña.",
        ),
        RawMessage::plain(
            WriterOpenExhausted,
            "Se agotó la secuencia de solicitudes de apertura; no se creó ninguna pestaña.",
        ),
        RawMessage::plain(
            WriterOpenFailed,
            "No se pudo preparar la vista previa del documento; no se creó ninguna pestaña.",
        ),
        RawMessage::plain(
            WriterOpenLimitReached,
            "Se alcanzó el límite de vistas previas de Writer; cierre primero una pestaña de vista previa.",
        ),
        RawMessage::plain(WriterPreviewBadge, "Vista previa de texto de solo lectura"),
        RawMessage::plain(
            WriterPreviewNotice,
            "Vista previa de texto sin formato de solo lectura. No se muestran formato, tablas, imágenes, encabezados/pies, fórmulas, campos sin caché, eliminaciones registradas ni texto oculto.",
        ),
        RawMessage::plain(
            WriterPreviewTruncated,
            "La vista previa se truncó a los primeros 262.144 caracteres; Guardar una copia sigue escribiendo el archivo original completo.",
        ),
        RawMessage::plain(WriterCopy, "Guardar una copia…"),
        RawMessage::plain(WriterCopyPending, "Esperando una ubicación de guardado…"),
        RawMessage::plain(WriterCopyRunning, "Guardando una copia…"),
        RawMessage::plain(
            WriterCopySaved,
            "Se copió el archivo original en la ruta seleccionada.",
        ),
        RawMessage::plain(
            WriterCopyCancelled,
            "Se canceló Guardar una copia; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            WriterCopyExists,
            "El archivo seleccionado ya existe; no se sobrescribió nada.",
        ),
        RawMessage::plain(
            WriterCopyNotCreated,
            "No se pudo crear la copia; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            WriterCopyWrongType,
            "El archivo seleccionado debe conservar la extensión .docx o .odt original; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            WriterCopyUnknown,
            "No se pudo confirmar el resultado de la copia; el archivo seleccionado puede existir o no. Compruébelo antes de reintentar.",
        ),
        RawMessage::plain(
            WriterCopyNotStarted,
            "No se pudo iniciar Guardar una copia; no se escribió ningún archivo.",
        ),
        RawMessage::plain(
            WriterCopyStale,
            "No se pudo aplicar el resultado de la copia porque la pestaña cambió; el archivo puede haberse creado o no. Compruébelo antes de reintentar.",
        ),
        RawMessage::plain(
            WriterCopyBlocked,
            "Guardar una copia no está disponible mientras hay otra operación en curso.",
        ),
    ]
}
