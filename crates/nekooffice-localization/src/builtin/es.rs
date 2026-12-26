use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 3] = [
    PluralBranch::new(One, "{count} elemento seleccionado"),
    PluralBranch::new(Many, "{count} elementos seleccionados"),
    PluralBranch::new(Other, "{count} elementos seleccionados"),
];

pub(super) fn entries() -> Vec<RawMessage> {
    let mut entries = vec![
        RawMessage::plain(SettingsTitle, "Configuración"),
        RawMessage::plain(ColorSchemeTitle, "Esquema de color"),
        RawMessage::plain(ColorSystem, "Sistema"),
        RawMessage::plain(ColorLight, "Claro"),
        RawMessage::plain(ColorDark, "Oscuro"),
        RawMessage::plain(LanguageTitle, "Idioma"),
        RawMessage::plain(LanguageSystem, "Sistema"),
        RawMessage::plain(LanguageEnglish, "English"),
        RawMessage::plain(LanguageChineseSimplified, "简体中文"),
        RawMessage::plain(LanguageChineseTraditional, "繁體中文"),
        RawMessage::plain(LanguageJapanese, "日本語"),
        RawMessage::plain(LanguageKorean, "한국어"),
        RawMessage::plain(LanguageSpanish, "Español"),
        RawMessage::plain(
            LanguageRefreshHint,
            "Los cambios de idioma del sistema solo se aplican al volver a esta ventana o usar Actualizar.",
        ),
        RawMessage::plain(LanguageRefresh, "Actualizar"),
        RawMessage::plain(LanguageUnknownOption, "Otro: {tag} (respaldo en inglés)"),
        RawMessage::plain(LanguageOtherOption, "Otro: {tag}"),
        RawMessage::plain(SettingsOpen, "Configuración…"),
        RawMessage::plain(Retry, "Reintentar guardado"),
        RawMessage::plain(Close, "Cerrar"),
        RawMessage::plain(
            StatusRootUnavailable,
            "Autorice una carpeta de datos para cambiar y guardar la configuración de apariencia. La configuración está desactivada.",
        ),
        RawMessage::plain(StatusLoading, "Cargando configuración guardada…"),
        RawMessage::plain(
            StatusDefault,
            "Se está usando la configuración de apariencia predeterminada. Los cambios crearán settings.json.",
        ),
        RawMessage::plain(
            StatusLoaded,
            "Configuración de apariencia cargada desde la carpeta de datos.",
        ),
        RawMessage::plain(
            StatusSavingColor,
            "Guardando la configuración de apariencia…",
        ),
        RawMessage::plain(StatusSavingLocale, "Guardando idioma…"),
        RawMessage::plain(
            StatusSavedColor,
            "Configuración de apariencia guardada en la carpeta de datos.",
        ),
        RawMessage::plain(StatusSavedLocale, "Idioma guardado en la carpeta de datos."),
        RawMessage::plain(
            StatusFailedColor,
            "La apariencia se aplicó en esta sesión, pero no se guardó; esta escritura no modificó settings.json.",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "El idioma se aplicó en esta sesión, pero no se guardó; esta escritura no modificó settings.json.",
        ),
        RawMessage::plain(
            StatusUncertain,
            "El resultado del guardado es incierto; la configuración de apariencia solo se aplica en esta sesión. El archivo guardado no se volvió a modificar.",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json no es válido; no se modificó. En esta sesión se usa la apariencia integrada y las reglas de movimiento del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json usa un esquema no compatible; no se modificó. En esta sesión se usa la apariencia integrada y las reglas de movimiento del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "No se pudo leer settings.json de forma segura; no se modificó. En esta sesión se usa la apariencia integrada y las reglas de movimiento del sistema; la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "Los permisos de la carpeta de datos no son seguros para la configuración; la configuración está desactivada y se usa la apariencia integrada con las reglas de movimiento del sistema.",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "La autorización de la carpeta de datos ya no está vigente; se restauraron la apariencia integrada y las reglas de movimiento del sistema para esta sesión y la configuración es de solo lectura.",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "La configuración es de solo lectura; en esta sesión se usa la apariencia integrada con las reglas de movimiento del sistema.",
        ),
        RawMessage::plain(ThemeTitle, "Tema"),
        RawMessage::plain(ThemeBuiltin, "Integrado"),
        RawMessage::plain(ReducedMotionTitle, "Reducir movimiento"),
        RawMessage::plain(ReducedMotionOnSystem, "Activado (sistema)"),
        RawMessage::plain(ReducedMotionOffSystem, "Desactivado (sistema)"),
        RawMessage::plain(
            ReducedMotionUnavailable,
            "Activado — no se pudo leer la configuración del sistema",
        ),
        RawMessage::plain(
            ReducedMotionLoading,
            "Cargando la configuración de movimiento del sistema…",
        ),
        RawMessage::plain(
            ThemeUnavailableWarning,
            "El tema guardado \"{id}\" no está disponible. Se está usando el tema integrado. Se conservará hasta que elija un tema.",
        ),
        RawMessage::plain(
            SystemColorUnknownInitialWarning,
            "El esquema de color del sistema no está disponible. Se usará Claro en esta sesión.",
        ),
        RawMessage::plain(
            SystemColorUnknownKeepingLastWarning,
            "No se pudo leer el esquema de color del sistema. Se mantiene el último esquema conocido hasta que se pueda volver a leer.",
        ),
        RawMessage::plain(
            MotionUnknownWarning,
            "No se pudo leer la configuración de reducción de movimiento del sistema; el movimiento está desactivado.",
        ),
        RawMessage::plain(
            SubscriptionUnavailableWarning,
            "Los cambios del sistema pueden no actualizarse hasta que esta ventana vuelva a tener el foco.",
        ),
        RawMessage::plain(
            TokenFallbackWarning,
            "Faltan algunos colores del tema; se están usando colores alternativos seguros.",
        ),
        RawMessage::plain(TrashOpen, "Papelera…"),
        RawMessage::plain(TrashPanelTitle, "Papelera"),
        RawMessage::plain(TrashMoveOpen, "Mover a la papelera…"),
        RawMessage::plain(TrashMoveConfirm, "Mover a la papelera"),
        RawMessage::plain(TrashCancel, "Cancelar"),
        RawMessage::plain(TrashSaveAndMove, "Guardar y mover"),
        RawMessage::plain(TrashDiscardAndMove, "Descartar y mover"),
        RawMessage::plain(
            TrashSaveFailed,
            "No se pudo guardar. El documento no se movió.",
        ),
        RawMessage::plain(TrashMoving, "Moviendo a la papelera…"),
        RawMessage::plain(
            TrashSourceChanged,
            "Este archivo cambió en el disco. No se movió nada. Revíselo e inténtelo de nuevo.",
        ),
        RawMessage::plain(
            TrashRestoreUnavailable,
            "Abra la bóveda que contiene este documento para restaurarlo.",
        ),
        RawMessage::plain(TrashDeleteDescription, "Esto no se puede deshacer."),
        RawMessage::plain(TrashDeleteConfirm, "Eliminar permanentemente"),
        RawMessage::plain(TrashEmptyTitle, "La papelera está vacía"),
        RawMessage::plain(
            TrashEmptyDescription,
            "Los documentos eliminados permanecen aquí hasta que los elimine permanentemente.",
        ),
        RawMessage::plain(TrashNeedsAttentionGeneric, "Requiere atención"),
        RawMessage::plain(TrashRestoreLabel, "Restaurar"),
        RawMessage::plain(TrashLoading, "Cargando la papelera…"),
        RawMessage::plain(TrashConfirmScope, "esta carpeta de datos"),
        RawMessage::plain(
            TrashMoveUnavailableOutsideRoot,
            "No se puede mover a la papelera un archivo fuera de la carpeta de datos autorizada.",
        ),
        RawMessage::plain(
            TrashMoveFailedNothingChanged,
            "No se pudo mover el documento a la papelera. No se cambió nada.",
        ),
        RawMessage::plain(
            TrashMoveRootChanged,
            "La carpeta de datos autorizada cambió; no se movió nada.",
        ),
        RawMessage::plain(
            TrashRestoreFailed,
            "No se pudo restaurar este documento. No se sobrescribió nada.",
        ),
        RawMessage::plain(TrashListFailed, "No se pudo cargar la papelera."),
        RawMessage::plain(
            TrashMoveNeedsAttention,
            "Requiere atención: la acción de mover necesita recuperación para terminar.",
        ),
        RawMessage::plain(
            TrashRestoreNeedsAttention,
            "Requiere atención: la restauración necesita recuperación para terminar.",
        ),
        RawMessage::plain(
            TrashDeleteNeedsAttention,
            "Requiere atención: la eliminación necesita recuperación para terminar.",
        ),
        RawMessage::plain(
            TrashBusy,
            "Hay una operación de la papelera en curso; inténtelo de nuevo.",
        ),
        RawMessage::plain(
            TrashChangedBeforeMove,
            "Este documento cambió antes de poder moverse. No se movió nada.",
        ),
        RawMessage::plain(TrashMovedNotice, "Documento movido a la papelera."),
        RawMessage::plain(
            TrashTabKept,
            "El documento cambió mientras se movía; la pestaña permaneció abierta.",
        ),
        RawMessage::plain(
            TrashDeleteFailedGeneric,
            "No se pudo eliminar este documento. Sigue en la papelera.",
        ),
        RawMessage::plain(TrashUnreadableEntryName, "[entrada de papelera ilegible]"),
        RawMessage::plain(
            TrashCheckingRestore,
            "Comprobando si el documento se restauró…",
        ),
        RawMessage::plain(TrashMoveConfirmTitle, "¿Mover “{name}” a la papelera?"),
        RawMessage::plain(
            TrashDirtyTitle,
            "¿Guardar los cambios antes de mover “{name}” a la papelera?",
        ),
        RawMessage::plain(TrashCheckingTitle, "Comprobando si se movió “{name}”…"),
        RawMessage::plain(
            TrashRestoreOccupied,
            "No se puede restaurar “{name}” porque su ubicación original está ocupada. No se sobrescribió nada.",
        ),
        RawMessage::plain(TrashDeleteTitle, "¿Eliminar “{name}” permanentemente?"),
        RawMessage::plain(
            TrashDeleteFailed,
            "No se pudo eliminar “{name}”. Sigue en la papelera.",
        ),
        RawMessage::plain(TrashDeleteSuccess, "Se eliminó “{name}” permanentemente."),
        RawMessage::plain(
            TrashRestoreSuccess,
            "Se restauró “{name}” en su ubicación original.",
        ),
        RawMessage::plain(TrashQuarantine, "Cuarentena: {name}"),
        RawMessage::plain(
            TrashMoveConfirmDescription,
            "Saldrá de {vault} y seguirá siendo recuperable hasta que lo elimine permanentemente.",
        ),
        RawMessage::plain(TrashNeedsAttentionReason, "Requiere atención: {reason}"),
        RawMessage::plain(TrashRowBytes, "{size} bytes"),
        RawMessage::plain(TrashRowDeletedAt, "Eliminado: {time}"),
        RawMessage::plain(FontsTitle, "Fuentes"),
        RawMessage::plain(FontSourceTitle, "Origen de fuentes"),
        RawMessage::plain(FontSourceBundled, "Incluidas"),
        RawMessage::plain(FontSourceSystem, "Sistema"),
        RawMessage::plain(FontCjkTitle, "Familia CJK predeterminada"),
        RawMessage::plain(FontLocaleDefault, "Predeterminada del idioma"),
        RawMessage::plain(FontUiRole, "Fuente de interfaz (solo vista previa)"),
        RawMessage::plain(FontSourceRole, "Fuente de texto fuente (solo vista previa)"),
        RawMessage::plain(
            FontEditorRole,
            "Fuente de nota renderizada (solo vista previa)",
        ),
        RawMessage::plain(FontFollowViewDefault, "Seguir la vista predeterminada"),
        RawMessage::plain(FontDefaultOption, "Predeterminada"),
        RawMessage::plain(
            FontPreviewOnly,
            "Solo vista previa: estas preferencias aún no cambian las vistas de la aplicación.",
        ),
        RawMessage::plain(
            FontBundledNotPackaged,
            "Las fuentes Noto CJK incluidas no están empaquetadas en esta compilación.",
        ),
        RawMessage::plain(
            FontBundledCatalogInvalid,
            "El catálogo de fuentes incluidas no es válido y no se instaló.",
        ),
        RawMessage::plain(FontMonospaced, "Monoespaciada"),
        RawMessage::plain(FontProportional, "Proporcional"),
        RawMessage::plain(FontUnknown, "Desconocido"),
        RawMessage::plain(FontUnverified, "No verificado"),
        RawMessage::plain(FontRefresh, "Actualizar"),
        RawMessage::plain(FontRetry, "Reintentar"),
        RawMessage::plain(FontLoadingSystem, "Cargando fuentes del sistema…"),
        RawMessage::plain(
            FontLoadingBundled,
            "Cargando catálogo de fuentes incluidas…",
        ),
        RawMessage::plain(
            FontSystemNotLoaded,
            "Las fuentes del sistema aún no se han cargado.",
        ),
        RawMessage::plain(
            FontCheckingFamily,
            "Comprobando si “{family}” está disponible…",
        ),
        RawMessage::plain(
            FontVerifyFailed,
            "No se pudieron verificar las fuentes del sistema.",
        ),
        RawMessage::plain(
            FontScanFailed,
            "No se pudieron leer las fuentes del sistema.",
        ),
        RawMessage::plain(
            FontScanFailedKeeping,
            "No se pudieron leer las fuentes del sistema. Se conserva la última lista verificada.",
        ),
        RawMessage::plain(FontNoSystemFonts, "No se encontraron fuentes del sistema."),
        RawMessage::plain(
            FontPreviewUnavailable,
            "La vista previa de fuentes no está disponible en esta plataforma.",
        ),
        RawMessage::plain(FontCjkAppliedFamily, "Familia CJK predeterminada: {family}"),
        RawMessage::plain(
            FontCjkAppliedPlatform,
            "Familia CJK predeterminada: plataforma",
        ),
        RawMessage::plain(
            FontUsingSelected,
            "Usando la fuente seleccionada “{family}”.",
        ),
        RawMessage::plain(
            FontUsingDefault,
            "Usando la fuente predeterminada “{family}”.",
        ),
        RawMessage::plain(
            FontUsingPlatform,
            "Usando la fuente predeterminada de la plataforma.",
        ),
        RawMessage::plain(
            FontFallbackBundled,
            "La fuente seleccionada “{family}” no está disponible. Se muestra la alternativa incluida “{fallback}”. Se conservó su elección.",
        ),
        RawMessage::plain(
            FontFallbackPlatform,
            "La fuente seleccionada “{family}” no está disponible. Se muestra la fuente predeterminada de la plataforma. Se conservó su elección.",
        ),
        RawMessage::plain(
            FontInvalidPreference,
            "La configuración de fuentes guardada no es válida y no se modificó. Se usarán los valores predeterminados en esta sesión.",
        ),
        RawMessage::plain(
            FontFutureSource,
            "La configuración de fuentes guardada usa un formato más nuevo. La configuración de fuentes es de solo lectura en esta versión.",
        ),
        RawMessage::plain(FontSaving, "Guardando preferencia de fuente…"),
        RawMessage::plain(
            FontSaved,
            "Preferencia de fuente guardada. Solo vista previa: aún no se aplica a las vistas de la aplicación.",
        ),
        RawMessage::plain(
            FontSavedSession,
            "Guardada solo para esta sesión; solo vista previa: aún no se aplica a las vistas de la aplicación.",
        ),
        RawMessage::plain(
            FontSaveUncertain,
            "El resultado del guardado es incierto; esta preferencia solo se aplica a la vista previa de esta sesión.",
        ),
        RawMessage::plain(HomeNewMd, "Nuevo Markdown (.md)"),
        RawMessage::plain(HomeNewMdx, "Nuevo Markdown (.mdx)"),
        RawMessage::plain(HomeNewLatex, "Nuevo documento LaTeX"),
        RawMessage::plain(HomeOpenLatex, "Abrir archivo LaTeX (solo en memoria)…"),
        RawMessage::plain(TexTabTitle, "LaTeX sin título"),
        RawMessage::plain(TexEditorLabel, "Código fuente de LaTeX"),
        RawMessage::plain(TexSourceBadge, "Código fuente de LaTeX — solo en memoria"),
        RawMessage::plain(TexUndo, "Deshacer edición de LaTeX"),
        RawMessage::plain(TexRedo, "Rehacer edición de LaTeX"),
        RawMessage::plain(TexOpenPending, "Esperando la selección de un archivo…"),
        RawMessage::plain(
            TexOpenCancelled,
            "No se seleccionó ningún archivo; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexOpenNotTex,
            "El archivo seleccionado no es un archivo .tex; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexOpenTooLarge,
            "El archivo seleccionado supera el límite de apertura solo en memoria; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexOpenInvalidText,
            "El archivo seleccionado no es texto UTF-8 sin caracteres NUL; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexOpenUnreadable,
            "No se pudo leer el archivo seleccionado; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexOpenStateChanged,
            "No se abrió el archivo porque cambió el estado de la ventana; no se añadió ninguna pestaña.",
        ),
        RawMessage::plain(
            TexOpenExhausted,
            "La secuencia de apertura en memoria está agotada; no se abrió ninguna pestaña.",
        ),
        RawMessage::plain(HomeOpenDiskFile, "Abrir archivo Markdown…"),
        RawMessage::plain(
            NoteStatusClean,
            "Sin cambios sin guardar (solo en memoria; no guardado)",
        ),
        RawMessage::plain(
            NoteStatusDirty,
            "Cambios sin guardar — solo en memoria, no guardados",
        ),
        RawMessage::plain(
            NoteStatusCleanSaved,
            "Sin cambios sin guardar (guardado en archivo).",
        ),
        RawMessage::plain(
            NoteStatusDirtySaved,
            "Cambios sin guardar — no guardados en el archivo.",
        ),
        RawMessage::plain(
            NoteStatusComposing,
            "Composición pendiente (la preedición no es texto del documento)",
        ),
        RawMessage::plain(
            NoteStatusReconciling,
            "Resultado de guardado sin confirmar: guardar y cerrar están bloqueados.",
        ),
        RawMessage::plain(NoteTabCloseLabel, "Cerrar #{display} {title}"),
        RawMessage::plain(
            NoteCloseTabTitle,
            "¿Cerrar #{display} {title}? Los cambios sin guardar se perderán al cerrar esta pestaña.",
        ),
        RawMessage::plain(
            NoteCloseWindowTitle,
            "¿Cerrar la ventana con cambios sin guardar en #{display} {title}?",
        ),
        RawMessage::plain(NoteCloseSaveDisabled, "Guardar (desactivado)"),
        RawMessage::plain(NoteCloseSaveCopy, "Guardar una copia…"),
        RawMessage::plain(NoteCloseDiscard, "Descartar"),
        RawMessage::plain(NoteCloseCancel, "Cancelar"),
        RawMessage::plain(HomeCheckDataLocations, "Comprobar ubicaciones de datos"),
        RawMessage::plain(
            DataLocationCheckNote,
            "Comprobación de solo lectura de las dos ubicaciones de datos propuestas y del marcador de intención de migración pendiente. No se selecciona, verifica, crea ni migra nada.",
        ),
        RawMessage::plain(DataLocationStatusChecking, "comprobando"),
        RawMessage::plain(DataLocationStatusAbsent, "ausente"),
        RawMessage::plain(
            DataLocationStatusPresentUnverified,
            "presente sin verificar",
        ),
        RawMessage::plain(DataLocationStatusFailed, "fallido"),
        RawMessage::plain(
            DataLocationPreviewLegacy,
            "Vista previa de datos heredados (solo lectura)",
        ),
        RawMessage::plain(
            DataLocationReviewIntent,
            "Revisar intención de migración pendiente (solo lectura)",
        ),
        RawMessage::plain(DataLocationRetry, "Reintentar"),
        RawMessage::plain(DataLocationCancel, "Cancelar"),
        RawMessage::plain(StartupCreateEmptyEntry, "Crear carpeta de datos vacía…"),
        RawMessage::plain(
            StartupObserveExistingEntry,
            "Observar la carpeta de datos existente…",
        ),
        RawMessage::plain(StartupConfirm, "Confirmar"),
        RawMessage::plain(StartupRetryCheck, "Reintentar comprobación"),
        RawMessage::plain(StartupCancelCheck, "Cancelar comprobación"),
        RawMessage::plain(StartupCreateTitle, "Crear carpeta de datos vacía"),
        RawMessage::plain(
            StartupCreateNote,
            "Solo se muestran las ubicaciones comprobadas y un único destino acotado. No se abre ni se conecta nada.",
        ),
        RawMessage::plain(StartupCreateSingleTarget, "Destino único"),
        RawMessage::plain(
            StartupCreateImpact,
            "Esto solo crea la carpeta vacía y su registro raíz. No se abre ningún archivo, no se ejecuta ninguna migración y no se conectan configuración, documentos ni servicios.",
        ),
        RawMessage::plain(
            StartupCreateBoundary,
            "No se crean las carpetas principales que faltan y no se abre ni conecta ninguna configuración, base de datos, índice, archivo, migración o servicio.",
        ),
        RawMessage::plain(StartupCreateRunningTitle, "Creando carpeta de datos vacía"),
        RawMessage::plain(
            StartupCreateRunningMessage,
            "Creando la única carpeta vacía y su registro raíz…",
        ),
        RawMessage::plain(
            StartupCreateCancelRequested,
            "Se solicitó la cancelación; esperando a que se detenga la operación de creación…",
        ),
        RawMessage::plain(
            StartupCreateResultBoundary,
            "Este resultado es solo un informe estructural limitado; no conecta configuración, documentos ni servicios.",
        ),
        RawMessage::plain(
            StartupObserveTitle,
            "Observar la carpeta de datos existente (solo lectura)",
        ),
        RawMessage::plain(
            StartupObserveRunningMessage,
            "Leyendo la estructura de registro de la carpeta existente sin crear ni cambiar nada…",
        ),
        RawMessage::plain(
            StartupObserveBoundary,
            "La observación es solo un informe estructural de solo lectura; no otorga permiso de servicio y no es un recibo de creación.",
        ),
        RawMessage::plain(StartupKindSuccess, "éxito"),
        RawMessage::plain(StartupKindNoChange, "sin cambios"),
        RawMessage::plain(StartupKindAlreadyPresent, "ya existe"),
        RawMessage::plain(StartupKindMayHaveChanged, "puede haber cambiado"),
        RawMessage::plain(StartupKindUncertain, "incierto"),
        RawMessage::plain(StartupKindFailed, "fallido"),
        RawMessage::plain(StartupKindStale, "obsoleto"),
        RawMessage::plain(StartupKindBusy, "ocupado"),
        RawMessage::plain(StartupKindRejected, "rechazado"),
        RawMessage::plain(StartupKindObserved, "observado"),
        RawMessage::plain(VerifiedCreateEntry, "Crear y usar carpeta de datos…"),
        RawMessage::plain(VerifiedVerifyEntry, "Verificar y usar carpeta de datos…"),
        RawMessage::plain(VerifiedConfirmCreateTitle, "Crear y usar carpeta de datos"),
        RawMessage::plain(
            VerifiedConfirmVerifyTitle,
            "Verificar y usar carpeta de datos",
        ),
        RawMessage::plain(
            VerifiedConfirmCreateImpact,
            "Esto solo crea la carpeta de datos vacía y su registro raíz, y luego autoriza la carpeta para esta sesión. No se migran ni abren archivos, y no se conectan configuración, documentos ni servicios.",
        ),
        RawMessage::plain(
            VerifiedConfirmVerifyImpact,
            "Esto verifica el registro de la carpeta de datos existente y autoriza la carpeta para esta sesión. No se crea, sobrescribe ni elimina nada, y no se conectan configuración, documentos ni servicios.",
        ),
        RawMessage::plain(VerifiedActionCreateAndUse, "Crear y usar"),
        RawMessage::plain(VerifiedActionVerifyAndUse, "Verificar y usar"),
        RawMessage::plain(VerifiedRunningTitle, "Autorizando carpeta de datos"),
        RawMessage::plain(
            VerifiedRunningMessage,
            "Autorizando la carpeta de datos comprobada para esta sesión…",
        ),
        RawMessage::plain(
            VerifiedRunningCancelRequested,
            "Se solicitó la cancelación; esperando a que se detenga la operación de autorización…",
        ),
        RawMessage::plain(
            VerifiedReadyStatus,
            "Carpeta de datos autorizada para esta sesión. No se han conectado configuración, documentos ni servicios.",
        ),
        RawMessage::plain(
            VerifiedInvalidStatus,
            "La autorización de la carpeta de datos ya no está vigente; no se han conectado configuración, documentos ni servicios.",
        ),
        RawMessage::plain(VerifiedRecheck, "Comprobar carpeta de datos de nuevo"),
        RawMessage::plain(StartupKindAuthorized, "autorizado"),
        RawMessage::plain(StartupKindRefused, "rechazado"),
        RawMessage::plain(StartupKindIndeterminate, "indeterminado"),
        RawMessage::plain(StartupKindCancelled, "cancelado"),
        RawMessage::plain(StartupPendingCount, "Aperturas pendientes: {count}"),
        RawMessage::plain(
            StartupPendingRejectedCount,
            "Se rechazaron {count} argumento(s) de la línea de comandos; no se puso nada en cola.",
        ),
        RawMessage::plain(StartupPendingFirstId, "ID de la primera solicitud: {id}"),
        RawMessage::plain(
            StartupPendingNotOpened,
            "Aún no se ha abierto: las aperturas pendientes esperan una raíz de datos verificada.",
        ),
        RawMessage::plain(
            StartupPendingRootUnverified,
            "La raíz de datos aún no está verificada; no se ha leído ningún archivo.",
        ),
        RawMessage::plain(
            StartupPendingNotKept,
            "Las aperturas pendientes no se conservan después de salir.",
        ),
        RawMessage::plain(
            StartupPendingCancelFirst,
            "Cancelar la primera apertura pendiente",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
        RawMessage::plain(TexOutlineToggle, "Esquema"),
        RawMessage::plain(
            TexOutlineEmpty,
            "No se encontraron comandos de sección o inclusión.",
        ),
        RawMessage::plain(
            TexOutlineTruncated,
            "Se omitieron más entradas de estructura.",
        ),
    ];
    entries.extend(super::startup_surfaces::es::entries());
    entries.extend(super::data_location_check::es::entries());
    entries.extend(super::tex_save::es::entries());
    entries.extend(super::tex_copy::es::entries());
    entries.extend(super::tex_project::es::entries());
    entries.extend(super::note_overlays::es::entries());
    entries.extend(super::note_home::es::entries());
    entries.extend(super::note_actions::es::entries());
    entries.extend(super::note_save::es::entries());
    entries.extend(super::note_save_history::es::entries());
    entries.extend(super::engine_startup::es::entries());
    entries.extend(super::writer::es::entries());
    entries
}
