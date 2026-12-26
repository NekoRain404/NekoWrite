// Helper run inside the real-worker sandbox to observe the policy directly.
// Std-only; prints key=value diagnostics, never prints secret content.
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::time::Duration;

unsafe extern "C" {
    fn unshare(flags: i32) -> i32;
}
const CLONE_NEWUSER: i32 = 0x1000_0000;

fn kind(error: &std::io::Error) -> String {
    format!("{:?}", error.kind()).to_lowercase()
}

fn result<T>(r: std::io::Result<T>) -> String {
    match r {
        Ok(_) => "ok".to_string(),
        Err(e) => format!("err:{}", kind(&e)),
    }
}

fn write_test(path: &str) -> String {
    match OpenOptions::new().write(true).create(true).truncate(true).open(path) {
        Ok(mut file) => match file.write_all(b"sandbox-probe") {
            Ok(()) => {
                let _ = fs::remove_file(path);
                "ok".to_string()
            }
            Err(e) => format!("err:{}", kind(&e)),
        },
        Err(e) => format!("err:{}", kind(&e)),
    }
}

fn read_test(path: &str) -> String {
    match fs::read(path) {
        Ok(bytes) => format!("ok:{}", bytes.len()),
        Err(e) => format!("err:{}", kind(&e)),
    }
}

fn exists(path: &str) -> bool {
    Path::new(path).exists()
}

fn proc_status(name: &str) -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix(name))
        .unwrap_or("")
        .trim()
        .to_string()
}

fn limit(name: &str) -> String {
    let text = fs::read_to_string("/proc/self/limits").unwrap_or_default();
    for line in text.lines() {
        if line.starts_with(name) {
            let rest = &line[name.len()..];
            let fields: Vec<&str> = rest.split_whitespace().collect();
            if fields.len() >= 2 {
                return format!("{}:{}", fields[0], fields[1]);
            }
        }
    }
    "unreadable".to_string()
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let (secret, port, host_pid) = match args.as_slice() {
        [s, p, h] => (s.clone(), p.parse::<u16>().unwrap_or(0), h.clone()),
        _ => {
            eprintln!("usage: sandbox_check <host_secret_path> <port> <host_pid>");
            std::process::exit(2);
        }
    };
    println!("uid={}", proc_status("Uid:"));
    println!("cwd={}", env::current_dir().map(|p| p.display().to_string()).unwrap_or_default());
    let mut keys: Vec<String> = env::vars().map(|(k, _)| k).collect();
    keys.sort();
    println!("env_keys={}", keys.join(","));
    println!("env_count={}", keys.len());
    println!("env_has_host_secret_key={}", env::var_os("NKO_SANDBOX_SECRET").is_some());
    println!("env_has_canary_text={}", keys.iter().any(|k| k.contains("CANARY")) || env::vars().any(|(_,v)| v.contains("NKO-SANDBOX-CANARY")));
    println!("secret_read={}", read_test(&secret));
    println!("host_pid_visible={}", exists(&format!("/proc/{host_pid}")));
    println!("cap_eff={}", proc_status("CapEff:"));
    println!("cap_prm={}", proc_status("CapPrm:"));
    println!("caps_zero={}", proc_status("CapEff:") == "0000000000000000" && proc_status("CapPrm:") == "0000000000000000");
    println!("no_new_privs={}", proc_status("NoNewPrivs:"));
    println!("seccomp={}", proc_status("Seccomp:"));
    println!("in_read={}", read_test("/in/input.docx"));
    println!("in_write={}", write_test("/in/write-test"));
    println!("program_read={}", read_test("/opt/lo/program/versionrc"));
    println!("program_write={}", write_test("/opt/lo/program/write-test"));
    println!("bundle_exists={}", exists("/bundle"));
    println!("bundle_write={}", write_test("/bundle/write-test"));
    println!("out_write={}", write_test("/out/helper-write.txt"));
    println!("tmp_write={}", write_test("/tmp/helper-write.txt"));
    println!("run_write={}", write_test("/run/helper-write.txt"));
    println!("profile_write={}", write_test("/profile/helper-write.txt"));
    println!("etc_exists={}", exists("/etc"));
    println!("usr_bin_exists={}", exists("/usr/bin"));
    println!("dev_shm_exists={}", exists("/dev/shm"));
    let mut root_entries: Vec<String> = fs::read_dir("/")
        .map(|it| {
            it.flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    root_entries.sort();
    println!("root_entries={}", root_entries.join(","));
    let mut dev_entries: Vec<String> = fs::read_dir("/dev")
        .map(|it| {
            it.flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    dev_entries.sort();
    println!("dev_entries={}", dev_entries.join(","));
    println!("limits_cpu={}", limit("Max cpu time"));
    println!("limits_as={}", limit("Max address space"));
    println!("limits_fsize={}", limit("Max file size"));
    println!("limits_nofile={}", limit("Max open files"));
    println!("limits_core={}", limit("Max core file size"));
    let nested = unsafe { unshare(CLONE_NEWUSER) };
    if nested == 0 {
        println!("nested_userns=ok");
    } else {
        let err = std::io::Error::last_os_error();
        println!("nested_userns=err:{}:{}", err.raw_os_error().unwrap_or(-1), kind(&err));
    }
    let net_dev = fs::read_to_string("/proc/net/dev").unwrap_or_default();
    let names: Vec<String> = net_dev
        .lines()
        .skip(2)
        .filter_map(|line| line.split(':').next().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    println!("net_dev={}", names.join(","));
    if port != 0 {
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let tcp = TcpStream::connect_timeout(&addr, Duration::from_millis(300));
        println!("tcp_host={}", result(tcp));
        let udp = UdpSocket::bind("127.0.0.1:0").and_then(|sock| sock.send_to(b"nko-sandbox", addr));
        match udp {
            Ok(bytes) => println!("udp_host=ok:{bytes}"),
            Err(e) => println!("udp_host=err:{}", kind(&e)),
        }
        let testnet: SocketAddr = ([203, 0, 113, 1], 9).into();
        let test = TcpStream::connect_timeout(&testnet, Duration::from_millis(150));
        println!("tcp_testnet={}", result(test));
    } else {
        println!("tcp_host=skipped");
    }
    let _ = io_stdout_flush();
    println!("DONE");
}

fn io_stdout_flush() -> std::io::Result<()> {
    std::io::stdout().flush()
}
