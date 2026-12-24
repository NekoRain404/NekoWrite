use nekooffice_localization::{LanguageTag, LocalePreference};
use nekooffice_storage::settings::{
    ColorSchemeChoice, SettingsCompletion, SettingsConfirmed, SettingsDocument, SettingsField,
    SettingsFileBaseline, SettingsQueue, SettingsRootEpoch, SettingsTransition,
    SettingsWriteBaseline,
};

fn epoch() -> SettingsRootEpoch {
    SettingsRootEpoch::new(1).unwrap()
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

fn queue() -> SettingsQueue {
    SettingsQueue::new(
        epoch(),
        SettingsConfirmed::new(
            SettingsDocument::default(),
            SettingsWriteBaseline::Existing(baseline(1)),
        ),
    )
}

fn fr() -> LocalePreference {
    LocalePreference::Explicit(LanguageTag::parse("fr").unwrap())
}

fn start<F>(
    transition: Result<SettingsTransition, nekooffice_storage::settings::SettingsQueueError>,
    f: F,
) -> nekooffice_storage::settings::SettingsWritePlan
where
    F: Fn(&str),
{
    match transition.expect("transition") {
        SettingsTransition::Start(plan) => plan,
        SettingsTransition::Queued => {
            f("queued");
            panic!("expected start")
        }
    }
}

#[test]
fn locale_and_colour_plans_patch_one_domain_and_keep_fifo_fairness() {
    let mut queue = queue();
    let first = start(queue.select(ColorSchemeChoice::Light), |_| {});
    assert_eq!(first.field, SettingsField::ColorScheme);
    assert_eq!(
        queue.select_locale(fr()).unwrap(),
        SettingsTransition::Queued
    );
    assert_eq!(
        queue.select(ColorSchemeChoice::Dark).unwrap(),
        SettingsTransition::Queued
    );
    assert_eq!(
        queue.complete_saved(
            first.generation,
            epoch(),
            first.document.clone(),
            baseline(2)
        ),
        SettingsCompletion::Saved
    );
    let locale_plan = queue.next_plan().expect("locale is earliest pending");
    assert_eq!(locale_plan.field, SettingsField::Locale);
    assert_eq!(locale_plan.document.locale(), fr());
    assert_eq!(
        locale_plan.document.color_scheme(),
        ColorSchemeChoice::Light
    );
    assert_eq!(
        queue.complete_saved(
            locale_plan.generation,
            epoch(),
            locale_plan.document.clone(),
            baseline(3)
        ),
        SettingsCompletion::Saved
    );
    let color_plan = queue.next_plan().expect("newer colour remains");
    assert_eq!(color_plan.field, SettingsField::ColorScheme);
    assert_eq!(color_plan.document.locale(), fr());
    assert_eq!(color_plan.document.color_scheme(), ColorSchemeChoice::Dark);
}

#[test]
fn newer_same_domain_pending_survives_older_confirmation() {
    let mut queue = queue();
    let first = start(queue.select(ColorSchemeChoice::Light), |_| {});
    assert_eq!(
        queue.select(ColorSchemeChoice::Dark).unwrap(),
        SettingsTransition::Queued
    );
    queue.complete_saved(
        first.generation,
        epoch(),
        first.document.clone(),
        baseline(2),
    );
    let next = queue.next_plan().unwrap();
    assert_eq!(next.document.color_scheme(), ColorSchemeChoice::Dark);
}

#[test]
fn domain_failure_is_retryable_without_blocking_another_domain() {
    let mut queue = queue();
    let locale = start(queue.select_locale(fr()), |_| {});
    assert_eq!(
        queue.select(ColorSchemeChoice::Dark).unwrap(),
        SettingsTransition::Queued
    );
    assert_eq!(
        queue.complete_refused(locale.generation, epoch()),
        SettingsCompletion::Failed
    );
    assert_eq!(
        queue.failed_generation_for(SettingsField::Locale),
        Some(locale.generation)
    );
    assert_eq!(
        queue.failed_generation_for(SettingsField::ColorScheme),
        None
    );
    let color = queue.next_plan().expect("other domain can progress");
    assert_eq!(color.field, SettingsField::ColorScheme);
    queue.complete_saved(
        color.generation,
        epoch(),
        color.document.clone(),
        baseline(2),
    );
    assert!(queue.can_retry_plan_for(SettingsField::Locale));
    let retry = queue
        .retry_plan_for(SettingsField::Locale)
        .expect("retry locale");
    assert_eq!(retry.field, SettingsField::Locale);
    assert_eq!(retry.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(queue.failed_generation_for(SettingsField::Locale), None);
}

#[test]
fn stale_receipts_do_not_confirm_or_clear_other_domain_failures() {
    let mut queue = queue();
    let locale = start(queue.select_locale(fr()), |_| {});
    assert_eq!(
        queue.complete_saved(
            locale.generation,
            epoch(),
            locale.document.clone(),
            baseline(2)
        ),
        SettingsCompletion::Saved
    );
    assert_eq!(queue.confirmed().document.locale(), fr());
    assert_eq!(
        queue.complete_saved(
            locale.generation,
            epoch(),
            SettingsDocument::default(),
            baseline(3)
        ),
        SettingsCompletion::IgnoredStale
    );
    assert_eq!(queue.confirmed().document.locale(), fr());
}

#[test]
fn uncertain_and_root_loss_remain_queue_wide_fail_closed() {
    let mut queue = queue();
    let plan = start(queue.select_locale(fr()), |_| {});
    assert!(queue.begin_unknown_reconcile(plan.generation, epoch()));
    assert_eq!(
        queue.complete_reconciled_unresolved(plan.generation, epoch()),
        SettingsCompletion::Uncertain
    );
    assert!(queue.is_uncertain());
    assert_eq!(
        queue.select(ColorSchemeChoice::Light),
        Err(nekooffice_storage::settings::SettingsQueueError::BaselineStale)
    );
    assert_eq!(queue.next_plan(), None);
    assert_eq!(queue.retry_plan_for(SettingsField::Locale), None);
    let mut lost = queue;
    lost.root_lost();
    assert!(lost.is_root_lost());
    assert_eq!(lost.next_plan(), None);
}

fn ja() -> LocalePreference {
    LocalePreference::Explicit(LanguageTag::parse("ja").unwrap())
}

#[test]
fn reselected_failed_locale_while_colour_in_flight_is_not_stuck() {
    let mut queue = queue();
    let locale = start(queue.select_locale(fr()), |_| {});
    assert_eq!(
        queue.select(ColorSchemeChoice::Dark).unwrap(),
        SettingsTransition::Queued
    );
    assert_eq!(
        queue.complete_refused(locale.generation, epoch()),
        SettingsCompletion::Failed
    );
    let colour = queue.next_plan().expect("other domain progresses");
    assert_eq!(colour.field, SettingsField::ColorScheme);
    assert_eq!(
        queue.select_locale(ja()).unwrap(),
        SettingsTransition::Queued
    );
    assert_eq!(queue.failed_generation_for(SettingsField::Locale), None);
    assert_eq!(
        queue.complete_saved(
            colour.generation,
            epoch(),
            colour.document.clone(),
            baseline(2)
        ),
        SettingsCompletion::Saved
    );
    let locale_plan = queue
        .next_plan()
        .expect("reselected locale writes after colour");
    assert_eq!(locale_plan.field, SettingsField::Locale);
    assert_eq!(locale_plan.document.locale(), ja());
    assert_eq!(locale_plan.document.color_scheme(), ColorSchemeChoice::Dark);
}

#[test]
fn selection_with_idle_older_pending_starts_the_earliest_domain_first() {
    let mut queue = queue();
    let locale = start(queue.select_locale(fr()), |_| {});
    assert_eq!(
        queue.select(ColorSchemeChoice::Dark).unwrap(),
        SettingsTransition::Queued
    );
    assert_eq!(
        queue.complete_refused(locale.generation, epoch()),
        SettingsCompletion::Failed
    );
    // No explicit next_plan(): the new locale selection must still schedule the
    // older colour sequence instead of bypassing FIFO.
    match queue.select_locale(ja()).expect("accepted") {
        SettingsTransition::Start(plan) => {
            assert_eq!(plan.field, SettingsField::ColorScheme);
            assert_eq!(plan.document.color_scheme(), ColorSchemeChoice::Dark);
        }
        SettingsTransition::Queued => panic!("older pending colour should start"),
    }
    assert_eq!(queue.failed_generation_for(SettingsField::Locale), None);
}

#[test]
fn baseline_untrusted_selection_clears_failed_locale_and_refresh_writes_colour_then_locale() {
    let mut queue = queue();
    let locale = start(queue.select_locale(fr()), |_| {});
    assert_eq!(
        queue.select(ColorSchemeChoice::Dark).unwrap(),
        SettingsTransition::Queued
    );
    assert_eq!(
        queue.complete_refused(locale.generation, epoch()),
        SettingsCompletion::Failed
    );
    let colour = queue
        .next_plan()
        .expect("colour starts after locale failure");
    assert_eq!(colour.field, SettingsField::ColorScheme);
    assert_eq!(
        queue.complete_baseline_changed(colour.generation, epoch()),
        SettingsCompletion::Failed
    );
    assert!(queue.is_baseline_untrusted());
    assert_eq!(
        queue.select_locale(ja()),
        Err(nekooffice_storage::settings::SettingsQueueError::BaselineStale)
    );
    assert_eq!(queue.failed_generation_for(SettingsField::Locale), None);
    assert_eq!(
        queue.failed_generation_for(SettingsField::ColorScheme),
        Some(colour.generation)
    );
    let SettingsTransition::Start(refreshed_colour) = queue
        .refresh_after_changed(
            colour.generation,
            epoch(),
            SettingsDocument::default(),
            SettingsWriteBaseline::Existing(baseline(4)),
        )
        .expect("refresh")
    else {
        panic!("expected colour start");
    };
    assert_eq!(refreshed_colour.field, SettingsField::ColorScheme);
    assert_eq!(
        refreshed_colour.document.color_scheme(),
        ColorSchemeChoice::Dark
    );
    assert_eq!(
        queue.complete_saved(
            refreshed_colour.generation,
            epoch(),
            refreshed_colour.document.clone(),
            baseline(5)
        ),
        SettingsCompletion::Saved
    );
    let locale_plan = queue.next_plan().expect("locale follows colour");
    assert_eq!(locale_plan.field, SettingsField::Locale);
    assert_eq!(locale_plan.document.locale(), ja());
    assert_eq!(locale_plan.document.color_scheme(), ColorSchemeChoice::Dark);
}
