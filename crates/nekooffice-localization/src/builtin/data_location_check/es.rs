use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        DataLocationSummaryChecking => "Comprobando las ubicaciones de datos…",
        DataLocationSummaryIndeterminate => "No se puede determinar el estado de la migración. No se cambió nada.",
        DataLocationSummaryReconciliationRequired => "Es posible que una migración no haya terminado. Reconcilia antes de continuar.",
        DataLocationSummaryConflictCheckRequired => "Ambas ubicaciones existen. Verifícalas antes de cualquier migración.",
        DataLocationSummaryNewLocationNeedsVerification => "La ubicación propuesta existe y aún necesita verificación.",
        DataLocationSummaryLegacyLocationNeedsMigrationReview => "Revisa la migración de la ubicación heredada a la ubicación propuesta. Ahora no se copiará nada.",
        DataLocationSummaryCheckedTargetsAbsent => "No se encontró ninguna de las entradas comprobadas. Otros datos pueden existir todavía.",
        DataLocationRowConfiguration => "Configuración de ubicaciones de datos",
        DataLocationRowNekoOffice => "Ubicación de datos de NekoOffice (XDG_DATA_HOME/nekooffice)",
        DataLocationRowLegacy => "Ubicación de datos heredada de NekoOffice (XDG_DATA_HOME/dev.nekowite.app)",
        DataLocationRowMigrationMarker => "Marcador de intención de migración pendiente (XDG_DATA_HOME/nekooffice.migration)",
        DataLocationCopyReport => "Copiar informe de comprobación",
        DataLocationCopyPending => "Solicitando la copia al portapapeles…",
        DataLocationCopyStatusWritten => "Informe copiado al portapapeles.",
        DataLocationCopyStatusRequested => "Se solicitó la copia al portapapeles; la plataforma no confirma si el portapapeles la aceptó.",
        DataLocationCopyErrorClipboardRefused => "El portapapeles rechazó la copia; no se copió ningún informe.",
        DataLocationCopyErrorTicketExhausted => "No se pudo copiar el informe porque el ticket en memoria está agotado.",
        DataLocationCopyErrorNoReport => "No hay ningún informe completado disponible para copiar.",
    }
}
