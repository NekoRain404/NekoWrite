#![cfg(target_os = "linux")]

use nekooffice_app::identity::bootstrap_host_config;

#[test]
fn bootstrap_host_config_uses_canonical_app_id_and_keeps_bootstrap_surface() {
    let config = bootstrap_host_config();
    assert_eq!(config.app_id, "dev.nekooffice.app");
    assert_ne!(config.app_id, "dev.nekooffice.bootstrap");
    assert_eq!(config.title, "NekoOffice — NKO-100 bootstrap");
    assert_eq!(config.size, (960, 640));
}
