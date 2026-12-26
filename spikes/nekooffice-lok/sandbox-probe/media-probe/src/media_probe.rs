// NKO-120 media-extension spike for the fixed ely-lok-worker.
// Runs real media-bearing PPTX/DOCX/XLSX corpus samples under the hardened
// supervisor (user+mount ns, noexec/nosuid/nodev rw mounts, 16MiB /tmp,
// hard4096, default-deny allow-clone BPF) and optional in-sandbox strace.
// Spike-only: no product code, no BPF/allowlist changes.
#[allow(dead_code)]
#[path = "bwrap.rs"]
mod bwrap;
#[allow(dead_code)]
#[path = "bpf.rs"]
mod bpf;
#[path = "allowlist.rs"]
mod allowlist;
#[allow(dead_code)]
#[path = "wire.rs"]
mod wire;
#[path = "case_sandbox.rs"]
mod case_sandbox;

use case_sandbox::{
    Case, FilterSpec, LaunchSpec, Variant, enter_supervisor_if, err, filter_bytes, launch_case,
    parse_filter, parse_variant, runtime_mounts, sample_worker, verify_worker,
};
use std::env;
use std::ffi::{CString, c_char, c_int, c_long, c_ulong};
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::Instant;

const STRACE: &str = "/usr/bin/strace";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StraceMode {
    Off,
    Plain,
    Filtered,
}

fn parse_strace_mode(text: &str) -> io::Result<StraceMode> {
    match text {
        "off" => Ok(StraceMode::Off),
        "plain" => Ok(StraceMode::Plain),
        "filtered" => Ok(StraceMode::Filtered),
        other => err(format!("unknown strace mode {other}")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ops {
    Full,
    Reopen,
}

fn parse_ops(text: &str) -> io::Result<Ops> {
    match text {
        "full" => Ok(Ops::Full),
        "reopen" => Ok(Ops::Reopen),
        other => err(format!("unknown ops {other}")),
    }
}

fn count_bytes(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || haystack.len() < needle.len() {
        return 0;
    }
    let mut count = 0;
    let mut i = 0;
    while i + needle.len() <= haystack.len() {
        if &haystack[i..i + needle.len()] == needle {
            count += 1;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    count
}

fn worker_env(pid: u32) -> Vec<(String, String)> {
    let raw = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    raw.split(|b| *b == 0)
        .filter_map(|chunk| {
            let text = String::from_utf8_lossy(chunk);
            let (k, v) = text.split_once('=')?;
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

fn find_worker_pid(case: &Case) -> Option<u32> {
    for pid in bwrap::scan_token(&case.dirs.endpoint) {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if comm == "ely-lok-worker" {
            return Some(pid);
        }
    }
    None
}

fn env_value(env: &[(String, String)], key: &str) -> Option<String> {
    env.iter()
        .find_map(|(k, v)| (k == key).then(|| v.clone()))
}

// ---- seccomp-exec: install the exact allow-clone BPF in the traced child ----
// Under in-sandbox strace (bwrap filter none) this lets the tracee run filtered
// while strace itself stays unfiltered, so denied syscalls show up as ENOSYS.
const PR_SET_NO_NEW_PRIVS: c_int = 38;
const SYS_SECCOMP: c_long = 317;
const SECCOMP_SET_MODE_FILTER: c_long = 1;

#[repr(C)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

#[repr(C)]
struct SockFprog {
    len: u16,
    filter: *const SockFilter,
}

unsafe extern "C" {
    fn prctl(option: c_int, arg2: c_ulong, arg3: c_ulong, arg4: c_ulong, arg5: c_ulong) -> c_int;
    fn syscall(number: c_long, ...) -> c_long;
    fn execve(path: *const c_char, argv: *const *const c_char, envp: *const *const c_char) -> c_int;
}

fn parse_bpf(bytes: &[u8]) -> io::Result<Vec<SockFilter>> {
    if bytes.len() % 8 != 0 || bytes.is_empty() {
        return err(format!("bad BPF byte length {}", bytes.len()));
    }
    let mut out = Vec::with_capacity(bytes.len() / 8);
    for chunk in bytes.chunks_exact(8) {
        out.push(SockFilter {
            code: u16::from_le_bytes([chunk[0], chunk[1]]),
            jt: chunk[2],
            jf: chunk[3],
            k: u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
        });
    }
    Ok(out)
}

fn cstring_from_os(text: &std::ffi::OsStr) -> io::Result<CString> {
    CString::new(text.as_bytes()).map_err(|_| io::Error::other("NUL in argument"))
}

fn seccomp_exec_mode(args: &[String]) -> io::Result<()> {
    let [bpf_file, program, rest @ ..] = args else {
        return err("usage: seccomp-exec <bpf-file> <program> [args...]");
    };
    let bytes = fs::read(bpf_file)?;
    let filters = parse_bpf(&bytes)?;
    let len = u16::try_from(filters.len()).map_err(|_| io::Error::other("BPF too long"))?;
    let prog = SockFprog {
        len,
        filter: filters.as_ptr(),
    };
    let path = cstring_from_os(std::ffi::OsStr::new(program))?;
    let mut argv_os: Vec<std::ffi::OsString> = vec![std::ffi::OsString::from(program)];
    argv_os.extend(rest.iter().map(std::ffi::OsString::from));
    let argv_c: Vec<CString> = argv_os
        .iter()
        .map(|s| cstring_from_os(s.as_os_str()))
        .collect::<io::Result<_>>()?;
    let mut argv: Vec<*const c_char> = argv_c.iter().map(|s| s.as_ptr()).collect();
    argv.push(std::ptr::null());
    let env_c: Vec<CString> = env::vars_os()
        .map(|(k, v)| {
            let mut raw = k.into_vec();
            raw.push(b'=');
            raw.extend(v.into_vec());
            CString::new(raw).map_err(|_| io::Error::other("NUL in environment"))
        })
        .collect::<io::Result<_>>()?;
    let mut envp: Vec<*const c_char> = env_c.iter().map(|s| s.as_ptr()).collect();
    envp.push(std::ptr::null());

    let rc = unsafe { prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
    if rc != 0 {
        eprintln!("seccomp-exec: prctl(NO_NEW_PRIVS) failed: {}", io::Error::last_os_error());
        std::process::exit(125);
    }
    let rc = unsafe {
        syscall(
            SYS_SECCOMP,
            SECCOMP_SET_MODE_FILTER,
            0 as c_long,
            (&prog as *const SockFprog) as c_long,
        )
    };
    if rc != 0 {
        eprintln!("seccomp-exec: seccomp(SET_MODE_FILTER) failed: {}", io::Error::last_os_error());
        std::process::exit(125);
    }
    unsafe {
        execve(path.as_ptr(), argv.as_ptr(), envp.as_ptr());
    }
    eprintln!("seccomp-exec: execve({program}) failed: {}", io::Error::last_os_error());
    std::process::exit(126);
}

// ---- case runner ------------------------------------------------------------

fn open_case(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    workdir: &Path,
    limits: &str,
    name: &str,
    variant: Variant,
    filter_spec: FilterSpec,
    strace_mode: StraceMode,
) -> io::Result<Case> {
    let strace_bin = PathBuf::from(STRACE);
    let extra_elfs: Vec<PathBuf> = match strace_mode {
        StraceMode::Off => Vec::new(),
        StraceMode::Plain | StraceMode::Filtered => vec![strace_bin.clone()],
    };
    let runtime = runtime_mounts(workdir, worker, instdir, &extra_elfs)?;
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let mut bpf_file = None;
    let mut additional: Vec<(PathBuf, PathBuf)> = Vec::new();
    let (exec, args) = match strace_mode {
        StraceMode::Off => (
            "/app/ely-lok-worker",
            vec![
                "/opt/lo/program".to_string(),
                "/profile".to_string(),
                endpoint.clone(),
            ],
        ),
        StraceMode::Plain => (
            "/app/strace",
            vec![
                "-f".into(),
                "-ff".into(),
                "-qq".into(),
                "-s".into(),
                "128".into(),
                "-o".into(),
                "/out/trace".into(),
                "/app/ely-lok-worker".into(),
                "/opt/lo/program".into(),
                "/profile".into(),
                endpoint.clone(),
            ],
        ),
        StraceMode::Filtered => {
            let bytes = filter_bytes(FilterSpec::AllowClone)
                .ok_or_else(|| io::Error::other("allow-clone filter unavailable"))?;
            let path = workdir.join(format!("{name}-filter.bpf"));
            fs::write(&path, &bytes)?;
            bpf_file = Some(path.clone());
            let exe = env::current_exe()?;
            additional.push((exe, PathBuf::from("/app/media_probe")));
            additional.push((path, PathBuf::from("/app/filter.bpf")));
            (
                "/app/strace",
                vec![
                    "-f".into(),
                    "-ff".into(),
                    "-qq".into(),
                    "-s".into(),
                    "128".into(),
                    "-o".into(),
                    "/out/trace".into(),
                    "/app/media_probe".into(),
                    "seccomp-exec".into(),
                    "/app/filter.bpf".into(),
                    "/app/ely-lok-worker".into(),
                    "/opt/lo/program".into(),
                    "/profile".into(),
                    endpoint.clone(),
                ],
            )
        }
    };
    let _ = bpf_file;
    launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        limits,
        variant,
        filter_spec,
        LaunchSpec {
            exec,
            args,
            extra_programs_setup: strace_mode != StraceMode::Off,
            extra_elfs: &extra_elfs,
            additional_programs: &additional,
            cache: true,
        },
    )
}

fn print_env(case: &Case, label: &str) {
    if let Some(pid) = find_worker_pid(case) {
        let env = worker_env(pid);
        println!(
            "CASE_ENV {label} pid={pid} env_keys={} home={:?} xdg_cache={:?} xdg_config={:?} xdg_data={:?}",
            env.len(),
            env_value(&env, "HOME"),
            env_value(&env, "XDG_CACHE_HOME"),
            env_value(&env, "XDG_CONFIG_HOME"),
            env_value(&env, "XDG_DATA_HOME")
        );
    }
}

fn run_full(case: &mut Case, format: &str, name: &str) -> io::Result<()> {
    let guest_in = format!("/in/input.{format}");
    let (doc_id, _) = case.load(&guest_in)?;
    sample_worker(case, &format!("case={name} phase=LOAD"));
    let (w, h, spx, stw) = case.doc_size(doc_id)?;
    println!("DOC_SIZE doc_id={doc_id} page_twips={w}x{h} client_scale={spx}x{stw}");
    match case.pages(doc_id) {
        Ok(pages) => println!("PAGES doc_id={doc_id} bytes={} text={:?}", pages.len(), pages),
        Err(e) => println!("PAGES doc_id={doc_id} error={e}"),
    }
    match case.edit(format, doc_id) {
        Ok((command, ms)) => println!("EDIT_RESULT ok=true command={command} ms={ms}"),
        Err(e) => println!("EDIT_RESULT ok=false error={e}"),
    }
    // EXPORT_PDF is best-effort: a refusal is recorded, not fatal for LOAD/SAVE.
    match case.export_pdf(doc_id, "/out/export.pdf") {
        Ok(path) => {
            let data = fs::read(&path)?;
            let images =
                count_bytes(&data, b"/Subtype /Image") + count_bytes(&data, b"/Subtype/Image");
            println!(
                "EXPORT_PDF_RESULT ok=true bytes={} image_objects={}",
                data.len(),
                images
            );
        }
        Err(e) => println!("EXPORT_PDF_RESULT ok=false error={e}"),
    }
    let (saved, _) = case.save(format, doc_id, &format!("/out/saved.{format}"))?;
    sample_worker(case, &format!("case={name} phase=SAVE"));
    let saved_meta = fs::metadata(&saved)?;
    let saved_sha = case_sandbox::sha256_host(&saved);
    case.close(doc_id)?;
    let status = case.shutdown()?;
    let (left, socket, temp) = case.cleanup(name);
    if !status.success() || !left.is_empty() || socket || temp {
        return err(format!(
            "cleanup failed: exit={} left={left:?} socket={socket} temp={temp}",
            bwrap::status_text(&status)
        ));
    }
    println!(
        "FORMAT_OK case={name} format={format} saved_bytes={} saved_sha256={saved_sha}",
        saved_meta.len()
    );
    Ok(())
}

fn run_reopen(case: &mut Case, format: &str, name: &str) -> io::Result<()> {
    let guest_in = format!("/in/input.{format}");
    let (doc_id, _) = case.load(&guest_in)?;
    sample_worker(case, &format!("case={name} phase=LOAD"));
    let (w, h, spx, stw) = case.doc_size(doc_id)?;
    println!("DOC_SIZE doc_id={doc_id} page_twips={w}x{h} client_scale={spx}x{stw}");
    let (saved, _) = case.save(format, doc_id, &format!("/out/resaved.{format}"))?;
    let saved_meta = fs::metadata(&saved)?;
    let saved_sha = case_sandbox::sha256_host(&saved);
    case.close(doc_id)?;
    let status = case.shutdown()?;
    let (left, socket, temp) = case.cleanup(name);
    if !status.success() || !left.is_empty() || socket || temp {
        return err(format!(
            "cleanup failed: exit={} left={left:?} socket={socket} temp={temp}",
            bwrap::status_text(&status)
        ));
    }
    println!(
        "REOPEN_OK case={name} format={format} resaved_bytes={} resaved_sha256={saved_sha}",
        saved_meta.len()
    );
    println!(
        "FORMAT_OK case={name} format={format} saved_bytes={} saved_sha256={saved_sha}",
        saved_meta.len()
    );
    Ok(())
}

fn list_trace_files(case: &Case) -> Vec<(String, u64)> {
    let mut files: Vec<(String, u64)> = fs::read_dir(&case.dirs.out_dir)
        .map(|it| {
            it.flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    n.starts_with("trace").then(|| {
                        let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                        (n, len)
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

#[allow(clippy::too_many_arguments)]
fn run_case_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, format, ops_text, variant_text, filter_text, strace_text] =
        args
    else {
        return err(
            "usage: case <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <docx|xlsx|pptx> <full|reopen> <hardened|baseline> <allow-clone|none> <off|plain|filtered>",
        );
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let ops = parse_ops(ops_text)?;
    let variant = parse_variant(variant_text)?;
    let filter_spec = parse_filter(filter_text)?;
    let strace_mode = parse_strace_mode(strace_text)?;
    if strace_mode != StraceMode::Off && filter_spec != FilterSpec::None {
        return err("strace modes require filter=none (bwrap --seccomp is not traceable)");
    }
    enter_supervisor_if(variant)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let began = Instant::now();
    let mut case = open_case(
        worker,
        instdir,
        fixture_dir,
        workdir,
        limits,
        name,
        variant,
        filter_spec,
        strace_mode,
    )?;
    println!(
        "CASE_LAUNCH case={name} format={format} ops={ops_text} variant={} filter={filter_spec:?} strace={strace_text} limits={limits} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
        if variant == Variant::Hardened { "hardened" } else { "baseline" },
        case.ready_ok(),
        case.launched.child_pid,
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(std::time::Duration::from_secs(10));
        case.log_tail(name, 8);
        case.cleanup(name);
        return err(format!(
            "worker did not listen; exit={:?}",
            status.map(|s| bwrap::status_text(&s))
        ));
    }
    let ctx = format!("case={name} format={format} ops={ops_text}");
    let expect_seccomp = match strace_mode {
        StraceMode::Filtered => true,
        _ => filter_spec != FilterSpec::None,
    };
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        sample_worker(&case, &format!("{ctx} phase=HELLO"));
        verify_worker(&case, expect_seccomp, &format!("{ctx} phase=HELLO"))?;
        print_env(&case, &ctx);
        case.build_id()?;
        match ops {
            Ops::Full => run_full(&mut case, format, name)?,
            Ops::Reopen => run_reopen(&mut case, format, name)?,
        }
        if strace_mode != StraceMode::Off {
            let files = list_trace_files(&case);
            let bytes: u64 = files.iter().map(|(_, b)| *b).sum();
            println!(
                "TRACE_FILES case={name} count={} bytes={bytes} files={:?}",
                files.len(),
                files.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>()
            );
        }
        println!(
            "RESULT case={name} format={format} ops={ops_text} limits={limits} variant={} filter={filter_spec:?} strace={strace_text} total_ms={} events={}",
            if variant == Variant::Hardened { "hardened" } else { "baseline" },
            began.elapsed().as_millis(),
            case.conn.as_ref().map_or(0, |c| c.events)
        );
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("seccomp-exec") => seccomp_exec_mode(&args[1..]),
        Some("case") => run_case_mode(&args[1..]),
        _ => err("usage: media_probe <seccomp-exec|case> ..."),
    };
    if let Err(error) = result {
        eprintln!("media_probe: {error}");
        std::process::exit(1);
    }
}
