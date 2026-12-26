use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(EngineStatusTitle, "Engine status"),
        RawMessage::plain(EngineStatusOffice, "Office engine"),
        RawMessage::plain(EngineStatusTex, "TeX engine"),
        RawMessage::plain(
            EngineStatusWaitingRoot,
            "Engine check starts after the data folder is ready. Engine features stay disabled for now.",
        ),
        RawMessage::plain(EngineStatusChecking, "Checking bundled engine files…"),
        RawMessage::plain(
            EngineStatusPackMatched,
            "Engine files match the bundled manifest. Worker startup is not available in this build, so engine features stay disabled.",
        ),
        RawMessage::plain(
            EngineStatusMissing,
            "Bundled engine files are missing. Reinstall NekoOffice from a complete package; source editing remains available.",
        ),
        RawMessage::plain(
            EngineStatusRootUnavailable,
            "The bundled engine folder could not be opened. Reinstall NekoOffice from a complete package, then retry.",
        ),
        RawMessage::plain(
            EngineStatusRootUnsafe,
            "The bundled engine folder could not be opened safely because of an unsafe path. Reinstall NekoOffice from a complete package, then retry.",
        ),
        RawMessage::plain(
            EngineStatusRootPermission,
            "The bundled engine folder could not be read because permission was denied. Check the installation permissions, then retry.",
        ),
        RawMessage::plain(
            EngineStatusRootUnsupported,
            "This system cannot safely open the bundled engine folder. Check system and filesystem support; no fallback was attempted.",
        ),
        RawMessage::plain(
            EngineStatusUnreadable,
            "Bundled engine files could not be read. Reinstall NekoOffice from a complete package, then retry.",
        ),
        RawMessage::plain(
            EngineStatusTooLarge,
            "The bundled engine manifest is larger than the supported limit. Reinstall NekoOffice from a complete package.",
        ),
        RawMessage::plain(
            EngineStatusCorrupt,
            "The bundled engine manifest is damaged. Reinstall NekoOffice from a complete package.",
        ),
        RawMessage::plain(
            EngineStatusIncompatible,
            "The bundled engine does not match this app build. Reinstall a complete NekoOffice package; engine features stay disabled.",
        ),
        RawMessage::plain(
            EngineStatusResourceInvalid,
            "Bundled engine files failed the integrity check. Reinstall NekoOffice from a complete package; engine features stay disabled.",
        ),
        RawMessage::plain(
            EngineStatusCancelled,
            "Engine check was cancelled. Engine features stay disabled; retry the check when ready.",
        ),
        RawMessage::plain(
            EngineStatusStopped,
            "The engine check stopped before it could finish. Engine features stay disabled; retry the check.",
        ),
    ]
}
