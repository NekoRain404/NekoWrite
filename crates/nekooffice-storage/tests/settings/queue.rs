use nekooffice_storage::settings::{
    ColorSchemeChoice, SettingsCompletion, SettingsConfirmed, SettingsDocument,
    SettingsFileBaseline, SettingsGeneration, SettingsQueue, SettingsQueueError, SettingsRootEpoch,
    SettingsTransition, SettingsWriteBaseline, SettingsWritePlan,
};

fn epoch() -> SettingsRootEpoch {
    epoch_of(1)
}

fn epoch_of(value: u64) -> SettingsRootEpoch {
    SettingsRootEpoch::new(value).expect("epoch")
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

fn confirmed(
    document: SettingsDocument,
    baseline: Option<SettingsFileBaseline>,
) -> SettingsConfirmed {
    SettingsConfirmed::new(
        document,
        match baseline {
            Some(b) => SettingsWriteBaseline::Existing(b),
            None => SettingsWriteBaseline::Absent,
        },
    )
}

fn large_document(pad: usize) -> SettingsDocument {
    let prefix = br#"{"schema":1,"x":""#;
    let suffix = br#""}"#;
    // Compact output sizes include the always-written themeId field:
    // dark=60+pad, light=61+pad, system=62+pad.
    let mut input = prefix.to_vec();
    input.extend(std::iter::repeat_n(b'a', pad));
    input.extend_from_slice(suffix);
    SettingsDocument::decode(&input).expect("near max document")
}

fn assert_confirmed_existing(
    queue: &SettingsQueue,
    document: &SettingsDocument,
    baseline: &SettingsFileBaseline,
) {
    assert_eq!(queue.confirmed().document, *document);
    assert_eq!(
        queue.confirmed().baseline,
        SettingsWriteBaseline::Existing(baseline.clone())
    );
}

fn queue_with_existing(
    document: SettingsDocument,
    baseline: SettingsFileBaseline,
) -> SettingsQueue {
    SettingsQueue::new(epoch(), confirmed(document, Some(baseline)))
}

fn start(queue: &mut SettingsQueue, choice: ColorSchemeChoice) -> SettingsWritePlan {
    match queue.select(choice).expect("start") {
        SettingsTransition::Start(plan) => plan,
        SettingsTransition::Queued => panic!("expected Start"),
    }
}

fn assert_select_err(
    queue: &mut SettingsQueue,
    choice: ColorSchemeChoice,
    error: SettingsQueueError,
) {
    assert_eq!(queue.select(choice), Err(error));
}

fn assert_queued(queue: &mut SettingsQueue, choice: ColorSchemeChoice) {
    assert_eq!(queue.select(choice), Ok(SettingsTransition::Queued));
}

fn assert_refused_failed(queue: &mut SettingsQueue, generation: SettingsGeneration) {
    assert_eq!(
        queue.complete_refused(generation, epoch()),
        SettingsCompletion::Failed
    );
}

fn assert_changed_failed(queue: &mut SettingsQueue, generation: SettingsGeneration) {
    assert_eq!(
        queue.complete_baseline_changed(generation, epoch()),
        SettingsCompletion::Failed
    );
}

fn assert_retry_blocked(
    queue: &mut SettingsQueue,
    desired: ColorSchemeChoice,
    failed: Option<SettingsGeneration>,
) {
    assert_eq!(queue.desired(), Some(desired));
    assert_eq!(queue.in_flight_generation(), None);
    assert_eq!(queue.failed_generation(), failed);
    assert!(!queue.can_retry_plan());
    assert_eq!(queue.next_plan(), None);
    assert_eq!(queue.retry_plan(), None);
    assert_eq!(queue.desired(), Some(desired));
    assert_eq!(queue.in_flight_generation(), None);
    assert_eq!(queue.failed_generation(), failed);
}

fn plan_parts(
    transition: SettingsTransition,
) -> (
    SettingsGeneration,
    ColorSchemeChoice,
    SettingsWriteBaseline,
    Vec<u8>,
) {
    match transition {
        SettingsTransition::Start(plan) => (
            plan.generation,
            plan.document.color_scheme(),
            plan.request.baseline.clone(),
            plan.request.bytes.as_bytes().to_vec(),
        ),
        SettingsTransition::Queued => panic!("expected Start"),
    }
}

#[test]
fn select_starts_merged_plan_and_queues_only_latest_choice() {
    let mut queue = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let (generation, choice, write_baseline, bytes) =
        plan_parts(queue.select(ColorSchemeChoice::Light).expect("select"));
    assert_eq!(generation.get(), 1);
    assert_eq!(choice, ColorSchemeChoice::Light);
    assert_eq!(write_baseline, SettingsWriteBaseline::Absent);
    assert_eq!(
        SettingsDocument::decode(&bytes)
            .expect("decode")
            .color_scheme(),
        ColorSchemeChoice::Light
    );
    assert_eq!(queue.in_flight_generation(), Some(generation));
    assert_queued(&mut queue, ColorSchemeChoice::Dark);
    assert_queued(&mut queue, ColorSchemeChoice::System);
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::System));
    assert_eq!(
        queue.complete_saved(
            generation,
            epoch(),
            SettingsDocument::default().with_color_scheme(ColorSchemeChoice::Light),
            baseline(1)
        ),
        SettingsCompletion::Saved
    );
    assert_eq!(queue.in_flight_generation(), None);
    let plan = queue.next_plan().expect("latest pending plan");
    assert_eq!(plan.generation.get(), 2);
    assert_eq!(plan.document.color_scheme(), ColorSchemeChoice::System);
    assert_eq!(
        plan.request.baseline,
        SettingsWriteBaseline::Existing(baseline(1))
    );
}

#[test]
fn stale_and_old_root_generations_are_ignored() {
    let mut queue = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let plan = start(&mut queue, ColorSchemeChoice::Light);
    let wrong = SettingsGeneration::new(plan.generation.get() + 1).expect("gen");
    assert_eq!(
        queue.complete_saved(wrong, epoch(), SettingsDocument::default(), baseline(1)),
        SettingsCompletion::IgnoredStale
    );
    assert!(!queue.begin_unknown_reconcile(wrong, epoch()));
    assert_eq!(
        queue.complete_refused(wrong, epoch()),
        SettingsCompletion::IgnoredStale
    );
    let stale_failed = queue.refresh_after_changed(
        wrong,
        epoch(),
        SettingsDocument::default(),
        SettingsWriteBaseline::Absent,
    );
    assert_eq!(stale_failed, Err(SettingsQueueError::StaleGeneration));
    assert_eq!(queue.in_flight_generation(), Some(plan.generation));
}

#[test]
fn refused_keeps_old_confirmed_and_retry_uses_latest_pending() {
    let mut queue = SettingsQueue::new(
        epoch(),
        confirmed(SettingsDocument::default(), Some(baseline(3))),
    );
    let first = start(&mut queue, ColorSchemeChoice::Light);
    assert_queued(&mut queue, ColorSchemeChoice::Dark);
    assert_refused_failed(&mut queue, first.generation);
    assert_eq!(queue.failed_generation(), Some(first.generation));
    assert_eq!(
        queue.confirmed().document.color_scheme(),
        ColorSchemeChoice::System
    );
    assert_eq!(
        queue.confirmed().baseline,
        SettingsWriteBaseline::Existing(baseline(3))
    );
    let confirmed_document = queue.confirmed().document.clone();
    let confirmed_baseline = queue.confirmed().baseline.clone();
    assert!(queue.can_retry_plan());
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Dark));
    assert_eq!(queue.failed_generation(), Some(first.generation));
    assert_eq!(queue.in_flight_generation(), None);
    assert_eq!(queue.confirmed().document, confirmed_document);
    assert_eq!(queue.confirmed().baseline, confirmed_baseline);
    let retry = queue.retry_plan().expect("retry latest pending");
    assert_eq!(retry.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(retry.generation.get(), first.generation.get() + 1);
    assert_eq!(
        retry.request.baseline,
        SettingsWriteBaseline::Existing(baseline(3))
    );
    assert_eq!(queue.failed_generation(), None);
}

#[test]
fn refresh_after_changed_only_matches_failed_generation_and_keeps_latest_pending() {
    let mut queue = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let first = start(&mut queue, ColorSchemeChoice::Light);
    assert_queued(&mut queue, ColorSchemeChoice::Dark);
    assert_refused_failed(&mut queue, first.generation);
    let refreshed_doc =
        SettingsDocument::decode(br#"{"schema":1,"colorScheme":"system","unknown":{"k":1}}"#)
            .expect("doc");
    let SettingsTransition::Start(next) = queue
        .refresh_after_changed(
            first.generation,
            epoch(),
            refreshed_doc.clone(),
            SettingsWriteBaseline::Existing(baseline(9)),
        )
        .expect("refresh")
    else {
        panic!("expected Start");
    };
    assert_eq!(next.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(
        next.request.baseline,
        SettingsWriteBaseline::Existing(baseline(9))
    );
    let value: serde_json::Value =
        serde_json::from_slice(next.request.bytes.as_bytes()).expect("json");
    assert_eq!(value["unknown"]["k"], 1);
    assert_eq!(queue.failed_generation(), None);
    assert_eq!(queue.confirmed().document, refreshed_doc);
}

#[test]
fn refresh_after_changed_absent_uses_default_document_and_can_stop() {
    let mut queue = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let first = start(&mut queue, ColorSchemeChoice::Light);
    queue.suspend();
    assert_refused_failed(&mut queue, first.generation);
    assert_eq!(
        queue
            .refresh_after_changed(
                first.generation,
                epoch(),
                SettingsDocument::default(),
                SettingsWriteBaseline::Absent
            )
            .expect("refresh"),
        SettingsTransition::Queued
    );
    assert_eq!(queue.confirmed().baseline, SettingsWriteBaseline::Absent);
    assert_eq!(queue.next_plan(), None);
}

#[test]
fn unknown_reconciliation_never_auto_writes() {
    let mut queue = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let plan = start(&mut queue, ColorSchemeChoice::Light);
    assert!(queue.begin_unknown_reconcile(plan.generation, epoch()));
    assert!(queue.is_reconciling());
    assert_eq!(queue.next_plan(), None);
    assert_eq!(queue.retry_plan(), None);
    let candidate = plan.document.clone();
    assert_eq!(
        queue.complete_reconciled_candidate(plan.generation, epoch(), candidate, baseline(5)),
        SettingsCompletion::Saved
    );
    assert!(!queue.is_reconciling());
    assert_eq!(
        queue.confirmed().document.color_scheme(),
        ColorSchemeChoice::Light
    );
    assert_eq!(
        queue.confirmed().baseline,
        SettingsWriteBaseline::Existing(baseline(5))
    );
    assert_eq!(queue.next_plan(), None);

    let mut old = SettingsQueue::new(
        epoch(),
        confirmed(SettingsDocument::default(), Some(baseline(5))),
    );
    let plan = start(&mut old, ColorSchemeChoice::Dark);
    assert!(old.begin_unknown_reconcile(plan.generation, epoch()));
    assert_eq!(
        old.complete_reconciled_old(plan.generation, epoch()),
        SettingsCompletion::Failed
    );
    assert_eq!(old.failed_generation(), Some(plan.generation));
    assert_eq!(
        old.confirmed().document.color_scheme(),
        ColorSchemeChoice::System
    );

    let mut unresolved = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let plan = start(&mut unresolved, ColorSchemeChoice::Dark);
    assert!(unresolved.begin_unknown_reconcile(plan.generation, epoch()));
    assert_eq!(
        unresolved.complete_reconciled_unresolved(plan.generation, epoch()),
        SettingsCompletion::Uncertain
    );
    assert!(unresolved.is_uncertain());
    assert_select_err(
        &mut unresolved,
        ColorSchemeChoice::Light,
        SettingsQueueError::BaselineStale,
    );
    assert_eq!(unresolved.desired(), None);
    assert_eq!(unresolved.next_plan(), None);
    assert_eq!(unresolved.retry_plan(), None);
}

#[test]
fn root_lost_and_suspend_clear_pending_and_ignore_old_results() {
    let mut queue = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let plan = start(&mut queue, ColorSchemeChoice::Light);
    queue.suspend();
    assert_eq!(queue.desired(), None);
    assert_eq!(
        queue.complete_saved(plan.generation, epoch(), plan.document.clone(), baseline(2)),
        SettingsCompletion::Saved
    );
    assert_eq!(queue.next_plan(), None);

    let mut lost = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let plan = start(&mut lost, ColorSchemeChoice::Light);
    lost.root_lost();
    assert!(lost.is_root_lost());
    assert_eq!(
        lost.complete_saved(plan.generation, epoch(), plan.document.clone(), baseline(2)),
        SettingsCompletion::IgnoredStale
    );
    assert_eq!(lost.next_plan(), None);
    assert_select_err(
        &mut lost,
        ColorSchemeChoice::Dark,
        SettingsQueueError::BaselineStale,
    );
    assert_eq!(lost.desired(), None);
}

#[test]
fn generation_exhaustion_and_encode_error_do_not_change_confirmed_or_emit_plan() {
    let mut exhausted = SettingsQueue::with_generation_seed(
        epoch(),
        confirmed(SettingsDocument::default(), None),
        u64::MAX,
    );
    assert_select_err(
        &mut exhausted,
        ColorSchemeChoice::Light,
        SettingsQueueError::GenerationExhausted,
    );
    assert_eq!(exhausted.desired(), Some(ColorSchemeChoice::Light));
    assert_eq!(exhausted.in_flight_generation(), None);
    assert_eq!(exhausted.confirmed().document, SettingsDocument::default());
    assert_eq!(exhausted.next_plan(), None);
    assert_eq!(exhausted.desired(), Some(ColorSchemeChoice::Light));
    assert_select_err(
        &mut exhausted,
        ColorSchemeChoice::Dark,
        SettingsQueueError::GenerationExhausted,
    );
    assert_eq!(exhausted.desired(), Some(ColorSchemeChoice::Dark));
    assert_eq!(exhausted.in_flight_generation(), None);
    assert_eq!(exhausted.next_plan(), None);
    assert_eq!(exhausted.desired(), Some(ColorSchemeChoice::Dark));

    let large = large_document(65536 - 60);
    let mut queue = SettingsQueue::new(epoch(), confirmed(large.clone(), None));
    assert_select_err(
        &mut queue,
        ColorSchemeChoice::Light,
        SettingsQueueError::EncodeError,
    );
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Light));
    assert_eq!(queue.confirmed().document, large);
    assert_eq!(queue.next_plan(), None);
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Light));
}

#[test]
fn root_epoch_mismatch_is_ignored_even_when_generation_values_collide() {
    let mut queue = SettingsQueue::new(epoch_of(2), confirmed(SettingsDocument::default(), None));
    let plan = start(&mut queue, ColorSchemeChoice::Light);
    assert_eq!(plan.generation.get(), 1);
    assert_eq!(
        queue.complete_saved(
            plan.generation,
            epoch_of(1),
            SettingsDocument::default().with_color_scheme(ColorSchemeChoice::Light),
            baseline(1)
        ),
        SettingsCompletion::IgnoredStale
    );
    assert_eq!(
        queue.complete_refused(plan.generation, epoch_of(1)),
        SettingsCompletion::IgnoredStale
    );
    assert!(!queue.begin_unknown_reconcile(plan.generation, epoch_of(1)));
    assert_eq!(
        queue.refresh_after_changed(
            plan.generation,
            epoch_of(1),
            SettingsDocument::default(),
            SettingsWriteBaseline::Absent
        ),
        Err(SettingsQueueError::StaleGeneration)
    );
    assert_eq!(queue.confirmed().document, SettingsDocument::default());
    assert_eq!(queue.in_flight_generation(), Some(plan.generation));
    assert_eq!(
        queue.complete_saved(
            plan.generation,
            epoch_of(2),
            SettingsDocument::default().with_color_scheme(ColorSchemeChoice::Light),
            baseline(1)
        ),
        SettingsCompletion::Saved
    );
}

#[test]
fn baseline_changed_blocks_select_and_retry_until_refresh_keeps_latest_pending() {
    let mut queue = SettingsQueue::new(
        epoch(),
        confirmed(SettingsDocument::default(), Some(baseline(3))),
    );
    let first = start(&mut queue, ColorSchemeChoice::Light);
    assert_changed_failed(&mut queue, first.generation);
    assert!(queue.is_baseline_untrusted());
    assert_select_err(
        &mut queue,
        ColorSchemeChoice::Dark,
        SettingsQueueError::BaselineStale,
    );
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Dark));
    assert_eq!(queue.in_flight_generation(), None);
    assert_eq!(queue.next_plan(), None);
    assert_eq!(queue.retry_plan(), None);
    assert_eq!(
        queue.refresh_after_changed(
            first.generation,
            epoch_of(2),
            SettingsDocument::default(),
            SettingsWriteBaseline::Existing(baseline(9))
        ),
        Err(SettingsQueueError::StaleGeneration)
    );
    let SettingsTransition::Start(next) = queue
        .refresh_after_changed(
            first.generation,
            epoch(),
            SettingsDocument::default(),
            SettingsWriteBaseline::Existing(baseline(9)),
        )
        .expect("refresh")
    else {
        panic!("expected Start");
    };
    assert_eq!(next.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(next.generation.get(), first.generation.get() + 1);
    assert!(!queue.is_baseline_untrusted());
}

#[test]
fn trusted_failed_baseline_allows_new_selection_without_stale_error() {
    let mut queue = SettingsQueue::new(epoch(), confirmed(SettingsDocument::default(), None));
    let first = start(&mut queue, ColorSchemeChoice::Light);
    assert_refused_failed(&mut queue, first.generation);
    let next = start(&mut queue, ColorSchemeChoice::Dark);
    assert_eq!(next.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(next.generation.get(), first.generation.get() + 1);
    assert_eq!(queue.failed_generation(), None);
}

#[test]
fn baseline_debug_is_sanitized() {
    let debug = format!("{:?}", baseline(123));
    assert!(debug.contains("kind=file"), "{debug}");
    assert!(debug.contains("has_content=true"), "{debug}");
    assert!(debug.contains("sha_len=32"), "{debug}");
    assert!(!debug.contains("dev="), "{debug}");
    assert!(!debug.contains("ino="), "{debug}");
    assert!(!debug.contains("size="), "{debug}");
    assert!(!debug.contains("mode="), "{debug}");
    assert!(!debug.contains("123"), "{debug}");
}

#[test]
fn in_flight_encode_failure_keeps_latest_pending_and_never_writes_it() {
    let large = large_document(65536 - 60);
    assert_eq!(
        large
            .with_color_scheme(ColorSchemeChoice::Dark)
            .encode()
            .expect("dark fits")
            .len(),
        65536
    );
    assert_eq!(
        large.with_color_scheme(ColorSchemeChoice::Light).encode(),
        Err(nekooffice_storage::settings::SettingsEncodeError::TooLarge)
    );

    let before = confirmed(large.clone(), Some(baseline(7)));
    let mut queue = SettingsQueue::new(epoch(), before);
    let first = start(&mut queue, ColorSchemeChoice::Dark);
    assert_select_err(
        &mut queue,
        ColorSchemeChoice::Light,
        SettingsQueueError::EncodeError,
    );
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Light));
    assert_eq!(queue.confirmed().document, large);
    assert_eq!(
        queue.confirmed().baseline,
        SettingsWriteBaseline::Existing(baseline(7))
    );
    assert_eq!(queue.in_flight_generation(), Some(first.generation));
    assert_eq!(queue.failed_generation(), None);
    assert!(!queue.is_reconciling());

    assert_eq!(
        queue.complete_saved(
            first.generation,
            epoch(),
            first.document.clone(),
            baseline(8)
        ),
        SettingsCompletion::Saved
    );
    assert_eq!(queue.next_plan(), None);
    assert_eq!(
        queue.confirmed().document.color_scheme(),
        ColorSchemeChoice::Dark
    );
    assert_eq!(
        queue.confirmed().baseline,
        SettingsWriteBaseline::Existing(baseline(8))
    );
    assert_eq!(queue.failed_generation(), None);
    assert_eq!(queue.in_flight_generation(), None);

    let next = start(&mut queue, ColorSchemeChoice::Dark);
    assert_eq!(next.document.color_scheme(), ColorSchemeChoice::Dark);
    assert_eq!(next.generation.get(), first.generation.get() + 1);
}

#[test]
fn no_in_flight_encode_failure_overrides_old_pending_and_preserves_failed_state() {
    let large = large_document(65536 - 61).with_color_scheme(ColorSchemeChoice::Dark);
    let old_baseline = baseline(7);
    let mut queue = queue_with_existing(large.clone(), old_baseline.clone());
    let first = start(&mut queue, ColorSchemeChoice::Dark);
    assert_queued(&mut queue, ColorSchemeChoice::Light);
    assert_refused_failed(&mut queue, first.generation);
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Light));

    // No in-flight/reconcile: EncodeError must replace the older valid pending.
    assert_select_err(
        &mut queue,
        ColorSchemeChoice::System,
        SettingsQueueError::EncodeError,
    );
    assert_confirmed_existing(&queue, &large, &old_baseline);
    assert_retry_blocked(
        &mut queue,
        ColorSchemeChoice::System,
        Some(first.generation),
    );

    let next = start(&mut queue, ColorSchemeChoice::Light);
    assert_eq!(next.document.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(next.generation.get(), first.generation.get() + 1);
    assert_eq!(
        next.request.baseline,
        SettingsWriteBaseline::Existing(old_baseline)
    );
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Light));
    assert_eq!(queue.failed_generation(), None);
    assert_eq!(queue.in_flight_generation(), Some(next.generation));
}

#[test]
fn no_in_flight_generation_exhaustion_keeps_latest_choice_and_failure() {
    let stable = SettingsDocument::default().with_color_scheme(ColorSchemeChoice::Light);
    let old_baseline = baseline(3);
    let mut queue = SettingsQueue::with_generation_seed(
        epoch(),
        confirmed(stable.clone(), Some(old_baseline.clone())),
        u64::MAX - 1,
    );
    let first = start(&mut queue, ColorSchemeChoice::Dark);
    assert_eq!(first.generation.get(), u64::MAX);
    assert_queued(&mut queue, ColorSchemeChoice::System);
    assert_refused_failed(&mut queue, first.generation);
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::System));
    assert_select_err(
        &mut queue,
        ColorSchemeChoice::Dark,
        SettingsQueueError::GenerationExhausted,
    );
    assert_confirmed_existing(&queue, &stable, &old_baseline);
    assert_retry_blocked(&mut queue, ColorSchemeChoice::Dark, Some(first.generation));
}

#[test]
fn reconcile_encode_failure_overrides_pending_and_never_falls_back() {
    let large = large_document(65536 - 61).with_color_scheme(ColorSchemeChoice::Dark);
    let old_baseline = baseline(6);
    let mut candidate = queue_with_existing(large.clone(), old_baseline.clone());
    let plan = start(&mut candidate, ColorSchemeChoice::Dark);
    assert_queued(&mut candidate, ColorSchemeChoice::Light);
    assert!(candidate.begin_unknown_reconcile(plan.generation, epoch()));
    assert_select_err(
        &mut candidate,
        ColorSchemeChoice::System,
        SettingsQueueError::EncodeError,
    );
    assert_confirmed_existing(&candidate, &large, &old_baseline);
    assert_retry_blocked(&mut candidate, ColorSchemeChoice::System, None);
    assert!(candidate.is_reconciling());
    let candidate_baseline = baseline(8);
    assert_eq!(
        candidate.complete_reconciled_candidate(
            plan.generation,
            epoch(),
            plan.document.clone(),
            candidate_baseline.clone()
        ),
        SettingsCompletion::Saved
    );
    assert!(!candidate.is_reconciling());
    assert_eq!(candidate.confirmed().document, plan.document);
    assert_eq!(
        candidate.confirmed().baseline,
        SettingsWriteBaseline::Existing(candidate_baseline.clone())
    );
    assert_retry_blocked(&mut candidate, ColorSchemeChoice::System, None);
    let next = start(&mut candidate, ColorSchemeChoice::Light);
    assert_eq!(next.document.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(next.generation.get(), plan.generation.get() + 1);
    assert_eq!(
        next.request.baseline,
        SettingsWriteBaseline::Existing(candidate_baseline)
    );
    assert_eq!(candidate.desired(), Some(ColorSchemeChoice::Light));
    assert_eq!(candidate.failed_generation(), None);

    let mut old = queue_with_existing(large.clone(), old_baseline.clone());
    let plan = start(&mut old, ColorSchemeChoice::Dark);
    assert_queued(&mut old, ColorSchemeChoice::Light);
    assert!(old.begin_unknown_reconcile(plan.generation, epoch()));
    assert_select_err(
        &mut old,
        ColorSchemeChoice::System,
        SettingsQueueError::EncodeError,
    );
    assert_eq!(
        old.complete_reconciled_old(plan.generation, epoch()),
        SettingsCompletion::Failed
    );
    assert_confirmed_existing(&old, &large, &old_baseline);
    assert_retry_blocked(&mut old, ColorSchemeChoice::System, Some(plan.generation));
}

#[test]
fn refresh_after_changed_encode_failure_keeps_trusted_state_and_latest_pending() {
    let large = large_document(65536 - 61).with_color_scheme(ColorSchemeChoice::Dark);
    let old_baseline = baseline(7);
    let mut queue = queue_with_existing(large.clone(), old_baseline.clone());
    let first = start(&mut queue, ColorSchemeChoice::Dark);
    assert_queued(&mut queue, ColorSchemeChoice::Light);
    assert_changed_failed(&mut queue, first.generation);
    assert!(queue.is_baseline_untrusted());
    assert_select_err(
        &mut queue,
        ColorSchemeChoice::System,
        SettingsQueueError::BaselineStale,
    );
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::System));
    let new_baseline = SettingsWriteBaseline::Existing(baseline(9));
    assert_eq!(
        queue.refresh_after_changed(
            first.generation,
            epoch(),
            large.clone(),
            new_baseline.clone()
        ),
        Err(SettingsQueueError::EncodeError)
    );
    assert!(!queue.is_baseline_untrusted());
    assert_eq!(queue.failed_generation(), None);
    assert_eq!(queue.confirmed().document, large);
    assert_eq!(queue.confirmed().baseline, new_baseline.clone());
    assert_retry_blocked(&mut queue, ColorSchemeChoice::System, None);

    let next = start(&mut queue, ColorSchemeChoice::Light);
    assert_eq!(next.document.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(next.generation.get(), first.generation.get() + 1);
    assert_eq!(next.request.baseline, new_baseline.clone());
    let saved_baseline = baseline(10);
    assert_eq!(
        queue.complete_saved(
            next.generation,
            epoch(),
            next.document.clone(),
            saved_baseline.clone()
        ),
        SettingsCompletion::Saved
    );
    assert_eq!(queue.confirmed().document, next.document);
    assert_eq!(
        queue.confirmed().baseline,
        SettingsWriteBaseline::Existing(saved_baseline)
    );
    assert_eq!(queue.desired(), Some(ColorSchemeChoice::Light));
    assert_eq!(queue.next_plan(), None);

    let mut exhausted = SettingsQueue::with_generation_seed(
        epoch(),
        confirmed(large.clone(), Some(old_baseline.clone())),
        u64::MAX - 1,
    );
    let plan = start(&mut exhausted, ColorSchemeChoice::Dark);
    assert_queued(&mut exhausted, ColorSchemeChoice::Light);
    assert_changed_failed(&mut exhausted, plan.generation);
    assert_eq!(
        exhausted.refresh_after_changed(
            plan.generation,
            epoch(),
            large.clone(),
            new_baseline.clone()
        ),
        Err(SettingsQueueError::GenerationExhausted)
    );
    assert!(!exhausted.is_baseline_untrusted());
    assert_eq!(exhausted.failed_generation(), None);
    assert_eq!(exhausted.confirmed().document, large);
    assert_eq!(exhausted.confirmed().baseline, new_baseline);
    assert_retry_blocked(&mut exhausted, ColorSchemeChoice::Light, None);
}
