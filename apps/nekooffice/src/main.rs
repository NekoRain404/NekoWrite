//! Runs the NekoOffice product bootstrap on the Linux GTK4 NSH backend.

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    env_logger::init();
    let config = nekooffice_app::identity::bootstrap_host_config();
    // The composition boundary reads argv and cwd once and injects them; the
    // UI and parser never read process globals. Argument contents are never
    // logged.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let cwd = std::env::current_dir().ok();
    let root = nekooffice_app::identity::bootstrap_app_root(args, cwd);
    nekooffice_platform::linux_host::run(config, root)
}

#[cfg(not(target_os = "linux"))]
fn main() {
    compile_error!("The NekoOffice product bootstrap targets Linux (GTK4) only.");
}
