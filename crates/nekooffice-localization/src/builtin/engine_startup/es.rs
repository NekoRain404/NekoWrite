use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(EngineStatusTitle, "Estado del motor"),
        RawMessage::plain(EngineStatusOffice, "Motor de Office"),
        RawMessage::plain(EngineStatusTex, "Motor de TeX"),
        RawMessage::plain(
            EngineStatusWaitingRoot,
            "La comprobación del motor comienza cuando la carpeta de datos está lista. Mientras tanto, las funciones del motor siguen desactivadas.",
        ),
        RawMessage::plain(
            EngineStatusChecking,
            "Comprobando los archivos del motor incluidos…",
        ),
        RawMessage::plain(
            EngineStatusPackMatched,
            "Los archivos del motor coinciden con el manifiesto incluido. Esta compilación no ofrece el protocolo de inicio del worker, por lo que las funciones del motor siguen desactivadas.",
        ),
        RawMessage::plain(
            EngineStatusMissing,
            "Faltan los archivos del motor incluidos. Reinstala el paquete completo de NekoOffice; la edición de código fuente sigue disponible.",
        ),
        RawMessage::plain(
            EngineStatusRootUnavailable,
            "No se pudo abrir la carpeta del motor incluida. Reinstala el paquete completo de NekoOffice y vuelve a intentarlo.",
        ),
        RawMessage::plain(
            EngineStatusRootUnsafe,
            "No se pudo abrir la carpeta del motor incluida de forma segura debido a una ruta no segura. Reinstala el paquete completo de NekoOffice y vuelve a intentarlo.",
        ),
        RawMessage::plain(
            EngineStatusRootPermission,
            "No se pudo leer la carpeta del motor incluida: permiso denegado. Comprueba los permisos de la instalación y vuelve a intentarlo.",
        ),
        RawMessage::plain(
            EngineStatusRootUnsupported,
            "Este sistema no puede abrir de forma segura la carpeta del motor incluida. Comprueba la compatibilidad del sistema y del sistema de archivos; no se intentó ninguna alternativa.",
        ),
        RawMessage::plain(
            EngineStatusUnreadable,
            "No se pudieron leer los archivos del motor incluidos. Reinstala el paquete completo de NekoOffice y vuelve a intentarlo.",
        ),
        RawMessage::plain(
            EngineStatusTooLarge,
            "El manifiesto del motor incluido supera el límite de tamaño admitido. Reinstala el paquete completo de NekoOffice.",
        ),
        RawMessage::plain(
            EngineStatusCorrupt,
            "El manifiesto del motor incluido está dañado. Reinstala el paquete completo de NekoOffice.",
        ),
        RawMessage::plain(
            EngineStatusIncompatible,
            "El motor incluido no coincide con esta compilación de la aplicación. Reinstala un paquete completo de NekoOffice; las funciones del motor siguen desactivadas.",
        ),
        RawMessage::plain(
            EngineStatusResourceInvalid,
            "Los archivos del motor incluidos no superaron la comprobación de integridad. Reinstala el paquete completo de NekoOffice; las funciones del motor siguen desactivadas.",
        ),
        RawMessage::plain(
            EngineStatusCancelled,
            "Se canceló la comprobación del motor. Las funciones del motor siguen desactivadas; vuelve a intentar la comprobación cuando estés listo.",
        ),
        RawMessage::plain(
            EngineStatusStopped,
            "La comprobación del motor se detuvo antes de terminar. Las funciones del motor siguen desactivadas; vuelve a intentar la comprobación.",
        ),
    ]
}
