//! Fixed harmless fixture for the NKO-120 Linux qualification spike.
//!
//! Every behavior is selected by a hard-coded mode; argv is fixed at seven
//! fields: mode, token, host_pid, host_secret, host_probe, port, extra.
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{self, Child, Command, Stdio};
use std::thread;
use std::time::Duration;
unsafe extern "C" {
    fn unshare(flags: i32) -> i32;
}
const CLONE_NEWUSER: i32 = 0x1000_0000;
const RESULT: &str = "/out/result.txt";
fn valid_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 128
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}
fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() != 8 {
        process::exit(2);
    }
    let mode = args[1].as_str();
    let token = args[2].as_str();
    let host_pid = args[3].as_str();
    let host_secret = args[4].as_str();
    let host_probe = args[5].as_str();
    let port = args[6].as_str();
    let extra = args[7].as_str();
    if !valid_token(token) || extra != "-" {
        process::exit(2);
    }
    let result = match mode {
        "probe" => run_probe(token, host_secret, host_probe, false),
        "decode-probe" => run_probe(token, host_secret, host_probe, true),
        "security" | "userns" => run_security(token, host_pid, mode),
        "network" => run_network(token, port),
        "limits" => run_limits(token),
        "alloc" => run_alloc(token),
        "cpu" => run_cpu(),
        "fsize" => run_fsize(),
        "nofile" => run_nofile(token),
        "descendants" => run_descendants(token),
        "grandchild" => run_grandchild(token),
        "linger" => run_linger(token),
        "exit" => run_exit(token),
        "symlink-result" => run_symlink_result(),
        "bad-token" => run_bad_token(),
        _ => process::exit(2),
    };
    if let Err(error) = result {
        let _ = fs::write(RESULT, format!("token={token}\nfixture_error={error:?}\n"));
        process::exit(3);
    }
}
fn write_result(token: &str, body: &str) -> io::Result<()> {
    let mut file = File::create(RESULT)?;
    write!(file, "token={token}\n{body}")
}
fn write_denied(path: &str) -> &'static str {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(_) => "allowed",
        Err(_) => "denied",
    }
}
fn metadata_visible(path: &str) -> bool {
    !path.is_empty() && path != "-" && fs::metadata(path).is_ok()
}
fn read_optional(path: &str) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text.trim_end_matches('\n').to_owned(),
        Err(_) => "absent".to_owned(),
    }
}
fn directory_names(path: &str) -> String {
    let Ok(entries) = fs::read_dir(path) else {
        return "absent".to_owned();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .collect();
    names.sort();
    names.join(",")
}
fn fd_links() -> String {
    let Ok(entries) = fs::read_dir("/proc/self/fd") else {
        return "absent".to_owned();
    };
    let mut links: Vec<(u32, String)> = Vec::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        let target = target.display().to_string();
        if target.starts_with("/proc/") {
            continue;
        }
        links.push((pid, target));
    }
    links.sort();
    links
        .iter()
        .map(|(pid, target)| format!("{pid}:{target}"))
        .collect::<Vec<_>>()
        .join(",")
}
fn run_probe(token: &str, host_secret: &str, host_probe: &str, decode: bool) -> io::Result<()> {
    let input = read_optional("/in/input.txt");
    let cwd = env::current_dir()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "absent".to_owned());
    let mut variables: Vec<String> = env::vars()
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    variables.sort();
    let environment = variables.join(";");
    let bundle_exists = Path::new("/bundle").exists();
    let bundle_manifest = read_optional("/bundle/manifest.txt");
    let report = format!(
        "mode={}\ninput={input}\ncwd={cwd}\nenv_count={}\nenv={environment}\nfd_links={}\nwrite_in={}\nwrite_root={}\nwrite_app={}\nwrite_bundle={}\nwrite_proc={}\nwrite_tmp={}\nbundle_exists={bundle_exists}\nbundle_manifest={bundle_manifest}\nhost_secret_visible={}\nhost_probe_visible={}\nusr_bin_env={}\nusr_lib_os_release={}\nusr_lib_libz={}\nusr_lib={}\nlib64={}\nproc_status={}\nproc_limits={}\n",
        if decode { "decode-probe" } else { "probe" },
        variables.len(),
        fd_links(),
        write_denied("/in/try-write"),
        write_denied("/escape.txt"),
        write_denied("/app/fixture"),
        write_denied("/bundle/try-write"),
        write_denied("/proc/self/limits"),
        write_denied("/tmp/nko120-write-check"),
        metadata_visible(host_secret),
        metadata_visible(host_probe),
        metadata_visible("/usr/bin/env"),
        metadata_visible("/usr/lib/os-release"),
        metadata_visible("/usr/lib/libz.so.1"),
        directory_names("/usr/lib"),
        directory_names("/lib64"),
        metadata_visible("/proc/self/status"),
        metadata_visible("/proc/self/limits"),
    );
    write_result(token, &report)
}
fn parse_hex_field(status: &str, name: &str) -> Option<String> {
    status.lines().find_map(|line| {
        let rest = line.strip_prefix(name)?.trim();
        Some(rest.to_owned())
    })
}
fn unshare_probe() -> String {
    let result = unsafe { unshare(CLONE_NEWUSER) };
    if result == 0 {
        "allowed".to_owned()
    } else {
        let errno = io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        format!("denied:{errno}")
    }
}
fn run_security(token: &str, host_pid: &str, mode: &str) -> io::Result<()> {
    let status = read_optional("/proc/self/status");
    let cap_eff = parse_hex_field(&status, "CapEff:").unwrap_or_else(|| "absent".to_owned());
    let cap_prm = parse_hex_field(&status, "CapPrm:").unwrap_or_else(|| "absent".to_owned());
    let nspid = parse_hex_field(&status, "NSpid:").unwrap_or_else(|| "absent".to_owned());
    let host_pid_visible = host_pid
        .parse::<u32>()
        .ok()
        .map(|pid| format!("/proc/{pid}"))
        .is_some_and(|path| Path::new(&path).exists());
    let devices = directory_names("/dev");
    let proc_one = metadata_visible("/proc/1");
    let proc_one_status = read_optional("/proc/1/status").replace('\n', "|");
    let proc_one_cmdline = read_optional("/proc/1/cmdline").replace('\0', "|");
    let proc_one_stat = read_optional("/proc/1/stat");
    let uid_map = read_optional("/proc/self/uid_map");
    let report = format!(
        "mode={mode}\ncap_eff={cap_eff}\ncap_prm={cap_prm}\nnspid={nspid}\nhost_pid_visible={host_pid_visible}\ndevices={devices}\nusr_bin={}\nbin={}\netc={}\nproc_one={proc_one}\nproc_one_status={proc_one_status}\nproc_one_cmdline={proc_one_cmdline}\nproc_one_stat={proc_one_stat}\nuid_map={uid_map}\nnested_userns={}\n",
        metadata_visible("/usr/bin"),
        metadata_visible("/bin"),
        metadata_visible("/etc"),
        unshare_probe(),
    );
    write_result(token, &report)
}
fn run_network(token: &str, port_text: &str) -> io::Result<()> {
    let Ok(port) = port_text.parse::<u16>() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid port"));
    };
    if port == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "zero port"));
    }
    let loopback = SocketAddr::from(([127, 0, 0, 1], port));
    let tcp = match TcpStream::connect_timeout(&loopback, Duration::from_millis(200)) {
        Ok(_) => "ok".to_owned(),
        Err(error) => format!("error:{:?}", error.kind()),
    };
    let udp = match UdpSocket::bind("127.0.0.1:0") {
        Ok(socket) => match socket.send_to(b"nko120-network-probe", loopback) {
            Ok(_) => {
                let _ = socket.set_read_timeout(Some(Duration::from_millis(200)));
                let mut buffer = [0u8; 64];
                match socket.recv_from(&mut buffer) {
                    Ok(_) => "response".to_owned(),
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                    {
                        "no-response".to_owned()
                    }
                    Err(error) => format!("error:{:?}", error.kind()),
                }
            }
            Err(error) => format!("error:{:?}", error.kind()),
        },
        Err(error) => format!("bind-error:{:?}", error.kind()),
    };
    let test_net = SocketAddr::from(([203, 0, 113, 1], 9));
    let external = match TcpStream::connect_timeout(&test_net, Duration::from_millis(100)) {
        Ok(_) => "ok".to_owned(),
        Err(error) => format!("error:{:?}", error.kind()),
    };
    let resolv_conf = metadata_visible("/etc/resolv.conf");
    let etc_hosts = metadata_visible("/etc/hosts");
    let net_dev = read_optional("/proc/net/dev");
    let interfaces: Vec<String> = net_dev
        .lines()
        .skip(2)
        .filter_map(|line| line.split(':').next())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect();
    let report = format!(
        "mode=network\ntcp={tcp}\nudp={udp}\nexternal={external}\nresolv_conf={resolv_conf}\netc_hosts={etc_hosts}\ninterfaces={}\n",
        interfaces.join(",")
    );
    write_result(token, &report)
}
fn run_limits(token: &str) -> io::Result<()> {
    let limits = read_optional("/proc/self/limits");
    write_result(token, &format!("mode=limits\nlimits={limits}\n"))
}
fn run_alloc(token: &str) -> io::Result<()> {
    let outcome = if Vec::<u8>::new()
        .try_reserve_exact(512 * 1024 * 1024)
        .is_ok()
    {
        "allowed"
    } else {
        "denied"
    };
    write_result(token, &format!("mode=alloc\nalloc={outcome}\n"))
}
fn run_cpu() -> io::Result<()> {
    let mut value = 0u64;
    loop {
        value = value.wrapping_add(1);
        std::hint::black_box(value);
    }
}
fn run_fsize() -> io::Result<()> {
    let mut file = File::create("/out/oversize.bin")?;
    let chunk = vec![b'x'; 16 * 1024];
    for _ in 0..128 {
        if file.write_all(&chunk).is_err() {
            process::exit(3);
        }
    }
    process::exit(4);
}
fn run_nofile(token: &str) -> io::Result<()> {
    let mut result = File::create(RESULT)?;
    let mut files = Vec::new();
    let mut opened = 0usize;
    let mut error = None;
    for index in 0..1000 {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(format!("/out/fd-{index}"))
        {
            Ok(file) => {
                files.push(file);
                opened += 1;
            }
            Err(failure) => {
                error = Some(failure.raw_os_error().unwrap_or(-1));
                break;
            }
        }
    }
    drop(files);
    let code = error.unwrap_or(-1);
    write!(
        result,
        "token={token}\nmode=nofile\nopened={opened}\nerror={}\nerrno={code}\n",
        if code == 24 {
            "TooManyOpenFiles"
        } else {
            "other"
        }
    )?;
    if code == 24 {
        Ok(())
    } else {
        Err(io::Error::other("nofile limit not observed"))
    }
}
fn child_args(mode: &str, token: &str) -> Vec<String> {
    vec![
        mode.to_owned(),
        token.to_owned(),
        "-".to_owned(),
        "-".to_owned(),
        "-".to_owned(),
        "0".to_owned(),
        "-".to_owned(),
    ]
}
fn spawn_child(
    exe: &std::ffi::OsStr,
    mode: &str,
    token: &str,
    new_group: bool,
) -> io::Result<Child> {
    let mut command = Command::new(exe);
    command
        .args(child_args(mode, token))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if new_group {
        command.process_group(0);
    }
    command.spawn()
}
fn run_descendants(token: &str) -> io::Result<()> {
    let exe = env::args_os()
        .next()
        .unwrap_or_else(|| "/app/fixture".into());
    let normal = spawn_child(&exe, "linger", token, false)?;
    let escaped = spawn_child(&exe, "grandchild", token, true)?;
    write_result(
        token,
        &format!(
            "mode=descendants\nstarted=1\ndescendants=3\npids={},{}\n",
            normal.id(),
            escaped.id()
        ),
    )?;
    sleep_forever()
}
fn run_grandchild(token: &str) -> io::Result<()> {
    let exe = env::args_os()
        .next()
        .unwrap_or_else(|| "/app/fixture".into());
    let child = spawn_child(&exe, "linger", token, false)?;
    fs::write(
        "/out/escaped-tree",
        format!("parent={}\nchild={}\n", process::id(), child.id()),
    )?;
    sleep_forever()
}
fn run_linger(token: &str) -> io::Result<()> {
    write_result(token, "mode=linger\nstarted=1\n")?;
    sleep_forever()
}
fn run_exit(token: &str) -> io::Result<()> {
    write_result(token, "mode=exit\n")?;
    process::exit(7);
}
fn run_symlink_result() -> io::Result<()> {
    let _ = fs::remove_file(RESULT);
    fs::write("/out/other", "other")?;
    std::os::unix::fs::symlink("/out/other", RESULT)?;
    Ok(())
}
fn run_bad_token() -> io::Result<()> {
    write_result("wrong-token", "mode=bad-token\n")
}
fn sleep_forever() -> io::Result<()> {
    loop {
        thread::sleep(Duration::from_millis(50));
    }
}
