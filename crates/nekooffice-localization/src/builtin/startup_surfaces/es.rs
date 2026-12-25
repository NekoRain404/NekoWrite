use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(MigrationIntentAction, "Registrar intención de migración…"),
        RawMessage::plain(
            MigrationIntentConfirmTitle,
            "Registrar intención de migración",
        ),
        RawMessage::plain(
            MigrationIntentConfirmNote,
            "Esto solo crea un marcador de intención de migración pendiente. No se copian datos y no se verifica, selecciona ni migra ninguna carpeta.",
        ),
        RawMessage::plain(MigrationIntentTargetLabel, "Ubicación propuesta (ausente)"),
        RawMessage::plain(
            MigrationIntentMarkerLabel,
            "Marcador de intención de migración pendiente (ausente; se creará)",
        ),
        RawMessage::plain(
            MigrationIntentImpact,
            "Solo se creará el marcador de intención de migración pendiente. No se copian datos de migración; no se verifica, selecciona ni cambia ninguna carpeta; no se abren configuración, documentos ni servicios.",
        ),
        RawMessage::plain(MigrationIntentConfirmAction, "Registrar intención"),
        RawMessage::plain(
            MigrationIntentRunningTitle,
            "Registrando intención de migración",
        ),
        RawMessage::plain(
            MigrationIntentRunningMessage,
            "Creando el marcador de intención de migración pendiente…",
        ),
        RawMessage::plain(
            MigrationIntentRunningCancelRequested,
            "Se solicitó la cancelación; esperando a que se detenga la operación de intención…",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeRecorded,
            "Intención de migración registrada",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeAlreadyRecorded,
            "La intención de migración ya está registrada",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeNotConfirmed,
            "Intención de migración sin confirmar",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeNotRecorded,
            "Intención de migración no registrada",
        ),
        RawMessage::plain(
            LegacyPreviewTitle,
            "Vista previa de la carpeta heredada (solo lectura)",
        ),
        RawMessage::plain(
            LegacyPreviewNote,
            "Lista de solo lectura de las entradas de nivel superior de la carpeta heredada. No se leen los contenidos de los archivos.",
        ),
        RawMessage::plain(
            LegacyPreviewBoundary,
            "No se copian, crean, modifican ni migran entradas ni contenidos de archivos; los metadatos de hora de acceso del sistema de archivos aún pueden actualizarse.",
        ),
        RawMessage::plain(
            LegacyPreviewRunningMessage,
            "Listando entradas de nivel superior (solo lectura). No se leen los contenidos de los archivos.",
        ),
        RawMessage::plain(
            LegacyPreviewEmpty,
            "No se encontraron entradas de nivel superior.",
        ),
        RawMessage::plain(
            LegacyPreviewTruncated,
            "Truncado: solo se muestra un prefijo acotado de las entradas de nivel superior. Pueden existir más entradas.",
        ),
        RawMessage::plain(
            LegacyPreviewSymlinkNote,
            "Las entradas de enlace simbólico se listan sin seguirlas.",
        ),
        RawMessage::plain(
            LegacyPreviewSpecialNote,
            "Las entradas especiales se listan solo desde metadatos; no se abren ni se leen.",
        ),
        RawMessage::plain(
            LegacyPreviewSizeOverflow,
            "El total de tamaños de archivos regulares listados es demasiado grande para mostrarlo de forma segura.",
        ),
        RawMessage::plain(
            LegacyPreviewCount,
            "Entradas de nivel superior listadas: {count}",
        ),
        RawMessage::plain(
            LegacyPreviewCountTruncated,
            "Entradas de nivel superior listadas: {count} (truncado; pueden existir más entradas)",
        ),
        RawMessage::plain(
            LegacyPreviewTypes,
            "Tipos listados: directorios {directories}, archivos regulares {regular_files}, enlaces simbólicos {symlinks}, FIFO {fifos}, sockets {sockets}, dispositivos de bloque {block_devices}, dispositivos de carácter {character_devices}, desconocidos {unknown}",
        ),
        RawMessage::plain(
            LegacyPreviewSize,
            "Tamaños de archivos regulares listados (solo metadatos; no se leen contenidos): {bytes} bytes",
        ),
        RawMessage::plain(
            LegacyPreviewSizePartial,
            "Tamaños de archivos regulares listados (solo metadatos; no se leen contenidos; parcial): {bytes} bytes",
        ),
        RawMessage::plain(LegacyPreviewEntryKindDirectory, "directorio"),
        RawMessage::plain(LegacyPreviewEntryKindRegularFile, "archivo regular"),
        RawMessage::plain(
            LegacyPreviewEntryKindSymlink,
            "enlace simbólico (no seguido)",
        ),
        RawMessage::plain(LegacyPreviewEntryKindFifo, "FIFO (no abierto)"),
        RawMessage::plain(LegacyPreviewEntryKindSocket, "socket (no abierto)"),
        RawMessage::plain(
            LegacyPreviewEntryKindBlockDevice,
            "dispositivo de bloque (no abierto)",
        ),
        RawMessage::plain(
            LegacyPreviewEntryKindCharacterDevice,
            "dispositivo de carácter (no abierto)",
        ),
        RawMessage::plain(
            LegacyPreviewEntryKindUnknown,
            "tipo desconocido (no abierto)",
        ),
        RawMessage::plain(
            LegacyPreviewEntrySize,
            "Tamaño: {bytes} bytes (solo metadatos; no se leen contenidos)",
        ),
        RawMessage::plain(LegacyPreviewEntrySizeNotShown, "Tamaño: no mostrado"),
        RawMessage::plain(
            ReconciliationTitle,
            "Intención de migración pendiente (solo lectura)",
        ),
        RawMessage::plain(
            ReconciliationNote,
            "Revisión de solo lectura del marcador de intención de migración pendiente. No se migra, verifica, sobrescribe ni elimina nada.",
        ),
        RawMessage::plain(
            ReconciliationCurrentSourceLabel,
            "Ubicación heredada actual (sin verificar)",
        ),
        RawMessage::plain(
            ReconciliationCurrentTargetLabel,
            "Ubicación propuesta actual",
        ),
        RawMessage::plain(
            ReconciliationMarkerLabel,
            "Marcador de intención de migración pendiente",
        ),
        RawMessage::plain(
            ReconciliationRunningMessage,
            "Leyendo el marcador de intención de migración pendiente (solo lectura)…",
        ),
        RawMessage::plain(
            ReconciliationRecordSourceLabel,
            "Origen heredado registrado",
        ),
        RawMessage::plain(
            ReconciliationRecordTargetLabel,
            "Destino propuesto registrado",
        ),
        RawMessage::plain(ReconciliationRecordFormat, "Formato del registro: {format}"),
        RawMessage::plain(
            ReconciliationRecordConfirmation,
            "Versión de confirmación: {version}",
        ),
        RawMessage::plain(ReconciliationCopyReview, "Copiar informe de revisión"),
        RawMessage::plain(
            StartupLegacyFolderUnverified,
            "Carpeta heredada (sin verificar)",
        ),
        RawMessage::plain(
            StartupRunningNoteWrite,
            "Cerrar vuelve a Inicio; la escritura en curso no se interrumpe y su resultado tardío se descarta.",
        ),
        RawMessage::plain(
            StartupRunningNoteRead,
            "Cerrar vuelve a Inicio; la lectura en curso no se interrumpe y su resultado tardío se descarta.",
        ),
    ]
}
