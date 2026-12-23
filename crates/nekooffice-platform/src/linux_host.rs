//! Linux native host adapter seam: the only module in the crate that owns the
//! Linux native host backend startup and its backend option type.
//!
//! The crate does not re-export the backend's option type or toolkit types:
//!
//! ```compile_fail
//! let _ = nekooffice_platform::AppOptions::default();
//! ```
//!
//! ```compile_fail
//! let _ = nekooffice_platform::gtk4::glib::ExitCode::SUCCESS;
//! ```
//!
//! ```compile_fail
//! let _ = nekooffice_platform::glib::ExitCode::SUCCESS;
//! ```
//!
//! ```compile_fail
//! let _ = nekooffice_platform::linux_host::AppOptions::default();
//! ```

use std::process::ExitCode;

use nsh_core::element::Root;
use nsh_platform_linux::{AppOptions, AppSource, CacheOptions, run_app};

use crate::host::HostConfig;
use crate::startup_storage::new_startup_storage;

/// Runs the application root in the Linux native host until its window closes.
///
/// `config.app_id` is the single source of the application id: it is written to
/// the root and to the backend options. Other root settings are kept as given.
/// Backend options, toolkit types and the backend exit code never leave this
/// module; the caller only sees [`HostConfig`], `nsh_core::element::Root` and
/// [`std::process::ExitCode`].
pub fn run(config: HostConfig, root: Root) -> ExitCode {
    let (root, options) = prepare(config, root);
    exit_code(run_app(AppSource::Rust(root), options))
}

fn prepare(config: HostConfig, root: Root) -> (Root, AppOptions) {
    let root = root.app_id(config.app_id.clone());
    let options = AppOptions {
        app_id: config.app_id,
        title: config.title,
        size: normalize_size(config.size),
        cache: CacheOptions::off(),
        storage: Some(new_startup_storage()),
        ..AppOptions::default()
    };
    (root, options)
}

fn normalize_size(size: (u32, u32)) -> (i32, i32) {
    let axis = |value: u32| i32::try_from(value).unwrap_or(i32::MAX).max(1);
    (axis(size.0), axis(size.1))
}

fn exit_code(code: nsh_platform_linux::gtk4::glib::ExitCode) -> ExitCode {
    code.into()
}

#[cfg(test)]
mod tests {
    use super::{HostConfig, exit_code, normalize_size, prepare, run};
    use nsh_core::element::Root;
    use nsh_core::prelude::*;

    #[component]
    fn TestRoot() -> impl IntoElement {
        view()
    }

    fn test_config() -> HostConfig {
        HostConfig {
            app_id: "dev.nekooffice.bootstrap".to_owned(),
            title: "NekoOffice — NKO-100 bootstrap".to_owned(),
            size: (960, 640),
        }
    }

    #[test]
    fn prepare_maps_config_and_keeps_remaining_options() {
        let config = test_config();
        let (_root, options) = prepare(config, Root::of::<TestRoot>());
        assert_eq!(options.app_id, "dev.nekooffice.bootstrap");
        assert_eq!(options.title, "NekoOffice — NKO-100 bootstrap");
        assert_eq!(options.size, (960, 640));
        assert!(options.data_dir.is_none());
        assert!(!options.notifications);
        assert!(!options.login_item);
        assert!(!options.single_instance);
        assert!(!options.background);
        assert!(!options.trace);
        assert!(!options.fps);
        assert!(options.schemes.is_empty());
        assert!(options.file_types.is_empty());
    }

    #[test]
    fn prepare_installs_ephemeral_storage_and_disables_cache() {
        let config = test_config();
        let (_root, options) = prepare(config, Root::of::<TestRoot>());
        assert!(options.storage.is_some());
        assert_eq!(options.cache, nsh_platform_linux::CacheOptions::off());
    }

    #[test]
    fn prepare_allocates_fresh_storage_for_each_launch() {
        let (_, first) = prepare(test_config(), Root::of::<TestRoot>());
        let (_, second) = prepare(test_config(), Root::of::<TestRoot>());
        let first_storage = first.storage.as_ref().expect("first storage");
        let second_storage = second.storage.as_ref().expect("second storage");

        first_storage
            .write(nsh_core::storage::StorageChange::Set(
                "key".to_owned(),
                "value".to_owned(),
            ))
            .unwrap();

        assert_eq!(first_storage.load().unwrap()["key"], "value");
        assert!(second_storage.load().unwrap().is_empty());
    }

    #[test]
    fn size_zero_and_u32_max_are_clamped_to_positive_i32() {
        assert_eq!(normalize_size((960, 640)), (960, 640));
        assert_eq!(normalize_size((0, 0)), (1, 1));
        assert_eq!(normalize_size((u32::MAX, 70_000)), (i32::MAX, 70_000));
    }

    #[test]
    fn prepare_overwrites_stale_root_app_id_from_config() {
        let stale = Root::of::<TestRoot>().app_id("stale.app.id");
        assert_eq!(stale.app_id_ref(), Some("stale.app.id"));
        let (root, _) = prepare(test_config(), stale);
        assert_eq!(root.app_id_ref(), Some("dev.nekooffice.bootstrap"));

        let fresh = Root::of::<TestRoot>();
        assert_eq!(fresh.app_id_ref(), None);
        let (fresh, _) = prepare(test_config(), fresh);
        assert_eq!(fresh.app_id_ref(), Some("dev.nekooffice.bootstrap"));
    }

    #[test]
    fn run_signature_is_config_and_root_to_std_exit_code() {
        let _signature: fn(HostConfig, Root) -> std::process::ExitCode = run;
    }

    #[test]
    fn exit_code_conversion_preserves_code_7_and_success_failure() {
        use nsh_platform_linux::gtk4::glib::ExitCode as GlibExitCode;
        assert_eq!(
            exit_code(GlibExitCode::SUCCESS),
            std::process::ExitCode::SUCCESS
        );
        assert_eq!(
            exit_code(GlibExitCode::FAILURE),
            std::process::ExitCode::from(1u8)
        );
        assert_eq!(
            exit_code(GlibExitCode::new(7)),
            std::process::ExitCode::from(7u8)
        );
        assert_ne!(
            exit_code(GlibExitCode::new(7)),
            std::process::ExitCode::from(8u8)
        );
    }

    #[test]
    fn compile_fail_paths_are_valid_when_reached_directly() {
        // One valid direct-dependency expression per compile_fail doctest. The
        // doctests use these expressions through the crate root; they compile
        // here via the direct dependency, so those doctests can only fail
        // because the crate does not re-export them.
        use nsh_platform_linux::AppOptions;
        use nsh_platform_linux::gtk4::glib;

        // nekooffice_platform::AppOptions
        let _ = nsh_platform_linux::AppOptions::default();
        // nekooffice_platform::gtk4::glib::ExitCode
        let _ = nsh_platform_linux::gtk4::glib::ExitCode::SUCCESS;
        // nekooffice_platform::glib::ExitCode
        let _ = glib::ExitCode::SUCCESS;
        // nekooffice_platform::linux_host::AppOptions
        let _ = AppOptions::default();
    }
}
