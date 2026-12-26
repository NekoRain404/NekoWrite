use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];

const TABLE: [(&str, MessageId, [&str; 6]); 18] = [
    (
        "engine.status.title",
        MessageId::EngineStatusTitle,
        [
            "Engine status",
            "引擎状态",
            "引擎狀態",
            "エンジンの状態",
            "엔진 상태",
            "Estado del motor",
        ],
    ),
    (
        "engine.status.office",
        MessageId::EngineStatusOffice,
        [
            "Office engine",
            "Office 引擎",
            "Office 引擎",
            "Office エンジン",
            "Office 엔진",
            "Motor de Office",
        ],
    ),
    (
        "engine.status.tex",
        MessageId::EngineStatusTex,
        [
            "TeX engine",
            "TeX 引擎",
            "TeX 引擎",
            "TeX エンジン",
            "TeX 엔진",
            "Motor de TeX",
        ],
    ),
    (
        "engine.status.waiting_root",
        MessageId::EngineStatusWaitingRoot,
        [
            "Engine check starts after the data folder is ready. Engine features stay disabled for now.",
            "数据文件夹就绪后才开始检查引擎。在此之前，引擎功能保持禁用。",
            "資料資料夾就緒後才會開始檢查引擎。在此之前，引擎功能保持停用。",
            "データフォルダーの準備ができてからエンジンの確認を開始します。それまでエンジン機能は無効のままです。",
            "데이터 폴더가 준비된 후에 엔진 확인을 시작합니다. 그때까지 엔진 기능은 비활성화된 상태로 유지됩니다.",
            "La comprobación del motor comienza cuando la carpeta de datos está lista. Mientras tanto, las funciones del motor siguen desactivadas.",
        ],
    ),
    (
        "engine.status.checking",
        MessageId::EngineStatusChecking,
        [
            "Checking bundled engine files…",
            "正在检查随包引擎文件…",
            "正在檢查隨包引擎檔案…",
            "同梱エンジンファイルを確認しています…",
            "번들 엔진 파일을 확인하는 중…",
            "Comprobando los archivos del motor incluidos…",
        ],
    ),
    (
        "engine.status.pack_matched",
        MessageId::EngineStatusPackMatched,
        [
            "Engine files match the bundled manifest. Worker startup is not available in this build, so engine features stay disabled.",
            "引擎文件与随包清单匹配。此版本不提供 worker 启动握手，因此引擎功能保持禁用。",
            "引擎檔案與隨包清單相符。此版本不提供 worker 啟動握手，因此引擎功能保持停用。",
            "エンジンファイルは同梱マニフェストと一致します。このビルドでは worker の起動ハンドシェイクを提供していないため、エンジン機能は無効のままです。",
            "엔진 파일이 번들 매니페스트와 일치합니다. 이 빌드에서는 worker 시작 핸드셰이크를 제공하지 않으므로 엔진 기능은 비활성화된 상태로 유지됩니다.",
            "Los archivos del motor coinciden con el manifiesto incluido. Esta compilación no ofrece el protocolo de inicio del worker, por lo que las funciones del motor siguen desactivadas.",
        ],
    ),
    (
        "engine.status.missing",
        MessageId::EngineStatusMissing,
        [
            "Bundled engine files are missing. Reinstall NekoOffice from a complete package; source editing remains available.",
            "随包引擎文件缺失。请重新安装完整的 NekoOffice 包；源码编辑仍然可用。",
            "隨包引擎檔案缺失。請重新安裝完整的 NekoOffice 套件；原始碼編輯仍可使用。",
            "同梱エンジンファイルがありません。完全な NekoOffice パッケージを再インストールしてください。ソース編集は引き続き利用できます。",
            "번들 엔진 파일이 없습니다. 전체 NekoOffice 패키지를 다시 설치하세요. 소스 편집은 계속 사용할 수 있습니다.",
            "Faltan los archivos del motor incluidos. Reinstala el paquete completo de NekoOffice; la edición de código fuente sigue disponible.",
        ],
    ),
    (
        "engine.status.root_unavailable",
        MessageId::EngineStatusRootUnavailable,
        [
            "The bundled engine folder could not be opened. Reinstall NekoOffice from a complete package, then retry.",
            "无法打开随包引擎文件夹。请重新安装完整的 NekoOffice 包，然后重试。",
            "無法開啟隨包引擎資料夾。請重新安裝完整的 NekoOffice 套件，然後重試。",
            "同梱エンジンフォルダーを開けませんでした。完全な NekoOffice パッケージを再インストールしてから再試行してください。",
            "번들 엔진 폴더를 열 수 없습니다. 전체 NekoOffice 패키지를 다시 설치한 후 다시 시도하세요.",
            "No se pudo abrir la carpeta del motor incluida. Reinstala el paquete completo de NekoOffice y vuelve a intentarlo.",
        ],
    ),
    (
        "engine.status.root_unsafe",
        MessageId::EngineStatusRootUnsafe,
        [
            "The bundled engine folder could not be opened safely because of an unsafe path. Reinstall NekoOffice from a complete package, then retry.",
            "随包引擎文件夹因路径不安全而无法安全打开。请重新安装完整的 NekoOffice 包，然后重试。",
            "隨包引擎資料夾因路徑不安全而無法安全開啟。請重新安裝完整的 NekoOffice 套件，然後重試。",
            "同梱エンジンフォルダーは安全でないパスのため開けませんでした。完全な NekoOffice パッケージを再インストールしてから再試行してください。",
            "번들 엔진 폴더가 안전하지 않은 경로라서 열 수 없습니다. 전체 NekoOffice 패키지를 다시 설치한 후 다시 시도하세요.",
            "No se pudo abrir la carpeta del motor incluida de forma segura debido a una ruta no segura. Reinstala el paquete completo de NekoOffice y vuelve a intentarlo.",
        ],
    ),
    (
        "engine.status.root_permission",
        MessageId::EngineStatusRootPermission,
        [
            "The bundled engine folder could not be read because permission was denied. Check the installation permissions, then retry.",
            "无法读取随包引擎文件夹：权限被拒绝。请检查安装权限，然后重试。",
            "無法讀取隨包引擎資料夾：權限被拒絕。請檢查安裝權限，然後重試。",
            "同梱エンジンフォルダーを読み取れませんでした。権限が拒否されています。インストールの権限を確認してから再試行してください。",
            "권한이 거부되어 번들 엔진 폴더를 읽을 수 없습니다. 설치 권한을 확인한 후 다시 시도하세요.",
            "No se pudo leer la carpeta del motor incluida: permiso denegado. Comprueba los permisos de la instalación y vuelve a intentarlo.",
        ],
    ),
    (
        "engine.status.root_unsupported",
        MessageId::EngineStatusRootUnsupported,
        [
            "This system cannot safely open the bundled engine folder. Check system and filesystem support; no fallback was attempted.",
            "此系统无法安全打开随包引擎文件夹。请检查系统与文件系统支持；未尝试回退。",
            "此系統無法安全開啟隨包引擎資料夾。請檢查系統與檔案系統支援；未嘗試回退。",
            "このシステムでは同梱エンジンフォルダーを安全に開けません。システムとファイルシステムの対応を確認してください。代替手段は試行されていません。",
            "이 시스템에서는 번들 엔진 폴더를 안전하게 열 수 없습니다. 시스템 및 파일 시스템 지원을 확인하세요. 대체 수단은 시도되지 않았습니다.",
            "Este sistema no puede abrir de forma segura la carpeta del motor incluida. Comprueba la compatibilidad del sistema y del sistema de archivos; no se intentó ninguna alternativa.",
        ],
    ),
    (
        "engine.status.unreadable",
        MessageId::EngineStatusUnreadable,
        [
            "Bundled engine files could not be read. Reinstall NekoOffice from a complete package, then retry.",
            "无法读取随包引擎文件。请重新安装完整的 NekoOffice 包，然后重试。",
            "無法讀取隨包引擎檔案。請重新安裝完整的 NekoOffice 套件，然後重試。",
            "同梱エンジンファイルを読み取れませんでした。完全な NekoOffice パッケージを再インストールしてから再試行してください。",
            "번들 엔진 파일을 읽을 수 없습니다. 전체 NekoOffice 패키지를 다시 설치한 후 다시 시도하세요.",
            "No se pudieron leer los archivos del motor incluidos. Reinstala el paquete completo de NekoOffice y vuelve a intentarlo.",
        ],
    ),
    (
        "engine.status.too_large",
        MessageId::EngineStatusTooLarge,
        [
            "The bundled engine manifest is larger than the supported limit. Reinstall NekoOffice from a complete package.",
            "随包引擎清单超过支持的大小上限。请重新安装完整的 NekoOffice 包。",
            "隨包引擎清單超過支援的大小上限。請重新安裝完整的 NekoOffice 套件。",
            "同梱エンジンマニフェストが対応するサイズ上限を超えています。完全な NekoOffice パッケージを再インストールしてください。",
            "번들 엔진 매니페스트가 지원되는 크기 제한을 초과합니다. 전체 NekoOffice 패키지를 다시 설치하세요.",
            "El manifiesto del motor incluido supera el límite de tamaño admitido. Reinstala el paquete completo de NekoOffice.",
        ],
    ),
    (
        "engine.status.corrupt",
        MessageId::EngineStatusCorrupt,
        [
            "The bundled engine manifest is damaged. Reinstall NekoOffice from a complete package.",
            "随包引擎清单已损坏。请重新安装完整的 NekoOffice 包。",
            "隨包引擎清單已損壞。請重新安裝完整的 NekoOffice 套件。",
            "同梱エンジンマニフェストが破損しています。完全な NekoOffice パッケージを再インストールしてください。",
            "번들 엔진 매니페스트가 손상되었습니다. 전체 NekoOffice 패키지를 다시 설치하세요.",
            "El manifiesto del motor incluido está dañado. Reinstala el paquete completo de NekoOffice.",
        ],
    ),
    (
        "engine.status.incompatible",
        MessageId::EngineStatusIncompatible,
        [
            "The bundled engine does not match this app build. Reinstall a complete NekoOffice package; engine features stay disabled.",
            "随包引擎与此应用版本不匹配。请重新安装完整的 NekoOffice 包；引擎功能保持禁用。",
            "隨包引擎與此應用程式版本不相容。請重新安裝完整的 NekoOffice 套件；引擎功能保持停用。",
            "同梱エンジンはこのアプリのビルドと一致しません。完全な NekoOffice パッケージを再インストールしてください。エンジン機能は無効のままです。",
            "번들 엔진이 이 앱 빌드와 일치하지 않습니다. 전체 NekoOffice 패키지를 다시 설치하세요. 엔진 기능은 비활성화된 상태로 유지됩니다.",
            "El motor incluido no coincide con esta compilación de la aplicación. Reinstala un paquete completo de NekoOffice; las funciones del motor siguen desactivadas.",
        ],
    ),
    (
        "engine.status.resource_invalid",
        MessageId::EngineStatusResourceInvalid,
        [
            "Bundled engine files failed the integrity check. Reinstall NekoOffice from a complete package; engine features stay disabled.",
            "随包引擎文件未通过完整性检查。请重新安装完整的 NekoOffice 包；引擎功能保持禁用。",
            "隨包引擎檔案未通過完整性檢查。請重新安裝完整的 NekoOffice 套件；引擎功能保持停用。",
            "同梱エンジンファイルが整合性チェックに失敗しました。完全な NekoOffice パッケージを再インストールしてください。エンジン機能は無効のままです。",
            "번들 엔진 파일이 무결성 검사를 통과하지 못했습니다. 전체 NekoOffice 패키지를 다시 설치하세요. 엔진 기능은 비활성화된 상태로 유지됩니다.",
            "Los archivos del motor incluidos no superaron la comprobación de integridad. Reinstala el paquete completo de NekoOffice; las funciones del motor siguen desactivadas.",
        ],
    ),
    (
        "engine.status.cancelled",
        MessageId::EngineStatusCancelled,
        [
            "Engine check was cancelled. Engine features stay disabled; retry the check when ready.",
            "引擎检查已取消。引擎功能保持禁用；准备好后请重试检查。",
            "引擎檢查已取消。引擎功能保持停用；準備好後請重試檢查。",
            "エンジンの確認はキャンセルされました。エンジン機能は無効のままです。準備ができたら確認を再試行してください。",
            "엔진 확인이 취소되었습니다. 엔진 기능은 비활성화된 상태로 유지됩니다. 준비되면 확인을 다시 시도하세요.",
            "Se canceló la comprobación del motor. Las funciones del motor siguen desactivadas; vuelve a intentar la comprobación cuando estés listo.",
        ],
    ),
    (
        "engine.status.stopped",
        MessageId::EngineStatusStopped,
        [
            "The engine check stopped before it could finish. Engine features stay disabled; retry the check.",
            "引擎检查未能完成便已停止。引擎功能保持禁用；请重试检查。",
            "引擎檢查未能完成便已停止。引擎功能保持停用；請重試檢查。",
            "エンジンの確認が完了する前に停止しました。エンジン機能は無効のままです。確認を再試行してください。",
            "엔진 확인이 완료되기 전에 중지되었습니다. 엔진 기능은 비활성화된 상태로 유지됩니다. 확인을 다시 시도하세요.",
            "La comprobación del motor se detuvo antes de terminar. Las funciones del motor siguen desactivadas; vuelve a intentar la comprobación.",
        ],
    ),
];

const SLICE: &str = include_str!("../src/message_id_slices/20_engine_startup.ids");
const BASELINE: &str = include_str!("fixtures/slice_baselines/20_engine_startup.ids.txt");

#[test]
fn engine_startup_ids_slice_and_baseline_match_in_order() {
    assert_eq!(SLICE, BASELINE);
    let lines: Vec<&str> = SLICE.lines().collect();
    assert_eq!(lines.len(), TABLE.len());
    const NAMES: [&str; 18] = [
        "EngineStatusTitle",
        "EngineStatusOffice",
        "EngineStatusTex",
        "EngineStatusWaitingRoot",
        "EngineStatusChecking",
        "EngineStatusPackMatched",
        "EngineStatusMissing",
        "EngineStatusRootUnavailable",
        "EngineStatusRootUnsafe",
        "EngineStatusRootPermission",
        "EngineStatusRootUnsupported",
        "EngineStatusUnreadable",
        "EngineStatusTooLarge",
        "EngineStatusCorrupt",
        "EngineStatusIncompatible",
        "EngineStatusResourceInvalid",
        "EngineStatusCancelled",
        "EngineStatusStopped",
    ];
    assert_eq!(lines, NAMES);
    for (line, (_, id, _)) in lines.iter().zip(TABLE.iter()) {
        assert_eq!(*line, format!("{id:?}"));
        assert!(MessageId::ALL.contains(id));
    }
}

#[test]
fn engine_startup_copy_is_exact_in_six_locales_and_noncritical() {
    let catalogs = builtin_catalogs().expect("builtin catalogs validate");
    for (key, id, expected) in TABLE {
        assert_eq!(id.key(), key);
        assert!(id.argument_names().is_empty(), "{id:?}");
        assert!(!id.critical(), "{id:?}");
        assert_eq!(
            MessageId::ALL
                .iter()
                .filter(|candidate| **candidate == id)
                .count(),
            1,
            "{id:?}"
        );
        for (locale, text) in LOCALES.iter().zip(expected) {
            let resolved = catalogs
                .resolve(&LanguageTag::parse(locale).expect("locale tag"))
                .expect("resolve locale");
            assert_eq!(
                resolved.render(&Message::new(id)).expect("render"),
                text,
                "{key} in {locale}"
            );
        }
    }
}

#[test]
fn reused_check_actions_remain_noncritical_and_unchanged() {
    for (id, key) in [
        (MessageId::StartupRetryCheck, "startup.action.retry_check"),
        (MessageId::StartupCancelCheck, "startup.action.cancel_check"),
    ] {
        assert_eq!(id.key(), key);
        assert!(!id.critical());
        assert!(id.argument_names().is_empty());
    }
    assert!(MessageId::Close.critical());
}
