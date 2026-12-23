use nekooffice_migration::fresh_root::{
    FreshRootBinding, FreshRootDirectoryObservation, FreshRootEntries, FreshRootEntry,
    FreshRootGuardState, FreshRootObservation, FreshRootObservationBinding, FreshRootRecordFile,
    FreshRootRecordObservation, ROOT_RECORD_LEAF, ROOT_RECORD_SCHEMA_VERSION, RootRecord,
};
use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::{
    CandidateOutcome, CandidateStatus, StartupEnvironment, plan_from_environment,
};
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
pub const TEST_BASE: &str = "/fixture-root/nko129-private";
pub const TEST_TEXT_VERSION: &str = "fresh-root-confirmation-v1";
pub fn preflight_for(base: &str) -> Preflight {
    let plan = plan_from_environment(StartupEnvironment {
        xdg_data_home: Some(OsString::from(base)),
        home: None,
    });
    Preflight::from_plan(&plan).expect("valid preflight fixture")
}
pub fn all_absent(preflight: &Preflight) -> Vec<CandidateOutcome> {
    preflight
        .targets()
        .into_iter()
        .map(|target| CandidateOutcome {
            id: target.id,
            status: CandidateStatus::Absent,
        })
        .collect()
}
pub fn binding_for(base: &str, generation: u64, text_version: &str) -> FreshRootBinding {
    let preflight = preflight_for(base);
    FreshRootBinding::from_checked_absent(
        &preflight,
        &all_absent(&preflight),
        generation,
        ROOT_RECORD_SCHEMA_VERSION,
        text_version,
    )
    .expect("valid binding fixture")
}
pub fn binding() -> FreshRootBinding {
    binding_for(TEST_BASE, 1, TEST_TEXT_VERSION)
}
pub fn observation_binding_for(base: &str) -> FreshRootObservationBinding {
    FreshRootObservationBinding::from_preflight(&preflight_for(base)).expect("position binding")
}
pub fn observation_binding() -> FreshRootObservationBinding {
    observation_binding_for(TEST_BASE)
}
pub fn record_bytes_for(target: &[u8]) -> Vec<u8> {
    RootRecord::fresh_empty(target)
        .expect("valid record target")
        .encode()
}
pub fn record_bytes(binding: &FreshRootBinding) -> Vec<u8> {
    record_bytes_for(binding.target_raw().as_bytes())
}
pub fn record_observation(binding: &FreshRootBinding) -> FreshRootRecordObservation {
    let file = FreshRootRecordFile::new(true, record_bytes(binding)).expect("bounded");
    FreshRootRecordObservation::Present(file)
}
pub fn entries_record_only() -> FreshRootEntries {
    FreshRootEntries::One(FreshRootEntry::new(ROOT_RECORD_LEAF).expect("record entry"))
}
pub fn directory_observation() -> FreshRootDirectoryObservation {
    FreshRootDirectoryObservation::new(17, 23, 1000, 0o040700, true, true, true)
}
pub fn observation(
    entries: FreshRootEntries,
    record: FreshRootRecordObservation,
    guards: [FreshRootGuardState; 2],
    directory: FreshRootDirectoryObservation,
    base_sync_confirmed: bool,
    commit_confirmed: bool,
) -> FreshRootObservation {
    FreshRootObservation::new(
        entries,
        record,
        guards,
        directory,
        base_sync_confirmed,
        commit_confirmed,
    )
}
pub fn observation_for_raw(
    target: &[u8],
    base_sync_confirmed: bool,
    commit_confirmed: bool,
) -> FreshRootObservation {
    let file = FreshRootRecordFile::new(true, record_bytes_for(target)).expect("bounded");
    observation(
        entries_record_only(),
        FreshRootRecordObservation::Present(file),
        [FreshRootGuardState::Absent; 2],
        directory_observation(),
        base_sync_confirmed,
        commit_confirmed,
    )
}
pub fn valid_observation(
    binding: &FreshRootBinding,
    base_sync_confirmed: bool,
    commit_confirmed: bool,
) -> FreshRootObservation {
    observation_for_raw(
        binding.target_raw().as_bytes(),
        base_sync_confirmed,
        commit_confirmed,
    )
}
pub fn created_observation(binding: &FreshRootBinding) -> FreshRootObservation {
    valid_observation(binding, true, true)
}
