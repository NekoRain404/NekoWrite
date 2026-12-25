//! Six-language localization slice for the Home Check data locations panel.
//! Only the read-only check surface is localized; sub-surfaces remain English.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nekooffice_localization::LanguageTag;
use nekooffice_platform::settings::SettingsCancelFlag;
use nekooffice_platform::system_locale::{
    LocaleRefreshCapability, SystemLocalePort, SystemLocaleRead,
};

#[path = "check_locale/warning.rs"]
mod warning;

const NEW_ID: &str = "nekooffice";
const LEGACY_ID: &str = "dev.nekowite.app";
const MARKER_ID: &str = "nekooffice.migration";
const LEGACY_BASE: &str = "/tmp/nko129-app-xdg";

struct FixedLocale(&'static str);

impl SystemLocalePort for FixedLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![LanguageTag::parse(self.0).expect("locale tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

struct MutableLocale {
    tag: Arc<Mutex<String>>,
    calls: Arc<AtomicUsize>,
}

impl SystemLocalePort for MutableLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let tag = self.tag.lock().expect("locale tag").clone();
        SystemLocaleRead::Candidates(vec![LanguageTag::parse(&tag).expect("locale tag")])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

fn start_locale(
    props: AppProps,
    port: Arc<dyn SystemLocalePort>,
    width: f32,
) -> Result<Headless, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(width), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(app_root(props.with_system_locale_port(port)))
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:bootstrap-root")?;
    Ok(app)
}

fn fixture_script(fixture: Fixture) -> Vec<ScriptedCall> {
    match fixture {
        Fixture::Legacy => vec![
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Present),
            ScriptedCall::Immediate(Outcome::Absent),
        ],
        Fixture::Marker => vec![
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Present),
            ScriptedCall::Immediate(Outcome::Present),
        ],
        Fixture::AllAbsent => vec![
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Absent),
        ],
        Fixture::NewPresent => vec![
            ScriptedCall::Immediate(Outcome::Present),
            ScriptedCall::Immediate(Outcome::Absent),
            ScriptedCall::Immediate(Outcome::Absent),
        ],
    }
}

#[derive(Clone, Copy)]
enum Fixture {
    Legacy,
    Marker,
    AllAbsent,
    NewPresent,
}

fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if view_text(app, selector) == expected {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "timed out waiting for {selector} == {expected:?}; got {:?}",
                view_text(app, selector)
            ));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn wait_present(app: &mut Headless, selector: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if app.screen().matches(selector)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("timed out waiting for {selector}"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

fn status(row: &str) -> String {
    format!("id:data-location-status-{row}")
}

fn acc_name(app: &Headless, selector: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(selector))?
        .ok_or_else(|| format!("missing accessibility node {selector}"))?
        .name)
}

struct Expected {
    title: &'static str,
    note: &'static str,
    checking: &'static str,
    absent: &'static str,
    present: &'static str,
    failed: &'static str,
    preview: &'static str,
    review: &'static str,
    retry: &'static str,
    close: &'static str,
    cancel: &'static str,
}

fn expected(locale: &str) -> Expected {
    match locale {
        "en" => Expected {
            title: "Check data locations",
            note: "Read-only check of the two proposed data locations and the pending migration intent marker. Nothing is selected, verified, created, or migrated.",
            checking: "checking",
            absent: "absent",
            present: "present-unverified",
            failed: "failed",
            preview: "Preview legacy data (read-only)",
            review: "Review pending migration intent (read-only)",
            retry: "Retry",
            close: "Close",
            cancel: "Cancel",
        },
        "zh-CN" => Expected {
            title: "检查数据位置",
            note: "对两个拟议数据位置和待处理迁移意图标记进行只读检查。不会选择、验证、创建或迁移任何内容。",
            checking: "检查中",
            absent: "不存在",
            present: "存在（未验证）",
            failed: "失败",
            preview: "预览旧数据（只读）",
            review: "查看待处理迁移意图（只读）",
            retry: "重试",
            close: "关闭",
            cancel: "取消",
        },
        "zh-TW" => Expected {
            title: "檢查資料位置",
            note: "對兩個擬議資料位置與待處理的遷移意圖標記進行唯讀檢查。不會選取、驗證、建立或遷移任何內容。",
            checking: "檢查中",
            absent: "不存在",
            present: "存在（未驗證）",
            failed: "失敗",
            preview: "預覽舊資料（唯讀）",
            review: "檢視待處理遷移意圖（唯讀）",
            retry: "重試",
            close: "關閉",
            cancel: "取消",
        },
        "ja" => Expected {
            title: "データの保存場所を確認",
            note: "提案された 2 つのデータの保存場所と保留中の移行意図マーカーを読み取り専用で確認します。選択、検証、作成、移行は一切行いません。",
            checking: "確認中",
            absent: "存在しない",
            present: "存在（未検証）",
            failed: "失敗",
            preview: "旧データをプレビュー（読み取り専用）",
            review: "保留中の移行意図を確認（読み取り専用）",
            retry: "再試行",
            close: "閉じる",
            cancel: "キャンセル",
        },
        "ko" => Expected {
            title: "데이터 위치 확인",
            note: "제안된 두 데이터 위치와 대기 중인 마이그레이션 의도 마커를 읽기 전용으로 확인합니다. 아무것도 선택, 검증, 생성 또는 마이그레이션되지 않습니다.",
            checking: "확인 중",
            absent: "없음",
            present: "있음(미검증)",
            failed: "실패",
            preview: "레거시 데이터 미리 보기(읽기 전용)",
            review: "대기 중인 마이그레이션 의도 검토(읽기 전용)",
            retry: "다시 시도",
            close: "닫기",
            cancel: "취소",
        },
        "es" => Expected {
            title: "Comprobar ubicaciones de datos",
            note: "Comprobación de solo lectura de las dos ubicaciones de datos propuestas y del marcador de intención de migración pendiente. No se selecciona, verifica, crea ni migra nada.",
            checking: "comprobando",
            absent: "ausente",
            present: "presente sin verificar",
            failed: "fallido",
            preview: "Vista previa de datos heredados (solo lectura)",
            review: "Revisar intención de migración pendiente (solo lectura)",
            retry: "Reintentar",
            close: "Cerrar",
            cancel: "Cancelar",
        },
        _ => panic!("unexpected locale"),
    }
}

fn assert_footer(app: &Headless, copy: &Expected) -> Result<(), String> {
    for (selector, label) in [
        ("id:data-location-retry", copy.retry),
        ("id:data-location-close", copy.close),
        ("id:data-location-cancel", copy.cancel),
    ] {
        assert_eq!(view_text(app, selector), label, "{selector}");
        assert_eq!(acc_name(app, selector)?, label, "{selector}");
    }
    Ok(())
}

#[test]
fn check_panel_localizes_all_six_locales_and_keeps_raw_fields() -> Result<(), String> {
    for locale in ["en", "zh-CN", "zh-TW", "ja", "ko", "es"] {
        let copy = expected(locale);
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        wait_text(&mut app, "id:check-data-locations", copy.title)?;
        assert_eq!(acc_name(&app, "id:check-data-locations")?, copy.title);
        open_panel(&mut app)?;
        wait_text(&mut app, "id:data-location-panel-title", copy.title)?;
        wait_text(&mut app, "id:data-location-panel-note", copy.note)?;
        wait_text(&mut app, &status(NEW_ID), copy.absent)?;
        wait_text(&mut app, &status(LEGACY_ID), copy.present)?;
        wait_text(&mut app, &status(MARKER_ID), copy.absent)?;
        wait_text(&mut app, "id:legacy-preview-action", copy.preview)?;
        assert_eq!(acc_name(&app, "id:legacy-preview-action")?, copy.preview);
        assert!(!app.screen().matches("id:reconciliation-action")?);
        assert_footer(&app, &copy)?;
        assert_eq!(
            view_text(&app, "id:data-location-summary"),
            LEGACY_MIGRATION_SUMMARY
        );
        assert_eq!(
            view_text(&app, &format!("id:data-location-path-{NEW_ID}")),
            format!("{LEGACY_BASE}/{NEW_ID}")
        );
        let marker_row = view_text(&app, &format!("id:data-location-row-{MARKER_ID}"));
        assert!(
            marker_row.contains("Pending migration intent marker"),
            "{marker_row}"
        );

        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Marker)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(&mut app, &status(MARKER_ID), copy.present)?;
        wait_text(&mut app, "id:reconciliation-action", copy.review)?;
        assert_eq!(acc_name(&app, "id:reconciliation-action")?, copy.review);
        assert!(!app.screen().matches("id:legacy-preview-action")?);
        assert_footer(&app, &copy)?;
        assert_eq!(
            view_text(&app, "id:data-location-summary"),
            RECONCILIATION_SUMMARY
        );
    }
    Ok(())
}

#[test]
fn checking_and_failed_status_words_localize_while_detail_stays_english() -> Result<(), String> {
    let ja = expected("ja");
    let gate = CallGate::new();
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Blocked {
            gate: gate.clone(),
            outcome: Outcome::Present,
        },
        ScriptedCall::Immediate(Outcome::Absent),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale("ja")),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(&mut app, &status(NEW_ID), ja.checking)?;
    assert_eq!(
        view_text(&app, "id:data-location-summary"),
        CHECKING_SUMMARY
    );
    gate.release();
    wait_text(&mut app, &status(NEW_ID), ja.present)?;
    wait_text(&mut app, &status(LEGACY_ID), ja.absent)?;

    let zh = expected("zh-CN");
    let probe = Arc::new(ScriptedProbe::new(vec![
        ScriptedCall::Immediate(Outcome::Error("Permission denied".to_owned())),
        ScriptedCall::Immediate(Outcome::Present),
        ScriptedCall::Immediate(Outcome::Absent),
    ]));
    let mut app = start_locale(
        AppProps::new(valid_plan(), probe_arc(&probe)),
        Arc::new(FixedLocale("zh-CN")),
        960.0,
    )?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(&mut app, &status(NEW_ID), zh.failed)?;
    assert_eq!(
        view_text(&app, &format!("id:data-location-detail-{NEW_ID}")),
        "Permission denied"
    );
    assert_eq!(
        view_text(&app, "id:data-location-summary"),
        INDETERMINATE_SUMMARY
    );
    Ok(())
}

fn switch_to(tag: &Arc<Mutex<String>>, app: &mut Headless, locale: &str) -> Result<(), String> {
    *tag.lock().expect("locale tag") = locale.to_owned();
    app.set_environment("locale.background", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Background;
    })?;
    app.set_environment("locale.active", |environment| {
        environment.lifecycle = nsh_core::platform::Lifecycle::Active;
    })?;
    Ok(())
}

const FOOTER: [&str; 11] = [
    "id:create-verified-root",
    "id:verify-verified-root",
    "id:create-empty-root",
    "id:observe-existing-root",
    "id:legacy-preview-action",
    "id:migration-intent-action",
    "id:reconciliation-action",
    "id:data-location-copy-report",
    "id:data-location-retry",
    "id:data-location-close",
    "id:data-location-cancel",
];

fn visible_footer(app: &Headless) -> Result<Vec<&'static str>, String> {
    let mut visible = Vec::new();
    for selector in FOOTER {
        if let Some(layout) = app.screen().layout(selector)?
            && !layout.hidden
        {
            visible.push(selector);
        }
    }
    Ok(visible)
}

fn assert_visual_order(app: &Headless, order: &[&str]) -> Result<(), String> {
    let mut previous: Option<(f32, f32)> = None;
    for selector in order {
        let origin = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("missing layout {selector}"))?
            .bounds
            .origin;
        let now = (origin.x.0, origin.y.0);
        if let Some(prev) = previous {
            let same_row = (prev.1 - now.1).abs() < 0.5;
            let ok = if same_row {
                now.0 > prev.0
            } else {
                now.1 > prev.1
            };
            assert!(ok, "{selector} out of order: prev={prev:?} now={now:?}");
        }
        previous = Some(now);
    }
    Ok(())
}

#[test]
fn live_switch_while_panel_open_updates_text_without_changing_state_or_callbacks()
-> Result<(), String> {
    let en = expected("en");
    let ja = expected("ja");
    let tag = Arc::new(Mutex::new("en".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let port = Arc::new(MutableLocale {
        tag: Arc::clone(&tag),
        calls: Arc::clone(&calls),
    });
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
    let mut app = start_locale(AppProps::new(valid_plan(), probe_arc(&probe)), port, 960.0)?;
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_text(&mut app, "id:data-location-panel-title", en.title)?;
    wait_text(&mut app, "id:legacy-preview-action", en.preview)?;
    let summary = view_text(&app, "id:data-location-summary");
    let path = view_text(&app, &format!("id:data-location-path-{NEW_ID}"));
    let order_before = visible_footer(&app)?;
    assert_eq!(probe.calls(), 3);
    let calls_before = calls.load(Ordering::SeqCst);

    switch_to(&tag, &mut app, "ja")?;
    wait_text(&mut app, "id:data-location-panel-title", ja.title)?;
    wait_text(&mut app, "id:data-location-panel-note", ja.note)?;
    wait_text(&mut app, "id:legacy-preview-action", ja.preview)?;
    wait_text(&mut app, &status(LEGACY_ID), ja.present)?;
    assert_footer(&app, &ja)?;
    assert!(calls.load(Ordering::SeqCst) > calls_before);
    assert_eq!(probe.calls(), 3);
    assert_eq!(view_text(&app, "id:data-location-summary"), summary);
    assert_eq!(
        view_text(&app, &format!("id:data-location-path-{NEW_ID}")),
        path
    );
    assert_eq!(visible_footer(&app)?, order_before);
    assert_visual_order(
        &app,
        &[
            "id:legacy-preview-action",
            "id:data-location-retry",
            "id:data-location-close",
            "id:data-location-cancel",
        ],
    )?;

    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    wait_text(&mut app, "id:check-data-locations", ja.title)?;
    Ok(())
}

#[test]
fn legacy_and_reconciliation_420px_visible_footer_sets_fit_and_keep_order() -> Result<(), String> {
    for (fixture, visible) in [
        (
            Fixture::Legacy,
            vec![
                "id:legacy-preview-action",
                "id:migration-intent-action",
                "id:data-location-copy-report",
                "id:data-location-retry",
                "id:data-location-close",
                "id:data-location-cancel",
            ],
        ),
        (
            Fixture::Marker,
            vec![
                "id:reconciliation-action",
                "id:data-location-copy-report",
                "id:data-location-retry",
                "id:data-location-close",
                "id:data-location-cancel",
            ],
        ),
    ] {
        for locale in ["ja", "es"] {
            let probe = Arc::new(ScriptedProbe::new(fixture_script(fixture)));
            let mut app = start_locale(
                AppProps::new(valid_plan(), probe_arc(&probe)),
                Arc::new(FixedLocale(locale)),
                420.0,
            )?;
            app.wait_for("id:check-data-locations")?;
            open_panel(&mut app)?;
            wait_present(&mut app, "id:data-location-copy-report")?;
            assert_eq!(visible_footer(&app)?, visible, "{locale}");
            let panel = app
                .screen()
                .layout("id:data-location-panel")?
                .ok_or("missing panel layout")?;
            assert!(
                !panel.hidden && !panel.clipped,
                "{locale} panel hidden/clipped"
            );
            let bounds = panel.bounds;
            assert!(bounds.origin.x.0 >= 0.0 && bounds.origin.y.0 >= 0.0);
            assert!(bounds.origin.x.0 + bounds.size.width.0 <= 420.0);
            assert!(bounds.origin.y.0 + bounds.size.height.0 <= 640.0);
            for selector in &visible {
                let layout = app
                    .screen()
                    .layout(selector)?
                    .ok_or_else(|| format!("missing {selector}"))?;
                assert!(!layout.hidden && !layout.clipped, "{locale} {selector}");
                let b = layout.bounds;
                assert!(
                    b.origin.x.0 >= 0.0 && b.origin.y.0 >= 0.0,
                    "{locale} {selector}: {b:?}"
                );
                assert!(
                    b.origin.x.0 + b.size.width.0 <= 420.0,
                    "{locale} {selector}: {b:?}"
                );
                assert!(
                    b.origin.y.0 + b.size.height.0 <= 640.0,
                    "{locale} {selector}: {b:?}"
                );
            }
            assert_visual_order(&app, &visible)?;
        }
    }
    Ok(())
}

#[test]
fn negative_ja_and_zh_subpanels_remain_english_except_readonly_entry_labels() -> Result<(), String>
{
    for locale in ["ja", "zh-CN"] {
        let copy = expected(locale);
        let (
            create_entry,
            create_title,
            create_note,
            create_impact,
            confirm,
            retry_check,
            cancel_check,
            observe_entry,
            observe_title,
        ) = if locale == "ja" {
            (
                "空のデータフォルダーを作成…",
                "空のデータフォルダーを作成",
                "確認済みの保存場所と 1 つの限られたターゲットのみを表示します。何も開かず、接続しません。",
                "空のフォルダーとそのルート記録のみを作成します。ファイルは開かず、移行も実行せず、設定、文書、サービスも接続しません。",
                "確認",
                "確認を再試行",
                "確認をキャンセル",
                "既存のデータフォルダーを観察…",
                "既存のデータフォルダーを観察（読み取り専用）",
            )
        } else {
            (
                "创建空数据文件夹…",
                "创建空数据文件夹",
                "仅显示已检查的位置和一个受限目标。不会打开或连接任何内容。",
                "此操作仅创建空文件夹及其根记录。不会打开任何文件、运行迁移，也不会连接任何设置、文档或服务。",
                "确认",
                "重试检查",
                "取消检查",
                "观察现有数据文件夹…",
                "观察现有数据文件夹（只读）",
            )
        };
        // Preview surface body remains English; only its check-surface entry is localized.
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(&mut app, "id:legacy-preview-action", copy.preview)?;
        wait_text(&mut app, &status(LEGACY_ID), copy.present)?;
        assert_eq!(
            view_text(&app, "id:data-location-summary"),
            LEGACY_MIGRATION_SUMMARY
        );
        assert_eq!(
            view_text(&app, &format!("id:data-location-path-{NEW_ID}")),
            format!("{LEGACY_BASE}/{NEW_ID}")
        );
        app.press("id:legacy-preview-action")?;
        wait_present(&mut app, "id:legacy-preview-title")?;
        assert_eq!(
            view_text(&app, "id:legacy-preview-title"),
            "Legacy folder preview (read-only)"
        );
        assert_eq!(
            view_text(&app, "id:legacy-preview-note"),
            "Read-only list of top-level entries in the legacy folder. File contents are not read."
        );

        // Migration-intent entry stays English and its confirmation rows stay English.
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            "id:migration-intent-action",
            "Record migration intent…",
        )?;
        app.press("id:migration-intent-action")?;
        wait_present(&mut app, "id:migration-intent-confirm-title")?;
        assert_eq!(
            view_text(&app, "id:migration-intent-confirm-title"),
            "Record migration intent"
        );
        assert_eq!(
            view_text(&app, "id:migration-intent-source-label"),
            "Legacy folder (unverified)"
        );
        assert_eq!(
            view_text(&app, "id:migration-intent-impact"),
            "Only the pending migration intent marker will be created. No migration data is copied; no folder is verified, selected, or changed; no settings, documents, or services are opened."
        );

        // Creation confirmation fixed copy is localized; shared rows stay English.
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::AllAbsent)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(&mut app, "id:create-empty-root", create_entry)?;
        wait_text(
            &mut app,
            "id:create-verified-root",
            "Create and use data folder…",
        )?;
        app.press("id:create-empty-root")?;
        wait_present(&mut app, "id:create-root-confirm-title")?;
        wait_text(&mut app, "id:create-root-confirm-title", create_title)?;
        wait_text(&mut app, "id:create-root-confirm-note", create_note)?;
        wait_text(&mut app, "id:create-root-confirm-impact", create_impact)?;
        wait_text(&mut app, "id:create-root-confirm", confirm)?;
        wait_text(&mut app, "id:data-location-retry", retry_check)?;
        wait_text(&mut app, "id:data-location-cancel", cancel_check)?;
        wait_text(&mut app, &status(NEW_ID), "absent")?;

        // Observation entry and panel title are localized; check rows stay localized.
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::NewPresent)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(&mut app, &status(NEW_ID), copy.present)?;
        wait_text(&mut app, "id:observe-existing-root", observe_entry)?;
        app.press("id:observe-existing-root")?;
        wait_present(&mut app, "id:observe-root-title")?;
        wait_text(&mut app, "id:observe-root-title", observe_title)?;

        // Verified-root confirmation rows/body stay English.
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::AllAbsent)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(
            &mut app,
            "id:create-verified-root",
            "Create and use data folder…",
        )?;
        app.press("id:create-verified-root")?;
        wait_present(&mut app, "id:verified-root-confirm-title")?;
        assert_eq!(
            view_text(&app, "id:verified-root-confirm-title"),
            "Create and use data folder"
        );
        wait_text(&mut app, &status(NEW_ID), "absent")?;

        // Reconciliation entry is localized, but its own screen stays English.
        let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Marker)));
        let mut app = start_locale(
            AppProps::new(valid_plan(), probe_arc(&probe)),
            Arc::new(FixedLocale(locale)),
            960.0,
        )?;
        app.wait_for("id:check-data-locations")?;
        open_panel(&mut app)?;
        wait_text(&mut app, "id:reconciliation-action", copy.review)?;
        app.press("id:reconciliation-action")?;
        wait_present(&mut app, "id:reconciliation-panel")?;
        assert_eq!(
            view_text(&app, "id:reconciliation-title"),
            "Pending migration intent (read-only)"
        );
        assert_eq!(
            view_text(&app, "id:reconciliation-note"),
            "Read-only review of the pending migration intent marker. Nothing is migrated, verified, overwritten, or deleted."
        );
    }
    Ok(())
}

fn copy_report_via(locale: Option<&'static str>) -> Result<String, String> {
    let probe = Arc::new(ScriptedProbe::new(fixture_script(Fixture::Legacy)));
    let props = AppProps::new(valid_plan(), probe_arc(&probe));
    let mut app = match locale {
        Some(locale) => start_locale(props, Arc::new(FixedLocale(locale)), 960.0)?,
        None => start_headless(props)?,
    };
    app.wait_for("id:check-data-locations")?;
    open_panel(&mut app)?;
    wait_present(&mut app, "id:data-location-copy-report")?;
    wait_text(
        &mut app,
        &status(LEGACY_ID),
        expected(locale.unwrap_or("en")).present,
    )?;
    app.press("id:data-location-copy-report")?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(report) = app.screen().clipboard() {
            return Ok(report.to_owned());
        }
        if Instant::now() >= deadline {
            return Err("clipboard report was not captured".to_owned());
        }
        app.next_change(Duration::from_millis(20))?;
    }
}

#[test]
fn clipboard_check_report_bytes_stay_english_in_ja_and_zh_cn() -> Result<(), String> {
    let english = copy_report_via(None)?;
    assert!(english.contains("Status: present-unverified"), "{english}");
    for locale in ["ja", "zh-CN"] {
        let localized = copy_report_via(Some(locale))?;
        assert_eq!(localized, english, "{locale}");
    }
    Ok(())
}
