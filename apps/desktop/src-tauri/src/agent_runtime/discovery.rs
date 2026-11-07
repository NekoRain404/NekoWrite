//! ACP presets and read-only discovery of their launch dependencies.
//!
//! The closed catalog is always returned, including presets that are not currently installed. A
//! PATH can contain arbitrary executables, so the scan only checks known launch dependencies and
//! never executes them; adding a preset remains an explicit registry action.
//!
//! The search is platform-shaped: Linux and macOS use the executable bit, Windows uses the same
//! PATHEXT extension list `CreateProcess` does, and the fixed directory list follows each
//! platform's conventions. No branch runs a candidate — discovery is still a file check.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::path::{Path, PathBuf};

use super::adapters::opencode;

#[derive(Debug, Clone, Copy)]
struct KnownAgent {
    id: &'static str,
    display_name: &'static str,
    launcher: &'static str,
    required_commands: &'static [&'static str],
    adapter_id: &'static str,
    args: &'static [&'static str],
}

const KNOWN_AGENTS: &[KnownAgent] = &[
    KnownAgent {
        id: opencode::AGENT_ID,
        display_name: opencode::DISPLAY_NAME,
        launcher: "opencode",
        required_commands: &["opencode"],
        adapter_id: opencode::ADAPTER_ID,
        args: &opencode::LAUNCH_ARGS,
    },
    KnownAgent {
        id: "claude-acp",
        display_name: "Claude Code ACP",
        launcher: "npx",
        required_commands: &["npx", "claude"],
        adapter_id: "generic-acp",
        args: &["--yes", "@agentclientprotocol/claude-agent-acp"],
    },
    KnownAgent {
        id: "codex-acp",
        display_name: "Codex ACP",
        launcher: "npx",
        required_commands: &["npx"],
        adapter_id: "generic-acp",
        args: &["--yes", "@agentclientprotocol/codex-acp"],
    },
    KnownAgent {
        id: "gemini",
        display_name: "Gemini CLI",
        launcher: "gemini",
        required_commands: &["gemini"],
        adapter_id: "generic-acp",
        args: &["--experimental-acp"],
    },
    KnownAgent {
        id: "qwen",
        display_name: "Qwen Code",
        launcher: "qwen",
        required_commands: &["qwen"],
        adapter_id: "generic-acp",
        args: &["acp"],
    },
    KnownAgent {
        id: "cursor-agent",
        display_name: "Cursor Agent ACP",
        launcher: "cursor-agent",
        required_commands: &["cursor-agent"],
        adapter_id: "generic-acp",
        args: &["--acp"],
    },
    KnownAgent {
        id: "qwen-code",
        display_name: "Qwen Code (npx)",
        launcher: "npx",
        required_commands: &["npx"],
        adapter_id: "generic-acp",
        args: &[
            "--yes",
            "@qwen-code/qwen-code",
            "--acp",
            "--experimental-skills",
        ],
    },
    KnownAgent {
        id: "grok-build",
        display_name: "Grok Build",
        launcher: "npx",
        required_commands: &["npx"],
        adapter_id: "generic-acp",
        args: &["--yes", "@xai-official/grok", "agent", "stdio"],
    },
    KnownAgent {
        id: "github-copilot-cli",
        display_name: "GitHub Copilot",
        launcher: "npx",
        required_commands: &["npx"],
        adapter_id: "generic-acp",
        args: &["--yes", "@github/copilot", "--acp"],
    },
    KnownAgent {
        id: "cline",
        display_name: "Cline",
        launcher: "npx",
        required_commands: &["npx"],
        adapter_id: "generic-acp",
        args: &["--yes", "cline", "--acp"],
    },
    KnownAgent {
        id: "auggie",
        display_name: "Auggie CLI",
        launcher: "npx",
        required_commands: &["npx"],
        adapter_id: "generic-acp",
        args: &["--yes", "@augmentcode/auggie", "--acp"],
    },
    KnownAgent {
        id: "kimi",
        display_name: "Kimi CLI",
        launcher: "kimi",
        required_commands: &["kimi"],
        adapter_id: "generic-acp",
        args: &["acp"],
    },
    KnownAgent {
        id: "goose",
        display_name: "goose",
        launcher: "goose",
        required_commands: &["goose"],
        adapter_id: "generic-acp",
        args: &["acp"],
    },
    KnownAgent {
        id: "amp-acp",
        display_name: "Amp",
        launcher: "amp-acp",
        required_commands: &["amp-acp"],
        adapter_id: "generic-acp",
        args: &[],
    },
    KnownAgent {
        id: "mistral-vibe",
        display_name: "Mistral Vibe",
        launcher: "vibe-acp",
        required_commands: &["vibe-acp"],
        adapter_id: "generic-acp",
        args: &[],
    },
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryCandidate {
    pub agent_id: String,
    pub display_name: String,
    pub command: String,
    pub program: String,
    pub args: Vec<String>,
    pub available: bool,
    pub adapter_id: String,
}

pub fn discover_known_agents(path_var: Option<&str>) -> Vec<DiscoveryCandidate> {
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    discover_in_dirs(&linux_search_dirs(path_var, home))
}

/// The ordered search directories this build uses.
///
/// Kept under the name `registration::launch` already calls, which is why the
/// name says Linux while the body is the platform's own: PATH first, in the
/// shell's order, then the fixed and per-user locations a desktop launcher's
/// reduced environment tends to omit. Linux keeps the list it always had;
/// macOS adds Homebrew's Apple-silicon prefix, and Windows supplies its own
/// locations because none of the POSIX ones exist there.
pub(crate) fn linux_search_dirs(path_var: Option<&str>, home: Option<PathBuf>) -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        linux_dirs(path_var, home)
    }
    #[cfg(target_os = "macos")]
    {
        macos_dirs(path_var, home)
    }
    #[cfg(target_os = "windows")]
    {
        windows_dirs(path_var, home)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (path_var, home);
        Vec::new()
    }
}

/// PATH and the fixed locations, deduplicated in the order they were offered.
///
/// A path that cannot be represented in this platform's PATH syntax is dropped
/// rather than joined: `env::join_paths` is also what `registration::launch`
/// calls on the result, so an entry that would make that call panic is not one
/// this list may contain.
fn collect_dirs(
    path_var: Option<&str>,
    additions: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let mut search_dirs = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |dir: PathBuf| {
        if dir.is_absolute() && env::join_paths([&dir]).is_ok() && seen.insert(dir.clone()) {
            search_dirs.push(dir);
        }
    };
    if let Some(path) = path_var {
        for dir in env::split_paths(path) {
            if !dir.as_os_str().is_empty() {
                add(dir);
            }
        }
    }
    for dir in additions {
        if !dir.as_os_str().is_empty() {
            add(dir);
        }
    }
    search_dirs
}

#[cfg(target_os = "linux")]
fn linux_dirs(path_var: Option<&str>, home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut additions = Vec::new();
    // GUI launchers often receive a reduced PATH. Include the standard per-user Linux bin
    // locations so discovery behaves the same from a desktop file and from a shell.
    if let Some(home) = home {
        for relative in [
            ".local/bin",
            ".local/share/pnpm",
            ".npm-global/bin",
            ".cargo/bin",
            ".bun/bin",
        ] {
            additions.push(home.join(relative));
        }
    }
    additions.push(PathBuf::from("/snap/bin"));
    for dir in ["/usr/local/bin", "/usr/bin", "/bin"] {
        additions.push(PathBuf::from(dir));
    }
    collect_dirs(path_var, additions)
}

#[cfg(target_os = "macos")]
fn macos_dirs(path_var: Option<&str>, home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut additions = Vec::new();
    if let Some(home) = home {
        for relative in [
            ".local/bin",
            ".local/share/pnpm",
            ".npm-global/bin",
            ".cargo/bin",
            ".bun/bin",
        ] {
            additions.push(home.join(relative));
        }
    }
    // Apple silicon installs Homebrew under /opt/homebrew, which a GUI launch
    // does not inherit from the shell's PATH. Intel Homebrew and MacPorts keep
    // their historical prefixes below it.
    for dir in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/opt/local/bin",
    ] {
        additions.push(PathBuf::from(dir));
    }
    collect_dirs(path_var, additions)
}

#[cfg(target_os = "windows")]
fn windows_dirs(path_var: Option<&str>, home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut additions = Vec::new();
    // Windows has no ~/.local/bin convention; the package managers this app
    // discovers put their shims under these per-user directories instead.
    if let Some(app_data) = env::var_os("APPDATA") {
        additions.push(PathBuf::from(app_data).join("npm"));
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        additions.push(PathBuf::from(local).join("pnpm"));
    }
    if let Some(home) = home.or_else(|| env::var_os("USERPROFILE").map(PathBuf::from)) {
        additions.push(home.join(".cargo").join("bin"));
        additions.push(home.join(".bun").join("bin"));
    }
    collect_dirs(path_var, additions)
}

fn discover_in_dirs(search_dirs: &[PathBuf]) -> Vec<DiscoveryCandidate> {
    KNOWN_AGENTS
        .iter()
        .map(|known| {
            let commands: BTreeMap<_, _> = known
                .required_commands
                .iter()
                .filter_map(|command| {
                    find_program(&search_dirs, command).map(|path| (*command, path))
                })
                .collect();
            let available = commands.len() == known.required_commands.len();
            let program = commands
                .get(known.launcher)
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            DiscoveryCandidate {
                agent_id: known.id.to_string(),
                display_name: known.display_name.to_string(),
                command: known.launcher.to_string(),
                program,
                args: known.args.iter().map(|arg| (*arg).to_string()).collect(),
                available,
                adapter_id: known.adapter_id.to_string(),
            }
        })
        .collect()
}

pub(crate) fn find_program(search_dirs: &[PathBuf], command: &str) -> Option<PathBuf> {
    search_dirs
        .iter()
        .find_map(|directory| locate_program(directory, command))
}

#[cfg(not(windows))]
fn locate_program(directory: &Path, command: &str) -> Option<PathBuf> {
    let path = directory.join(command);
    is_executable(&path).then_some(path)
}

/// Windows resolves an extension at launch time; discovery has to do the same.
///
/// The command names (`npx`, `opencode`, …) carry no extension, and `npx` on
/// Windows is `npx.cmd`. Answering with the extension-less path would fail
/// `CreateProcess`, so each PATHEXT suffix is tried and the existing file is
/// what `DiscoveryCandidate::program` receives.
#[cfg(windows)]
fn locate_program(directory: &Path, command: &str) -> Option<PathBuf> {
    let direct = directory.join(command);
    if is_executable(&direct) {
        return Some(direct);
    }
    if Path::new(command).extension().is_some() {
        return None;
    }
    pathext().into_iter().find_map(|extension| {
        let candidate = directory.join(format!("{command}{extension}"));
        is_executable(&candidate).then_some(candidate)
    })
}

/// PATHEXT's entries, with a leading dot and de-duplicated.
///
/// The variable is read rather than hard-coded because a Windows install may
/// have added an interpreter this app should accept; the default is the list
/// `cmd.exe` uses when the variable is absent.
#[cfg(windows)]
fn pathext() -> Vec<String> {
    let raw = env::var_os("PATHEXT").unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into());
    let mut seen = BTreeSet::new();
    raw.to_string_lossy()
        .split(';')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| entry.trim_start_matches('.').to_ascii_lowercase())
        .filter(|entry| seen.insert(entry.clone()))
        .map(|entry| format!(".{entry}"))
        .collect()
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    // Windows has no executable bit. `CreateProcess` decides by extension
    // against PATHEXT, so the same list decides here; a regular file whose
    // extension is not on it is not launchable by name.
    #[cfg(windows)]
    {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                pathext().iter().any(|known| {
                    known
                        .trim_start_matches('.')
                        .eq_ignore_ascii_case(extension)
                })
            })
    }
    #[cfg(not(any(unix, windows)))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::discover_in_dirs;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn search_path_preserves_shell_precedence_and_appends_gui_locations() {
        let dirs = super::linux_search_dirs(
            Some("/z/bin:/a/bin:/z/bin"),
            Some(PathBuf::from("/home/test")),
        );
        assert_eq!(
            &dirs[..2],
            &[PathBuf::from("/z/bin"), PathBuf::from("/a/bin")]
        );
        assert!(dirs.contains(&PathBuf::from("/home/test/.local/bin")));
        assert_eq!(
            dirs.iter()
                .filter(|dir| **dir == PathBuf::from("/z/bin"))
                .count(),
            1
        );
        let invalid_home = super::linux_search_dirs(None, Some(PathBuf::from("/home/a:b")));
        assert!(std::env::join_paths(invalid_home).is_ok());
    }

    #[test]
    fn finds_only_known_executables_and_deduplicates_path() {
        let root = std::env::temp_dir().join(format!("nekowite-discovery-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("mkdir");
        for command in ["codex", "npx"] {
            let program = root.join(command);
            fs::write(&program, "#!/bin/sh\n").expect("write");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut permissions = fs::metadata(&program).expect("metadata").permissions();
                permissions.set_mode(0o755);
                fs::set_permissions(&program, permissions).expect("chmod");
            }
        }
        let found = discover_in_dirs(&[root.clone()]);
        let codex_matches: Vec<_> = found
            .iter()
            .filter(|candidate| candidate.agent_id == "codex-acp")
            .collect();
        assert_eq!(codex_matches.len(), 1);
        assert!(codex_matches[0].available);
        assert_eq!(
            codex_matches[0].args,
            ["--yes", "@agentclientprotocol/codex-acp"]
        );
        assert!(found
            .iter()
            .any(|candidate| candidate.agent_id == "claude-acp" && !candidate.available));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn codex_bridge_does_not_require_a_separately_installed_codex_command() {
        let root = std::env::temp_dir().join(format!(
            "nekowite-discovery-codex-only-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("mkdir");
        let launcher = root.join("npx");
        fs::write(&launcher, "#!/bin/sh\n").expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = fs::metadata(&launcher).expect("metadata").permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(&launcher, permissions).expect("chmod");
        }

        let candidate = discover_in_dirs(&[root.clone()])
            .into_iter()
            .find(|candidate| candidate.agent_id == "codex-acp")
            .expect("Codex preset");
        assert!(candidate.available);
        assert_eq!(candidate.args, ["--yes", "@agentclientprotocol/codex-acp"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_launcher_is_reported_without_failing_the_scan() {
        let root =
            std::env::temp_dir().join(format!("nekowite-discovery-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("mkdir");
        let found = discover_in_dirs(&[root.clone()]);
        assert_eq!(found.len(), 15);
        assert!(found.iter().all(|candidate| !candidate.available));
        let _ = fs::remove_dir_all(root);
    }
}
