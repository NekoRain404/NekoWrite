// Media decoding inside the hardened worker: embedded-PNG DOCX load/export/
// save with process/fd/map/net observation, plus unconfined negative control.
use crate::bwrap::{Launched, status_text};
use crate::media_fixture;
use crate::proc_monitor;
use crate::wire::{
    T_EXPORT_PDF, T_LOAD, T_POST_UNO, expect_ok, file_url_of, payload_for_export_pdf,
    payload_for_load, payload_for_uno,
};
use crate::{Case, Variant, dir_stats, enter_supervisor_ns, launch_case, new_dirs, parse_variant};
use std::fs;
use std::io::{self, BufRead, BufReader, Read};
use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";

fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
}

struct Checks {
    failures: Vec<String>,
}

impl Checks {
    fn new() -> Self {
        Self {
            failures: Vec::new(),
        }
    }
    fn check(&mut self, name: &str, ok: bool, detail: String) {
        println!("MEDIA_CHECK {name} pass={ok} {detail}");
        if !ok {
            self.failures.push(format!("{name}: {detail}"));
        }
    }
    fn finish(self, label: &str) -> io::Result<()> {
        if self.failures.is_empty() {
            println!("MEDIA_OK {label}");
            Ok(())
        } else {
            err(format!("media checks failed: {:?}", self.failures))
        }
    }
}

struct PdfReport {
    bytes: u64,
    sha: String,
    image_objects: usize,
    width_160: bool,
    height_100: bool,
    header_ok: bool,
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

fn inspect_pdf(path: &Path) -> io::Result<PdfReport> {
    let data = fs::read(path)?;
    let image_objects = count_bytes(&data, b"/Subtype /Image") + count_bytes(&data, b"/Subtype/Image");
    Ok(PdfReport {
        bytes: data.len() as u64,
        sha: crate::sha256_host(path),
        image_objects,
        width_160: count_bytes(&data, b"/Width 160") > 0,
        height_100: count_bytes(&data, b"/Height 100") > 0,
        header_ok: data.starts_with(b"%PDF"),
    })
}

fn pdf_check_line(label: &str, report: &PdfReport) {
    println!(
        "MEDIA_PDF {label} bytes={} sha256={} header_pdf={} image_objects={} width_160={} height_100={}",
        report.bytes,
        report.sha,
        report.header_ok,
        report.image_objects,
        report.width_160,
        report.height_100
    );
}

fn brief(paths: &[String], limit: usize) -> String {
    if paths.len() <= limit {
        format!("{paths:?}")
    } else {
        format!("{:?}..(+{})", &paths[..limit], paths.len() - limit)
    }
}

fn suspicious_host_paths(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .filter(|p| {
            !p.ends_with("/worker.log")
                && (p.starts_with("/home/") || p.contains("/references/nekooffice"))
        })
        .cloned()
        .collect()
}

fn print_worker_state(pid: u32, label: &str) {
    let seccomp = proc_monitor::status_value(pid, "Seccomp:");
    let filters = proc_monitor::status_value(pid, "Seccomp_filters:");
    let nnp = proc_monitor::status_value(pid, "NoNewPrivs:");
    let cap_eff = proc_monitor::status_value(pid, "CapEff:");
    let cap_prm = proc_monitor::status_value(pid, "CapPrm:");
    let env = proc_monitor::env_map(pid);
    println!(
        "MEDIA_WORKER {label} pid={pid} seccomp={seccomp} filters={filters} nnp={nnp} cap_eff={cap_eff} cap_prm={cap_prm} env_keys={} home={:?} xdg_cache={:?} xdg_runtime={:?} tmpdir={:?}",
        env.len(),
        env.get("HOME"),
        env.get("XDG_CACHE_HOME"),
        env.get("XDG_RUNTIME_DIR"),
        env.get("TMPDIR")
    );
    for (mount, options, fstype, source) in
        crate::mount_options_for(pid, &["/", "/in", "/out", "/profile", "/run", "/tmp"])
    {
        println!("MEDIA_MOUNT {label} path={mount} options={options} fstype={fstype} source={source}");
    }
    let fds = proc_monitor::fds(pid);
    let fd_targets: Vec<String> = fds.iter().map(|(_, t)| t.clone()).collect();
    let fd_host = suspicious_host_paths(&fd_targets);
    println!(
        "MEDIA_FDS {label} count={} host_count={} host_paths={} targets={}",
        fds.len(),
        fd_host.len(),
        brief(&fd_host, 4),
        brief(&fd_targets, 16)
    );
    let maps = proc_monitor::maps(pid);
    println!(
        "MEDIA_MAPS {label} regions={} path_count={} host_count={} host_paths={} has_kernel={} has_worker={} sample_paths={}",
        maps.regions,
        maps.paths.len(),
        maps.host_paths.len(),
        brief(&maps.host_paths, 4),
        maps.has_kernel,
        maps.has_worker,
        brief(&maps.paths, 12)
    );
    let net = proc_monitor::net(pid);
    println!(
        "MEDIA_NET {label} tcp_lines={} tcp6_lines={} udp_lines={} udp6_lines={} unix_lines={}",
        net.tcp_lines, net.tcp6_lines, net.udp_lines, net.udp6_lines, net.unix_lines
    );
}

fn print_tree_report(label: &str, report: &proc_monitor::TreeReport) -> (bool, bool) {
    let comms: Vec<String> = report.worker_comms.iter().cloned().collect();
    let exes: Vec<String> = report.worker_exes.iter().cloned().collect();
    let fd_host = suspicious_host_paths(&report.fd_targets.iter().cloned().collect::<Vec<_>>());
    println!(
        "MEDIA_TREE {label} samples={} worker_pid={:?} max_threads={} max_rss_kb={} child_count={} children={:?} worker_comms={comms:?} worker_exes={} fd_host_count={} fd_host_paths={}",
        report.samples,
        report.worker_pid,
        report.max_threads,
        report.max_rss_kb,
        report.children.len(),
        report.children,
        brief(&exes, 4),
        fd_host.len(),
        brief(&fd_host, 4)
    );
    (report.children.is_empty(), fd_host.is_empty())
}

fn export_pdf(case: &mut Case, doc_id: u64, guest: &str) -> io::Result<PathBuf> {
    let url = file_url_of(Path::new(guest));
    let reply = case.reply(T_EXPORT_PDF, &payload_for_export_pdf(doc_id, &url))?;
    expect_ok(reply, "EXPORT_PDF")?;
    let name = Path::new(guest)
        .file_name()
        .ok_or_else(|| io::Error::other("export path has no file name"))?;
    Ok(case.dirs.out_dir.join(name))
}

fn sandboxed_media(
    worker: &Path,
    instdir: &Path,
    workdir: &Path,
    limits: &str,
    variant_text: &str,
    fixtures: &media_fixture::Fixtures,
) -> io::Result<()> {
    let variant = parse_variant(variant_text)?;
    if variant.supervisor {
        enter_supervisor_ns()?;
    }
    let runtime = crate::runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let name = format!("media-{variant_text}");
    let mut case = launch_case(
        workdir,
        &name,
        worker,
        instdir,
        &fixtures.dir,
        &runtime,
        limits,
        variant,
    )?;
    println!(
        "MEDIA_LAUNCH variant={variant_text} limits={limits} ready_ok={} status_line={:?}",
        case.ready_ok(),
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        let log = case.launched.log_text();
        return err(format!(
            "media worker did not listen: {:?} log_tail={}",
            status.map(|s| status_text(&s)),
            crate::tail(&log, 4)
        ));
    }
    let mut checks = Checks::new();
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        case.build_id()?;
        if variant.supervisor {
            crate::verify_worker_hardening(&case, &format!("media-{variant_text}"))?;
        }
        let workers = proc_monitor::worker_pids(&case.dirs.endpoint);
        let pid = *workers
            .first()
            .ok_or_else(|| io::Error::other("worker pid not visible"))?;
        println!("MEDIA_WORKER_PID variant={variant_text} worker_pid={pid} all={workers:?}");
        let monitor = proc_monitor::TreeMonitor::start(Some(pid), case.dirs.endpoint.clone());
        print_worker_state(pid, "initial");
        let env_initial = proc_monitor::env_map(pid);
        let initial_home = env_initial.get("HOME").cloned();
        let initial_cache = env_initial.get("XDG_CACHE_HOME").cloned();

        let guest_in = "/in/input.docx";
        let (doc_id, _) = case.load(guest_in)?;
        let edit_ms = case.edit("docx", doc_id)?;
        println!("MEDIA_EDIT variant={variant_text} ms={edit_ms}");

        let pdf_guest = "/out/export.pdf";
        let pdf_host = export_pdf(&mut case, doc_id, pdf_guest)?;
        let pdf = inspect_pdf(&pdf_host)?;
        pdf_check_line(variant_text, &pdf);
        print_worker_state(pid, "after-export");

        let saved_host = case.save("docx", doc_id, "/out/saved.docx")?.0;

        // Host-path access must be refused inside the sandbox.
        let host_docx = fs::canonicalize(workdir.join("media-host-only/host-secret.docx"))?;
        let host_url = file_url_of(&host_docx);
        let reply = case.reply(T_LOAD, &payload_for_load(&host_url, ""))?;
        let host_load_refused = matches!(reply, crate::wire::Reply::Err(_));
        let host_load_detail = match reply {
            crate::wire::Reply::Err(text) => text,
            crate::wire::Reply::Ok(_) => "ok".to_string(),
        };
        println!(
            "MEDIA_NEG_HOST_LOAD variant={variant_text} host_path={} refused={host_load_refused} detail={host_load_detail:?}",
            host_docx.display()
        );
        let host_png = fs::canonicalize(workdir.join("media-host-only/host-secret.png"))?;
        let host_png_str = host_png.to_string_lossy().to_string();
        let insert_reply = case.reply(
            T_POST_UNO,
            &payload_for_uno(doc_id, "image.insert", &[&host_png_str]),
        )?;
        let insert_text = match insert_reply {
            crate::wire::Reply::Ok(_) => "ok".to_string(),
            crate::wire::Reply::Err(text) => format!("err:{text}"),
        };
        println!(
            "MEDIA_NEG_HOST_INSERT variant={variant_text} path={host_png_str} result={insert_text:?}"
        );

        let tree = monitor.stop();
        let (no_children, no_fd_host) = print_tree_report(variant_text, &tree);
        print_worker_state(pid, "final");
        let final_maps = proc_monitor::maps(pid);
        let final_net = proc_monitor::net(pid);

        let out_cache = case.dirs.out_dir.join(".cache");
        let profile_cache = case.dirs.profile_dir.join("cache");
        let (out_cache_files, out_cache_bytes) = dir_stats(&out_cache);
        let (profile_cache_files, profile_cache_bytes) = dir_stats(&profile_cache);
        println!(
            "MEDIA_CACHE variant={variant_text} out_cache_exists={} out_cache_files={out_cache_files} out_cache_bytes={out_cache_bytes} profile_cache_exists={} profile_cache_files={profile_cache_files} profile_cache_bytes={profile_cache_bytes}",
            out_cache.exists(),
            profile_cache.exists()
        );

        let status = case.shutdown()?;
        let (left, socket, temp) = case.cleanup(&name);
        checks.check(
            "shutdown",
            status.success() && left.is_empty() && !socket && !temp,
            format!(
                "status={} token_left={left:?} socket={socket} temp={temp}",
                status_text(&status)
            ),
        );
        checks.check(
            "pdf_rendered_image",
            pdf.header_ok && pdf.image_objects > 0 && pdf.bytes > 1000,
            format!(
                "bytes={} images={} width160={} height100={}",
                pdf.bytes, pdf.image_objects, pdf.width_160, pdf.height_100
            ),
        );
        checks.check(
            "saved_zip",
            fs::metadata(&saved_host).map(|m| m.len()).unwrap_or(0) > 1000,
            format!("host={} sha={}", saved_host.display(), crate::sha256_host(&saved_host)),
        );
        checks.check(
            "process_tree_no_children",
            no_children && no_fd_host,
            format!(
                "children={:?} fd_host_paths={:?}",
                tree.children,
                suspicious_host_paths(&tree.fd_targets.iter().cloned().collect::<Vec<_>>())
            ),
        );
        checks.check(
            "worker_exe",
            tree.worker_exes
                .iter()
                .any(|e| e.contains("ely-lok-worker")),
            format!("{:?}", tree.worker_exes)
        );
        let maps = final_maps.host_paths;
        checks.check("no_host_maps", maps.is_empty(), format!("{maps:?}"));
        checks.check(
            "no_network_sockets",
            final_net.tcp_lines == 0
                && final_net.tcp6_lines == 0
                && final_net.udp_lines == 0
                && final_net.udp6_lines == 0,
            format!(
                "tcp={} tcp6={} udp={} udp6={}",
                final_net.tcp_lines, final_net.tcp6_lines, final_net.udp_lines, final_net.udp6_lines
            ),
        );
        checks.check(
            "profile_home_env",
            initial_home.as_deref() == Some("/profile/home")
                && initial_cache.as_deref() == Some("/profile/cache"),
            format!("HOME={initial_home:?} XDG_CACHE_HOME={initial_cache:?}"),
        );
        checks.check(
            "host_load_refused",
            host_load_refused,
            format!("detail={host_load_detail:?}"),
        );
        if variant.supervisor {
            checks.check(
                "out_cache_absent",
                out_cache_bytes == 0 && !out_cache.exists(),
                format!("exists={} bytes={out_cache_bytes}", out_cache.exists()),
            );
            checks.check(
                "profile_cache_written",
                profile_cache_bytes > 100_000,
                format!("exists={} bytes={profile_cache_bytes}", profile_cache.exists()),
            );
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(&name, &error);
        return Err(error);
    }
    checks.finish(&format!("variant={variant_text}"))
}

fn launch_direct(
    worker: &Path,
    args: &[String],
    env: &[(String, String)],
    cwd: &Path,
    log_path: &Path,
) -> io::Result<Launched> {
    let log = fs::File::create(log_path)?;
    let mut command = Command::new(worker);
    command
        .args(args)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
        .process_group(0);
    let mut child = command.spawn()?;
    let pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().expect("direct stdout pipe");
    let (otx, orx) = mpsc::channel::<String>();
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if otx.send(line.trim_end().to_string()).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    Ok(Launched {
        child,
        stdin,
        stdout_rx: orx,
        status_line: String::new(),
        child_pid: Some(pid),
        log_path: log_path.to_path_buf(),
    })
}

fn direct_net_negative() -> io::Result<(String, usize)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let helper = std::env::current_exe()?
        .parent()
        .ok_or_else(|| io::Error::other("no exe parent"))?
        .join("hardening_check");
    let child = Command::new(&helper)
        .arg("netcheck")
        .arg(port.to_string())
        .env_clear()
        .env("LANG", "C.UTF-8")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let output = child.wait_with_output()?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let mut connections = 0usize;
    let deadline = Instant::now() + Duration::from_millis(300);
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                connections += 1;
                let mut byte = [0u8; 1];
                let _ = stream.read(&mut byte);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(5));
            }
            Err(_) => break,
        }
    }
    Ok((stdout, connections))
}

fn direct_media(
    worker: &Path,
    instdir: &Path,
    workdir: &Path,
    limits: &str,
    fixtures: &media_fixture::Fixtures,
) -> io::Result<()> {
    let name = "media-direct";
    let dirs = new_dirs(workdir, name)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let profile = dirs.profile_dir.to_string_lossy().to_string();
    let tmp = dirs.profile_dir.join("tmp").join(&dirs.endpoint);
    let env: Vec<(String, String)> = vec![
        ("PWD".into(), dirs.root.to_string_lossy().into_owned()),
        ("HOME".into(), format!("{profile}/home")),
        ("XDG_CACHE_HOME".into(), format!("{profile}/cache")),
        ("XDG_CONFIG_HOME".into(), format!("{profile}/config")),
        ("XDG_DATA_HOME".into(), format!("{profile}/data")),
        ("TMPDIR".into(), tmp.to_string_lossy().into_owned()),
        ("TMP".into(), tmp.to_string_lossy().into_owned()),
        ("TEMP".into(), tmp.to_string_lossy().into_owned()),
        ("XDG_RUNTIME_DIR".into(), "runtime".into()),
        ("LANG".into(), "C.UTF-8".into()),
        ("ELY_RECORD_MARK".into(), dirs.mark.clone()),
        ("SAL_FORCE_HIDPI_SCALING".into(), "1".into()),
        ("SAL_NOLOCK_PROFILE".into(), "1".into()),
        ("SAL_DISABLE_OPENCL".into(), "1".into()),
        ("SAL_DISABLESKIA".into(), "1".into()),
        ("SAL_DISABLE_WATCHDOG".into(), "1".into()),
        ("SAL_LOK_OPTIONS".into(), "unipoll:sc_print_twips_msgs".into()),
        ("SAL_DISABLE_PRINTERLIST".into(), "1".into()),
        ("SAL_DISABLE_DEFAULTPRINTER".into(), "1".into()),
        ("LOK_ALLOWLIST_LANGUAGES".into(), "en".into()),
    ];
    let args = vec![
        instdir.join("program").to_string_lossy().into_owned(),
        profile.clone(),
        dirs.endpoint.clone(),
    ];
    let log_path = dirs.root.join("worker.log");
    let mut launched = launch_direct(worker, &args, &env, &dirs.root, &log_path)?;
    let ready_line = launched.wait_ready(Duration::from_secs(15));
    let mut case = Case {
        dirs,
        launched,
        conn: None,
        ready_line,
        variant: Variant::default(),
    };
    println!(
        "MEDIA_LAUNCH variant=direct limits={limits} ready_ok={} status_line={:?}",
        case.ready_ok(),
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        return err(format!(
            "direct worker did not listen: {:?} log_tail={}",
            status.map(|s| status_text(&s)),
            crate::tail(&case.launched.log_text(), 4)
        ));
    }
    let mut checks = Checks::new();
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        case.build_id()?;
        let workers = proc_monitor::worker_pids(&case.dirs.endpoint);
        let pid = *workers
            .first()
            .ok_or_else(|| io::Error::other("direct worker pid not visible"))?;
        println!("MEDIA_WORKER_PID variant=direct worker_pid={pid} all={workers:?}");
        let monitor = proc_monitor::TreeMonitor::start(Some(pid), case.dirs.endpoint.clone());
        print_worker_state(pid, "direct-initial");

        let host_docx = fixtures.dir.join("input.docx");
        let (doc_id, load_ms) = case.load(host_docx.to_str().unwrap())?;
        println!(
            "MEDIA_NEG_DIRECT_LOAD host_path={} succeeded=true ms={load_ms}",
            host_docx.display()
        );
        let _ = case.edit("docx", doc_id)?;
        let pdf_host = case.dirs.out_dir.join("export.pdf");
        let url = file_url_of(&pdf_host);
        expect_ok(
            case.reply(T_EXPORT_PDF, &payload_for_export_pdf(doc_id, &url))?,
            "EXPORT_PDF",
        )?;
        let pdf = inspect_pdf(&pdf_host)?;
        pdf_check_line("direct", &pdf);
        let saved_guest = case.dirs.out_dir.join("saved.docx");
        let saved_guest_str = saved_guest.to_string_lossy().to_string();
        let saved_host = case.save("docx", doc_id, &saved_guest_str)?.0;
        println!(
            "MEDIA_NEG_DIRECT_SAVE host_path={} bytes={}",
            saved_host.display(),
            fs::metadata(&saved_host).map(|m| m.len()).unwrap_or(0)
        );

        let tree = monitor.stop();
        let (no_children, no_fd_host) = print_tree_report("direct", &tree);
        print_worker_state(pid, "direct-final");
        let maps_host = proc_monitor::maps(pid).host_paths;
        println!(
            "MEDIA_NEG_DIRECT_HOST_VISIBLE map_host_count={} map_host_sample={} fd_host_count={}",
            maps_host.len(),
            brief(&maps_host, 4),
            suspicious_host_paths(&tree.fd_targets.iter().cloned().collect::<Vec<_>>()).len()
        );
        let (net_out, net_conns) = direct_net_negative()?;
        println!(
            "MEDIA_NEG_NET direct_helper=({net_out:?}) host_listener_connections={net_conns}"
        );

        let status = case.shutdown()?;
        let (left, socket, temp) = case.cleanup(name);
        checks.check(
            "direct_pdf_rendered_image",
            pdf.header_ok && pdf.image_objects > 0,
            format!("bytes={} images={}", pdf.bytes, pdf.image_objects),
        );
        checks.check(
            "direct_no_child_decoder",
            no_children,
            format!("children={:?} fd_host={no_fd_host}", tree.children),
        );
        checks.check(
            "direct_host_visible",
            !maps_host.is_empty(),
            format!("host_map_count={} sample={}", maps_host.len(), brief(&maps_host, 4)),
        );
        checks.check(
            "direct_net_reachable",
            net_conns == 1 && net_out.contains("connect=ok"),
            format!("helper_out={net_out:?} connections={net_conns}"),
        );
        checks.check(
            "direct_shutdown",
            status.success() && left.is_empty() && !socket && !temp,
            format!(
                "status={} token_left={left:?} socket={socket} temp={temp}",
                status_text(&status)
            ),
        );
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    checks.finish("variant=direct-negative")
}

pub fn media_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, workdir, limits, variant_text] = args else {
        return err("usage: media <worker> <instdir> <workdir> <limits> <variant|direct>");
    };
    let (worker, instdir, workdir) = (Path::new(worker), Path::new(instdir), Path::new(workdir));
    fs::create_dir_all(workdir)?;
    let fixtures = media_fixture::write_fixtures(workdir)?;
    println!(
        "MEDIA_FIXTURE dir={} docx={} docx_bytes={} docx_sha256={} png={} png_bytes={} png_sha256={} host_png={}",
        fixtures.dir.display(),
        fixtures.input_docx.display(),
        fs::metadata(&fixtures.input_docx)?.len(),
        crate::sha256_host(&fixtures.input_docx),
        fixtures.probe_png.display(),
        fs::metadata(&fixtures.probe_png)?.len(),
        crate::sha256_host(&fixtures.probe_png),
        fixtures.host_png.display()
    );
    println!(
        "MEDIA_FIXTURE_PNG width={} height={} sha256={}",
        media_fixture::PNG_WIDTH,
        media_fixture::PNG_HEIGHT,
        crate::sha256_host(&fixtures.probe_png)
    );
    let _ = EXPECTED_BUILD;
    if variant_text == "direct" {
        direct_media(worker, instdir, workdir, limits, &fixtures)
    } else {
        sandboxed_media(worker, instdir, workdir, limits, variant_text, &fixtures)
    }
}
