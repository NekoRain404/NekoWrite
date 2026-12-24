use nekooffice_appearance::{AppearancePreference, ColorSchemeChoice, ThemeId};
use nekooffice_localization::LocalePreference;
use nekooffice_storage::settings::{
    SettingsCompletion, SettingsConfirmed, SettingsDocument, SettingsFileBaseline,
    SettingsGeneration, SettingsQueue, SettingsRootEpoch, SettingsTransition,
    SettingsWriteBaseline,
};

fn epoch() -> SettingsRootEpoch {
    SettingsRootEpoch::new(1).expect("epoch")
}

fn baseline(seed: u64) -> SettingsFileBaseline {
    SettingsFileBaseline::from_parts(
        7,
        seed,
        1000,
        0o100600,
        1,
        32,
        format!("sig-{seed}"),
        [seed as u8; 32],
    )
}

fn theme(name: &str) -> ThemeId {
    ThemeId::parse(name).expect("theme id")
}

fn preference(name: &str, color: ColorSchemeChoice) -> AppearancePreference {
    AppearancePreference {
        theme_id: theme(name),
        color_scheme: color,
    }
}

fn queue() -> SettingsQueue {
    SettingsQueue::new(
        epoch(),
        SettingsConfirmed::new(
            SettingsDocument::default(),
            SettingsWriteBaseline::Existing(baseline(1)),
        ),
    )
}

fn start(transition: SettingsTransition) -> nekooffice_storage::settings::SettingsWritePlan {
    match transition {
        SettingsTransition::Start(plan) => plan,
        SettingsTransition::Queued => panic!("expected Start"),
    }
}

#[test]
fn one_appearance_preference_creates_one_plan_overlaying_both_subfields() {
    let mut queue = queue();
    let plan = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("select"),
    );
    assert_eq!(plan.document.theme_id().as_str(), "night");
    assert_eq!(plan.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(plan.fields.len(), 2);
    assert!(
        plan.fields
            .contains(&nekooffice_storage::settings::SettingsField::ThemeId)
    );
    assert!(
        plan.fields
            .contains(&nekooffice_storage::settings::SettingsField::ColorScheme)
    );
    let bytes: serde_json::Value =
        serde_json::from_slice(plan.request.bytes.as_bytes()).expect("json");
    assert_eq!(bytes["themeId"], "night");
    assert_eq!(bytes["colorScheme"], "dark");
    assert!(bytes.get("reducedMotion").is_none());
    assert_eq!(queue.desired_theme_id(), Some(theme("night")));
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Dark));
}

#[test]
fn consecutive_appearance_selections_keep_only_latest_per_subfield_and_merge_next_plan() {
    let mut queue = queue();
    let first = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("first"),
    );
    assert_eq!(
        queue.select_appearance(preference("night", ColorSchemeChoice::Light)),
        Ok(SettingsTransition::Queued)
    );
    assert_eq!(
        queue.select_appearance(preference("dawn", ColorSchemeChoice::System)),
        Ok(SettingsTransition::Queued)
    );
    assert_eq!(queue.desired_theme_id(), Some(theme("dawn")));
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::System));
    assert_eq!(
        queue.complete_saved(
            first.generation,
            epoch(),
            first.document.clone(),
            baseline(2),
        ),
        SettingsCompletion::Saved
    );
    let second = queue.next_plan().expect("second plan");
    assert_eq!(second.document.theme_id().as_str(), "dawn");
    assert_eq!(second.document.color_scheme(), ColorSchemeChoice::System);
    assert_eq!(second.fields.len(), 2);
}

#[test]
fn failure_marks_both_subfields_and_retry_keeps_them_merged_without_auto_retry() {
    let mut queue = queue();
    let plan = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("plan"),
    );
    assert_eq!(
        queue.complete_refused(plan.generation, epoch()),
        SettingsCompletion::Failed
    );
    assert!(
        queue
            .failed_generation_for(nekooffice_storage::settings::SettingsField::ThemeId)
            .is_some()
    );
    assert!(
        queue
            .failed_generation_for(nekooffice_storage::settings::SettingsField::ColorScheme)
            .is_some()
    );
    assert_eq!(queue.next_plan(), None);
    assert!(queue.can_retry_plan_for(nekooffice_storage::settings::SettingsField::ColorScheme));
    let retry = queue.retry_plan().expect("retry both");
    assert_eq!(retry.document.theme_id().as_str(), "night");
    assert_eq!(retry.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(retry.fields.len(), 2);
}

#[test]
fn old_generation_and_root_receipts_are_ignored_for_merged_plan() {
    let mut queue = queue();
    let plan = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("plan"),
    );
    let stale = SettingsGeneration::new(plan.generation.get() + 1).expect("gen");
    assert_eq!(
        queue.complete_saved(stale, epoch(), plan.document.clone(), baseline(2)),
        SettingsCompletion::IgnoredStale
    );
    let wrong_epoch = SettingsRootEpoch::new(9).expect("epoch");
    assert_eq!(
        queue.complete_saved(
            plan.generation,
            wrong_epoch,
            plan.document.clone(),
            baseline(2)
        ),
        SettingsCompletion::IgnoredStale
    );
    assert_eq!(queue.in_flight_generation(), Some(plan.generation));
}

#[test]
fn changed_external_theme_is_adopted_while_local_color_pending_replans() {
    let mut queue = queue();
    let first = start(queue.select(ColorSchemeChoice::Dark).expect("first"));
    assert_eq!(
        queue.select(ColorSchemeChoice::Light),
        Ok(SettingsTransition::Queued)
    );
    assert_eq!(
        queue.complete_baseline_changed(first.generation, epoch()),
        SettingsCompletion::Failed
    );
    let external = SettingsDocument::default().with_theme_id(&theme("external"));
    let transition = queue
        .refresh_after_changed(
            first.generation,
            epoch(),
            external.clone(),
            SettingsWriteBaseline::Existing(baseline(3)),
        )
        .expect("refresh");
    let plan = start(transition);
    // External theme had no local pending intent and survives; local color wins.
    assert_eq!(plan.document.theme_id().as_str(), "external");
    assert_eq!(plan.document.color_scheme(), ColorSchemeChoice::Light);
    assert!(
        !plan
            .fields
            .iter()
            .any(|field| matches!(field, nekooffice_storage::settings::SettingsField::ThemeId))
    );
}

#[test]
fn external_color_is_adopted_while_local_theme_pending_replans() {
    let mut queue = queue();
    let first = start(queue.select(ColorSchemeChoice::Dark).expect("first"));
    assert_eq!(
        queue.select_theme_id(theme("local")),
        Ok(SettingsTransition::Queued)
    );
    // A theme selection while a color write is in flight is queued.
    assert_eq!(
        queue.complete_baseline_changed(first.generation, epoch()),
        SettingsCompletion::Failed
    );
    let external = SettingsDocument::default().with_color_scheme(ColorSchemeChoice::Dark);
    let plan = start(
        queue
            .refresh_after_changed(
                first.generation,
                epoch(),
                external,
                SettingsWriteBaseline::Existing(baseline(4)),
            )
            .expect("refresh"),
    );
    assert_eq!(plan.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(plan.document.theme_id().as_str(), "local");
    assert!(
        plan.fields
            .contains(&nekooffice_storage::settings::SettingsField::ThemeId)
    );
}

#[test]
fn unknown_reconciliation_accepts_merged_candidate_once_and_retries_nothing() {
    let mut queue = queue();
    let plan = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("plan"),
    );
    assert!(queue.begin_unknown_reconcile(plan.generation, epoch()));
    assert_eq!(
        queue.complete_reconciled_candidate(
            plan.generation,
            epoch(),
            plan.document.clone(),
            baseline(2),
        ),
        SettingsCompletion::Saved
    );
    assert_eq!(queue.confirmed().document.theme_id().as_str(), "night");
    assert_eq!(
        queue.confirmed().document.color_scheme(),
        ColorSchemeChoice::Dark
    );
    assert_eq!(queue.next_plan(), None);
    assert_eq!(queue.retry_plan(), None);
}

#[test]
fn unknown_reconciliation_old_candidate_fails_both_subfields_without_auto_retry() {
    let mut queue = queue();
    let plan = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("plan"),
    );
    assert!(queue.begin_unknown_reconcile(plan.generation, epoch()));
    assert_eq!(
        queue.complete_reconciled_old(plan.generation, epoch()),
        SettingsCompletion::Failed
    );
    assert!(
        queue
            .failed_generation_for(nekooffice_storage::settings::SettingsField::ThemeId)
            .is_some()
    );
    assert!(
        queue
            .failed_generation_for(nekooffice_storage::settings::SettingsField::ColorScheme)
            .is_some()
    );
    assert_eq!(queue.next_plan(), None);
    assert!(queue.can_retry_plan_for(nekooffice_storage::settings::SettingsField::ColorScheme));
}

#[test]
fn locale_and_appearance_remain_independent_plans_under_concurrency() {
    let mut queue = queue();
    let appearance = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("appearance"),
    );
    assert_eq!(
        queue.select_locale(LocalePreference::Explicit(
            nekooffice_localization::LanguageTag::parse("ja").expect("tag")
        )),
        Ok(SettingsTransition::Queued)
    );
    assert_eq!(
        queue.complete_saved(
            appearance.generation,
            epoch(),
            appearance.document.clone(),
            baseline(2),
        ),
        SettingsCompletion::Saved
    );
    let locale = queue.next_plan().expect("locale plan");
    assert_eq!(
        locale.fields.as_ref(),
        &[nekooffice_storage::settings::SettingsField::Locale]
    );
    assert_eq!(locale.document.theme_id().as_str(), "night");
    assert_eq!(locale.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(
        locale.document.locale(),
        LocalePreference::Explicit(nekooffice_localization::LanguageTag::parse("ja").expect("tag"))
    );
    let bytes: serde_json::Value =
        serde_json::from_slice(locale.request.bytes.as_bytes()).expect("json");
    assert!(bytes.get("reducedMotion").is_none());
}

#[test]
fn satisfied_saved_pending_does_not_override_a_later_external_appearance_change() {
    let mut queue = queue();
    let color = start(queue.select(ColorSchemeChoice::Light).expect("color"));
    assert_eq!(
        queue.complete_saved(
            color.generation,
            epoch(),
            color.document.clone(),
            baseline(2),
        ),
        SettingsCompletion::Saved
    );
    // A later unrelated domain write supplies the Changed baseline trigger.
    let locale = start(
        queue
            .select_locale(LocalePreference::Explicit(
                nekooffice_localization::LanguageTag::parse("ja").expect("tag"),
            ))
            .expect("locale"),
    );
    assert_eq!(
        queue.complete_baseline_changed(locale.generation, epoch()),
        SettingsCompletion::Failed
    );
    let external = SettingsDocument::default()
        .with_theme_id(&theme("external"))
        .with_color_scheme(ColorSchemeChoice::System);
    let transition = queue
        .refresh_after_changed(
            locale.generation,
            epoch(),
            external.clone(),
            SettingsWriteBaseline::Existing(baseline(3)),
        )
        .expect("refresh");
    let plan = start(transition);
    assert_eq!(
        plan.fields.as_ref(),
        &[nekooffice_storage::settings::SettingsField::Locale]
    );
    assert_eq!(plan.document.theme_id().as_str(), "external");
    assert_eq!(plan.document.color_scheme(), ColorSchemeChoice::System);
    assert_eq!(queue.confirmed().document, external);
    assert!(
        queue
            .pending_value(nekooffice_storage::settings::SettingsField::ColorScheme)
            .is_none()
    );
    assert!(
        queue
            .pending_value(nekooffice_storage::settings::SettingsField::ThemeId)
            .is_none()
    );
}

#[test]
fn refused_group_blocks_half_set_and_new_selection_retries_both_subfields() {
    let mut queue = queue();
    let first = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("first"),
    );
    assert_eq!(
        queue.complete_refused(first.generation, epoch()),
        SettingsCompletion::Failed
    );
    assert!(queue.can_retry_plan_for(nekooffice_storage::settings::SettingsField::ColorScheme));
    assert_eq!(
        queue.next_plan(),
        None,
        "failed appearance group is not auto-retried"
    );

    // Changing only color starts a fresh whole-group attempt; the failed theme
    // pending is inherited, never written alone against the old confirmed file.
    let second = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Light))
            .expect("second"),
    );
    assert_eq!(second.document.theme_id().as_str(), "night");
    assert_eq!(second.document.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(second.fields.len(), 2);
    assert_eq!(queue.confirmed().document.theme_id().as_str(), "builtin");
    assert_eq!(
        queue.confirmed().document.color_scheme(),
        ColorSchemeChoice::System
    );
    assert!(
        queue
            .failed_generation_for(nekooffice_storage::settings::SettingsField::ThemeId)
            .is_none()
    );
    assert!(
        queue
            .failed_generation_for(nekooffice_storage::settings::SettingsField::ColorScheme)
            .is_none()
    );

    // A second refusal restores group-wide retryability rather than hiding it.
    assert_eq!(
        queue.complete_refused(second.generation, epoch()),
        SettingsCompletion::Failed
    );
    assert_eq!(queue.next_plan(), None);
    assert!(queue.can_retry_plan_for(nekooffice_storage::settings::SettingsField::ThemeId));
    let retry = queue.retry_plan().expect("manual retry");
    assert_eq!(retry.document.theme_id().as_str(), "night");
    assert_eq!(retry.document.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(retry.fields.len(), 2);
}

#[test]
fn same_value_selection_after_refusal_retries_whole_group_instead_of_sticking_saving() {
    let mut queue = queue();
    let first = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("first"),
    );
    assert_eq!(
        queue.complete_refused(first.generation, epoch()),
        SettingsCompletion::Failed
    );
    let retry = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("same-value retry starts"),
    );
    assert_eq!(retry.document.theme_id().as_str(), "night");
    assert_eq!(retry.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(retry.fields.len(), 2);
    assert_eq!(
        queue.complete_saved(
            retry.generation,
            epoch(),
            retry.document.clone(),
            baseline(2),
        ),
        SettingsCompletion::Saved
    );
    assert_eq!(queue.confirmed().document.theme_id().as_str(), "night");
    assert_eq!(
        queue.confirmed().document.color_scheme(),
        ColorSchemeChoice::Dark
    );
    assert_eq!(queue.next_plan(), None);
}

#[test]
fn appearance_retry_waits_for_other_domain_inflight_then_merges_both_subfields() {
    let mut queue = queue();
    let first = start(
        queue
            .select_appearance(preference("night", ColorSchemeChoice::Dark))
            .expect("first"),
    );
    assert_eq!(
        queue.complete_refused(first.generation, epoch()),
        SettingsCompletion::Failed
    );
    // Locale owns the writer; retrying appearance must queue without losing
    // either failed appearance subfield.
    let locale = start(
        queue
            .select_locale(LocalePreference::Explicit(
                nekooffice_localization::LanguageTag::parse("ja").expect("tag"),
            ))
            .expect("locale"),
    );
    assert_eq!(
        queue.select_appearance(preference("night", ColorSchemeChoice::Dark)),
        Ok(SettingsTransition::Queued)
    );
    assert_eq!(
        queue.complete_saved(
            locale.generation,
            epoch(),
            locale.document.clone(),
            baseline(2),
        ),
        SettingsCompletion::Saved
    );
    let appearance = queue.next_plan().expect("merged appearance retry");
    assert_eq!(appearance.document.theme_id().as_str(), "night");
    assert_eq!(appearance.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(appearance.fields.len(), 2);
    assert!(appearance.document.locale() == locale.document.locale());
}
