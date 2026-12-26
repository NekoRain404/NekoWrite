//! Canonical product identity consumed by the real Linux host entry.

pub const CANONICAL_APP_ID: &str = "dev.nekooffice.app";

#[cfg(target_os = "linux")]
pub fn bootstrap_host_config() -> nekooffice_platform::host::HostConfig {
    nekooffice_platform::host::HostConfig {
        app_id: CANONICAL_APP_ID.to_owned(),
        title: "NekoOffice — NKO-100 bootstrap".to_owned(),
        size: (960, 640),
    }
}

#[cfg(target_os = "linux")]
/// Derive the package prefix lexically from `<prefix>/bin/nekooffice` without
/// touching the filesystem; symlink and openat2 policy stays in the adapter.
pub(crate) fn package_root_from_exe(exe: &std::path::Path) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    if !exe.is_absolute() {
        return None;
    }
    let bytes = exe.as_os_str().as_bytes();
    if bytes
        .split(|byte| *byte == b'/')
        .any(|segment| segment == b"." || segment == b"..")
    {
        return None;
    }
    let bin = exe.parent()?;
    let root = bin.parent()?;
    if root.as_os_str().is_empty() || root == std::path::Path::new("/") {
        return None;
    }
    Some(root.to_path_buf())
}

/// Read the process environment once at the composition boundary, inject the
/// read-only Linux probe and the already-parsed invocation, and build the
/// single NSH app root.
#[cfg(target_os = "linux")]
pub fn bootstrap_app_root(
    args: Vec<std::ffi::OsString>,
    cwd: Option<std::path::PathBuf>,
) -> nsh_core::element::Root {
    let environment = nekooffice_migration::StartupEnvironment {
        xdg_data_home: std::env::var_os(nekooffice_migration::XDG_DATA_HOME_ENV),
        home: std::env::var_os(nekooffice_migration::HOME_ENV),
    };
    let plan = nekooffice_migration::plan_from_environment(environment);
    let probe: std::sync::Arc<dyn nekooffice_migration::RootProbe + Send + Sync> =
        std::sync::Arc::new(nekooffice_platform::startup_probe::LinuxRootProbe);
    let pending = crate::startup_migration::pending_open::parse_invocation(&args, cwd.as_deref());
    let fresh_root: std::sync::Arc<dyn nekooffice_migration::fresh_root::FreshRootPort> =
        std::sync::Arc::new(nekooffice_platform::LinuxFreshRootPort::new());
    let root_inventory: std::sync::Arc<dyn nekooffice_migration::RootInventoryPort> =
        std::sync::Arc::new(nekooffice_platform::LinuxRootInventoryPort::new());
    let marker_slot: std::sync::Arc<dyn nekooffice_migration::MarkerSlotPort> =
        std::sync::Arc::new(nekooffice_platform::LinuxMarkerSlotPort::new());
    let selected_file: std::sync::Arc<dyn nekooffice_platform::SelectedFilePort> =
        std::sync::Arc::new(nekooffice_platform::LinuxSelectedFilePort::new());
    let existing_file: std::sync::Arc<dyn nekooffice_platform::ExistingFileCheckPort> =
        std::sync::Arc::new(nekooffice_platform::LinuxExistingFilePort::new());
    let existing_file_replace: std::sync::Arc<
        dyn nekooffice_platform::existing_file_replace::ExistingFileReplacePort,
    > = std::sync::Arc::new(nekooffice_platform::LinuxExistingFileReplacePort::new());
    let selected_file_read: std::sync::Arc<dyn nekooffice_platform::SelectedFileReadPort> =
        std::sync::Arc::new(nekooffice_platform::LinuxSelectedFileReadPort::new());
    let verified_root: std::sync::Arc<dyn nekooffice_platform::VerifiedRootPort> =
        std::sync::Arc::new(nekooffice_platform::LinuxVerifiedRootPort::new());
    let tex_project: std::sync::Arc<dyn nekooffice_platform::tex_project::TexProjectPort> =
        std::sync::Arc::new(nekooffice_platform::LinuxTexProjectPort::new());
    let package_root = std::env::current_exe()
        .ok()
        .and_then(|exe| package_root_from_exe(&exe));
    let engine_plan = crate::engine_startup::production_plan(package_root)
        .expect("static engine startup profile must validate");
    crate::startup_migration::app_root(
        crate::AppProps::with_pending_open(plan, probe, pending)
            .with_fresh_root_port(fresh_root)
            .with_root_inventory_port(root_inventory)
            .with_marker_slot(marker_slot)
            .with_selected_file_port(selected_file)
            .with_existing_file_port(existing_file)
            .with_existing_file_replace_port(existing_file_replace)
            .with_selected_file_read_port(selected_file_read)
            .with_verified_root_port(verified_root)
            .with_tex_project_port(tex_project)
            .with_engine_startup(std::sync::Arc::new(engine_plan))
            .with_system_appearance_port(std::sync::Arc::new(
                nekooffice_platform::LinuxSystemAppearancePort::new(),
            )),
    )
}
