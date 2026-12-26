use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};

const LOCALES: [&str; 6] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es"];
const TABLE: &[(&str, [&str; 6])] = &[
    (
        "home.open_latex_folder",
        [
            "Open LaTeX folder…",
            "打开 LaTeX 文件夹…",
            "開啟 LaTeX 資料夾…",
            "LaTeX フォルダーを開く…",
            "LaTeX 폴더 열기…",
            "Abrir carpeta de LaTeX…",
        ],
    ),
    (
        "tex.project.pending",
        [
            "Waiting for a project folder selection…",
            "等待选择项目文件夹…",
            "等待選擇專案資料夾…",
            "プロジェクトフォルダーの選択を待っています…",
            "프로젝트 폴더 선택을 기다리는 중…",
            "Esperando la selección de una carpeta de proyecto…",
        ],
    ),
    (
        "tex.project.reading",
        [
            "Reading the project folder…",
            "正在读取项目文件夹…",
            "正在讀取專案資料夾…",
            "プロジェクトフォルダーを読み込んでいます…",
            "프로젝트 폴더를 읽는 중…",
            "Leyendo la carpeta del proyecto…",
        ],
    ),
    (
        "tex.project.confirm_title",
        [
            "Open LaTeX project",
            "打开 LaTeX 项目",
            "開啟 LaTeX 專案",
            "LaTeX プロジェクトを開く",
            "LaTeX 프로젝트 열기",
            "Abrir proyecto de LaTeX",
        ],
    ),
    (
        "tex.project.main_label",
        [
            "Main file",
            "主文件",
            "主檔案",
            "メインファイル",
            "기본 파일",
            "Archivo principal",
        ],
    ),
    (
        "tex.project.tree_label",
        [
            "Project files",
            "项目文件",
            "專案檔案",
            "プロジェクトファイル",
            "프로젝트 파일",
            "Archivos del proyecto",
        ],
    ),
    (
        "tex.project.tree_truncated",
        [
            "The file tree was truncated; only a bounded portion is shown.",
            "文件树已截断；仅显示有界部分。",
            "檔案樹已截斷；僅顯示有界部分。",
            "ファイルツリーは切り詰められました。一部のみ表示しています。",
            "파일 트리가 잘렸습니다. 제한된 부분만 표시됩니다.",
            "El árbol de archivos se truncó; solo se muestra una parte acotada.",
        ],
    ),
    (
        "tex.project.confirm",
        [
            "Open main file",
            "打开主文件",
            "開啟主檔案",
            "メインファイルを開く",
            "기본 파일 열기",
            "Abrir archivo principal",
        ],
    ),
    (
        "tex.project.cancelled",
        [
            "Project open cancelled; no project tab was added.",
            "已取消打开项目；未添加项目标签页。",
            "已取消開啟專案；未新增專案分頁。",
            "プロジェクトを開く操作をキャンセルしました。プロジェクトタブは追加されていません。",
            "프로젝트 열기가 취소되었습니다. 프로젝트 탭이 추가되지 않았습니다.",
            "Se canceló la apertura del proyecto; no se añadió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.path_invalid",
        [
            "The selected folder path is not valid; no project tab was opened.",
            "所选文件夹路径无效；未打开项目标签页。",
            "所選資料夾路徑無效；未開啟專案分頁。",
            "選択したフォルダーパスは無効です。プロジェクトタブは開かれていません。",
            "선택한 폴더 경로가 유효하지 않습니다. 프로젝트 탭이 열리지 않았습니다.",
            "La ruta de la carpeta seleccionada no es válida; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.state_changed",
        [
            "The project was not opened because the window state changed; no project tab was added.",
            "窗口状态已改变，项目未打开；未添加项目标签页。",
            "視窗狀態已改變，專案未開啟；未新增專案分頁。",
            "ウィンドウの状態が変わったため、プロジェクトは開かれませんでした。プロジェクトタブは追加されていません。",
            "창 상태가 변경되어 프로젝트가 열리지 않았습니다. 프로젝트 탭이 추가되지 않았습니다.",
            "El proyecto no se abrió porque cambió el estado de la ventana; no se añadió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.root_missing",
        [
            "The selected folder no longer exists; no project tab was opened.",
            "所选文件夹已不存在；未打开项目标签页。",
            "所選資料夾已不存在；未開啟專案分頁。",
            "選択したフォルダーはもう存在しません。プロジェクトタブは開かれていません。",
            "선택한 폴더가 더 이상 존재하지 않습니다. 프로젝트 탭이 열리지 않았습니다.",
            "La carpeta seleccionada ya no existe; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.root_not_directory",
        [
            "The selected path is not a folder; no project tab was opened.",
            "所选路径不是文件夹；未打开项目标签页。",
            "所選路徑不是資料夾；未開啟專案分頁。",
            "選択したパスはフォルダーではありません。プロジェクトタブは開かれていません。",
            "선택한 경로가 폴더가 아닙니다. 프로젝트 탭이 열리지 않았습니다.",
            "La ruta seleccionada no es una carpeta; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.unsafe",
        [
            "The project contains an unsafe path; it was not followed and no project tab was opened.",
            "项目包含不安全路径；未跟随该路径，未打开项目标签页。",
            "專案包含不安全路徑；未跟隨該路徑，未開啟專案分頁。",
            "プロジェクトに安全でないパスが含まれています。追従せず、プロジェクトタブは開かれていません。",
            "프로젝트에 안전하지 않은 경로가 있습니다. 따르지 않았고 프로젝트 탭이 열리지 않았습니다.",
            "El proyecto contiene una ruta no segura; no se siguió y no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.permission",
        [
            "The project folder could not be read: permission denied; no project tab was opened.",
            "无法读取项目文件夹：权限被拒绝；未打开项目标签页。",
            "無法讀取專案資料夾：權限被拒絕；未開啟專案分頁。",
            "プロジェクトフォルダーを読み込めませんでした：アクセスが拒否されました。プロジェクトタブは開かれていません。",
            "프로젝트 폴더를 읽을 수 없습니다: 권한이 거부되었습니다. 프로젝트 탭이 열리지 않았습니다.",
            "No se pudo leer la carpeta del proyecto: permiso denegado; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.unsupported",
        [
            "This system cannot safely read the project folder; no fallback was attempted and no project tab was opened.",
            "此系统无法安全读取项目文件夹；未尝试回退，未打开项目标签页。",
            "此系統無法安全讀取專案資料夾；未嘗試回退，未開啟專案分頁。",
            "このシステムではプロジェクトフォルダーを安全に読み込めません。代替手段は試されず、プロジェクトタブは開かれていません。",
            "이 시스템은 프로젝트 폴더를 안전하게 읽을 수 없습니다. 대체 경로는 시도되지 않았고 프로젝트 탭이 열리지 않았습니다.",
            "Este sistema no puede leer la carpeta del proyecto de forma segura; no se intentó ninguna alternativa y no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.changed",
        [
            "The project changed while it was being read; no project tab was opened. Try again.",
            "读取期间项目发生变化；未打开项目标签页，请重试。",
            "讀取期間專案發生變化；未開啟專案分頁，請重試。",
            "読み込み中にプロジェクトが変更されました。プロジェクトタブは開かれていません。もう一度試してください。",
            "읽는 동안 프로젝트가 변경되었습니다. 프로젝트 탭이 열리지 않았습니다. 다시 시도하세요.",
            "El proyecto cambió mientras se leía; no se abrió ninguna pestaña de proyecto. Inténtalo de nuevo.",
        ],
    ),
    (
        "tex.project.failed",
        [
            "The project folder could not be read; no project tab was opened.",
            "无法读取项目文件夹；未打开项目标签页。",
            "無法讀取專案資料夾；未開啟專案分頁。",
            "プロジェクトフォルダーを読み込めませんでした。プロジェクトタブは開かれていません。",
            "프로젝트 폴더를 읽을 수 없습니다. 프로젝트 탭이 열리지 않았습니다.",
            "No se pudo leer la carpeta del proyecto; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.config_missing",
        [
            "This folder has no nekooffice.toml project file; no project tab was opened.",
            "此文件夹没有 nekooffice.toml 项目文件；未打开项目标签页。",
            "此資料夾沒有 nekooffice.toml 專案檔案；未開啟專案分頁。",
            "このフォルダーには nekooffice.toml プロジェクトファイルがありません。プロジェクトタブは開かれていません。",
            "이 폴더에는 nekooffice.toml 프로젝트 파일이 없습니다. 프로젝트 탭이 열리지 않았습니다.",
            "Esta carpeta no tiene un archivo de proyecto nekooffice.toml; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.config_invalid",
        [
            "nekooffice.toml is invalid; no project tab was opened.",
            "nekooffice.toml 无效；未打开项目标签页。",
            "nekooffice.toml 無效；未開啟專案分頁。",
            "nekooffice.toml は無効です。プロジェクトタブは開かれていません。",
            "nekooffice.toml이 유효하지 않습니다. 프로젝트 탭이 열리지 않았습니다.",
            "nekooffice.toml no es válido; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.config_unsupported",
        [
            "nekooffice.toml uses an unsupported schema; no project tab was opened.",
            "nekooffice.toml 使用了不支持的架构；未打开项目标签页。",
            "nekooffice.toml 使用了不支援的架構；未開啟專案分頁。",
            "nekooffice.toml はサポートされていないスキーマを使用しています。プロジェクトタブは開かれていません。",
            "nekooffice.toml이 지원되지 않는 스키마를 사용합니다. 프로젝트 탭이 열리지 않았습니다.",
            "nekooffice.toml usa un esquema no compatible; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.config_too_large",
        [
            "nekooffice.toml is too large; no project tab was opened.",
            "nekooffice.toml 过大；未打开项目标签页。",
            "nekooffice.toml 過大；未開啟專案分頁。",
            "nekooffice.toml は大きすぎます。プロジェクトタブは開かれていません。",
            "nekooffice.toml이 너무 큽니다. 프로젝트 탭이 열리지 않았습니다.",
            "nekooffice.toml es demasiado grande; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.main_missing",
        [
            "The configured main file is not present in the project file tree; no project tab was opened.",
            "配置的主文件不在项目文件树中；未打开项目标签页。",
            "設定的主檔案不在專案檔案樹中；未開啟專案分頁。",
            "設定されたメインファイルがプロジェクトファイルツリーにありません。プロジェクトタブは開かれていません。",
            "설정된 기본 파일이 프로젝트 파일 트리에 없습니다. 프로젝트 탭이 열리지 않았습니다.",
            "El archivo principal configurado no está en el árbol de archivos del proyecto; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.main_unsafe",
        [
            "The configured main file is not a safe regular file inside the project; no project tab was opened.",
            "配置的主文件不是项目内的安全普通文件；未打开项目标签页。",
            "設定的主檔案不是專案內的安全一般檔案；未開啟專案分頁。",
            "設定されたメインファイルはプロジェクト内の安全な通常ファイルではありません。プロジェクトタブは開かれていません。",
            "설정된 기본 파일이 프로젝트 내의 안전한 일반 파일이 아닙니다. 프로젝트 탭이 열리지 않았습니다.",
            "El archivo principal configurado no es un archivo regular seguro dentro del proyecto; no se abrió ninguna pestaña de proyecto.",
        ],
    ),
    (
        "tex.project.member_reading",
        [
            "Opening the project file…",
            "正在打开项目文件…",
            "正在開啟專案檔案…",
            "プロジェクトファイルを開いています…",
            "프로젝트 파일을 여는 중…",
            "Abriendo el archivo del proyecto…",
        ],
    ),
    (
        "tex.project.member_state_changed",
        [
            "The file was not opened because the window state changed; no tab was added.",
            "窗口状态已改变，文件未打开；未添加标签页。",
            "視窗狀態已改變，檔案未開啟；未新增分頁。",
            "ウィンドウの状態が変わったため、ファイルは開かれませんでした。タブは追加されていません。",
            "창 상태가 변경되어 파일이 열리지 않았습니다. 탭이 추가되지 않았습니다.",
            "El archivo no se abrió porque cambió el estado de la ventana; no se añadió ninguna pestaña.",
        ],
    ),
    (
        "tex.project.member_missing",
        [
            "The project folder or file is no longer present; no tab was added.",
            "项目文件夹或文件已不存在；未添加标签页。",
            "專案資料夾或檔案已不存在；未新增分頁。",
            "プロジェクトフォルダーまたはファイルが見つかりません。タブは追加されていません。",
            "프로젝트 폴더 또는 파일이 더 이상 존재하지 않습니다. 탭이 추가되지 않았습니다.",
            "La carpeta del proyecto o el archivo ya no existe; no se añadió ninguna pestaña.",
        ],
    ),
    (
        "tex.project.member_unsafe",
        [
            "The file is not a safe regular file inside the project; no tab was added.",
            "该文件不是项目内的安全普通文件；未添加标签页。",
            "該檔案不是專案內的安全一般檔案；未新增分頁。",
            "このファイルはプロジェクト内の安全な通常ファイルではありません。タブは追加されていません。",
            "이 파일은 프로젝트 내의 안전한 일반 파일이 아닙니다. 탭이 추가되지 않았습니다.",
            "El archivo no es un archivo regular seguro dentro del proyecto; no se añadió ninguna pestaña.",
        ],
    ),
    (
        "tex.project.member_permission",
        [
            "The file could not be read: permission denied; no tab was added.",
            "无法读取该文件：权限被拒绝；未添加标签页。",
            "無法讀取該檔案：權限被拒絕；未新增分頁。",
            "ファイルを読み込めませんでした（権限が拒否されました）。タブは追加されていません。",
            "파일을 읽을 수 없습니다. 권한이 거부되었습니다. 탭이 추가되지 않았습니다.",
            "No se pudo leer el archivo: permiso denegado; no se añadió ninguna pestaña.",
        ],
    ),
    (
        "tex.project.member_unsupported",
        [
            "This system cannot safely read the project file; no tab was added.",
            "此系统无法安全读取项目文件；未添加标签页。",
            "此系統無法安全讀取專案檔案；未新增分頁。",
            "このシステムではプロジェクトファイルを安全に読み込めません。タブは追加されていません。",
            "이 시스템에서는 프로젝트 파일을 안전하게 읽을 수 없습니다. 탭이 추가되지 않았습니다.",
            "Este sistema no puede leer el archivo del proyecto de forma segura; no se añadió ninguna pestaña.",
        ],
    ),
    (
        "tex.project.member_changed",
        [
            "The project or file changed while it was being opened; no tab was added. Try again.",
            "打开期间项目或文件发生变化；未添加标签页，请重试。",
            "開啟期間專案或檔案發生變化；未新增分頁，請重試。",
            "開いている間にプロジェクトまたはファイルが変更されました。タブは追加されていません。再試行してください。",
            "여는 동안 프로젝트 또는 파일이 변경되었습니다. 탭이 추가되지 않았습니다. 다시 시도하세요.",
            "El proyecto o el archivo cambió mientras se abría; no se añadió ninguna pestaña. Inténtalo de nuevo.",
        ],
    ),
    (
        "tex.project.member_failed",
        [
            "The project file could not be opened; no tab was added.",
            "无法打开项目文件；未添加标签页。",
            "無法開啟專案檔案；未新增分頁。",
            "プロジェクトファイルを開けませんでした。タブは追加されていません。",
            "프로젝트 파일을 열 수 없습니다. 탭이 추가되지 않았습니다.",
            "No se pudo abrir el archivo del proyecto; no se añadió ninguna pestaña.",
        ],
    ),
];

#[test]
fn project_ids_are_complete_unique_noncritical_and_argument_free() {
    let set = builtin_catalogs().expect("builtins validate");
    assert_eq!(TABLE.len(), 32);
    for (key, copies) in TABLE {
        let id = MessageId::ALL
            .iter()
            .copied()
            .find(|id| id.key() == *key)
            .unwrap_or_else(|| panic!("missing key {key}"));
        assert!(!id.critical(), "{key}");
        assert!(id.argument_names().is_empty(), "{key}");
        assert_eq!(
            MessageId::ALL
                .iter()
                .filter(|candidate| **candidate == id)
                .count(),
            1,
            "{key} unique"
        );
        for (locale, copy) in LOCALES.iter().zip(copies.iter()) {
            let resolved = set.resolve(&LanguageTag::parse(locale).unwrap()).unwrap();
            assert_eq!(
                resolved.render(&Message::new(id)).unwrap(),
                *copy,
                "{key} in {locale}"
            );
        }
    }
    let mut all = MessageId::ALL.to_vec();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), MessageId::ALL.len(), "ALL unique");
}

#[test]
fn missing_catalog_project_ids_show_unavailable_placeholders() {
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical())
        .map(|id| {
            let text = if id.argument_names().is_empty() {
                "x".to_owned()
            } else {
                id.argument_names()
                    .iter()
                    .map(|name| format!("{{{name}}}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            RawMessage::plain(id, Box::leak(text.into_boxed_str()))
        })
        .collect();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).unwrap()]).unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    for (key, _) in TABLE {
        let id = MessageId::ALL
            .iter()
            .copied()
            .find(|id| id.key() == *key)
            .unwrap();
        assert_eq!(
            resolved.render(&Message::new(id)),
            Ok("[unavailable]".to_owned()),
            "{key}"
        );
    }
}
