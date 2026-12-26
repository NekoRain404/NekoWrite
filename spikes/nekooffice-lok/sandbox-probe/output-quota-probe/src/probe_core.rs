// ely-lok-worker lifecycle Case + launch + /out inspection for the
// output-quota spike (hardened supervisor only; allow-clone BPF; hard4096).
use crate::bwrap::{Launched, Plan, RuntimeFile, launch, scan_token, status_text, wait_token_gone};
use crate::out_scan;
use crate::supervisor::{allow_clone_filter, new_dirs, prepare_hardened_mounts};
pub use crate::supervisor::{
    CaseDirs, enter_supervisor, err, runtime_mounts, sample_worker, sha256_host, verify_worker,
};
use crate::wire::{
    Conn, Reply, Unpack, VERSION, T_BUILD_ID, T_CLOSE_DOC, T_EXPORT_PDF, T_LOAD, T_OK, T_SAVE_AS,
    T_SHUTDOWN, expect_ok, file_url_of, pack_u64, parse_load, payload_for_export_pdf,
    payload_for_load, payload_for_save,
};
use std::env;
use std::fs;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::thread;
use std::time::{Duration, Instant};

pub const READY: &str = "ely-lok-worker: listening";
pub const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";
pub const EDIT_MARK: &str = "ElyQuotaEdit";
pub struct Case {
    pub dirs: CaseDirs,
    pub launched: Launched,
    pub conn: Option<Conn>,
    pub ready_line: String,
}

pub struct LaunchSpec<'a> {
    pub exec: &'a str,
    pub args: Vec<String>,
    pub cache: bool,
    pub limits: &'a str,
}

pub fn launch_case(
    workdir: &Path,
    name: &str,
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    runtime: &[RuntimeFile],
    spec: LaunchSpec<'_>,
    prepare: Option<&dyn Fn(&CaseDirs) -> io::Result<()>>,
) -> io::Result<Case> {
    let dirs = new_dirs(workdir, name)?;
    if let Some(prepare) = prepare {
        prepare(&dirs)?;
    }
    let tmpfs_bind = present_mounts(&dirs)?;
    let filter_bytes = allow_clone_filter();
    println!(
        "FILTER spec=AllowClone bytes={} insns={}",
        filter_bytes.len(),
        filter_bytes.len() / 8
    );
    let plan = Plan {
        runtime: runtime.to_vec(),
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![(worker.to_path_buf(), PathBuf::from("/app/ely-lok-worker"))],
        exec: spec.exec.into(),
        args: spec.args,
        input_dir: fixture_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        cache_dir: if spec.cache { Some(dirs.cache_dir.clone()) } else { None },
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: Some(filter_bytes),
        tmpfs_bind,
        home_in_profile: true,
    };
    let mut launched = launch(&plan, spec.limits, &dirs.log_path)?;
    let ready_line = launched.wait_ready(Duration::from_secs(20));
    Ok(Case {
        dirs,
        launched,
        conn: None,
        ready_line,
    })
}

fn present_mounts(dirs: &CaseDirs) -> io::Result<Option<PathBuf>> {
    Ok(Some(prepare_hardened_mounts(dirs)?))
}

impl Case {
    pub fn ready_ok(&self) -> bool {
        self.ready_line.trim() == READY
    }
    pub fn temp_host(&self) -> PathBuf {
        self.dirs.profile_dir.join("tmp").join(&self.dirs.endpoint)
    }
    pub fn socket_host(&self) -> PathBuf {
        self.dirs
            .runtime_dir
            .join("ely-office")
            .join(format!("{}.sock", self.dirs.endpoint))
    }
    fn connect(&mut self) -> io::Result<()> {
        let relative = PathBuf::from("runtime")
            .join("ely-office")
            .join(format!("{}.sock", self.dirs.endpoint));
        let old = env::current_dir()?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let result = loop {
            env::set_current_dir(&self.dirs.root)?;
            let attempt = UnixStream::connect(&relative);
            env::set_current_dir(&old)?;
            match attempt {
                Ok(stream) => break Ok(stream),
                Err(e) if Instant::now() < deadline => {
                    let _ = e;
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => break Err(e),
            }
        };
        self.conn = Some(Conn::new(result?)?);
        Ok(())
    }
    pub fn hello(&mut self, kernel_id: &str) -> io::Result<()> {
        let began = Instant::now();
        self.connect()?;
        let frame = self.conn.as_mut().expect("connected").hello(VERSION, kernel_id)?;
        if frame.0 != T_OK || frame.1 != 0 {
            let text = Unpack::new(&frame.2).str().unwrap_or_default();
            return err(format!("hello refused tag={} id={} text={text:?}", frame.0, frame.1));
        }
        let pid = Unpack::new(&frame.2).u64()?;
        self.launched.stdin.take();
        println!(
            "HANDSHAKE kernel_id={kernel_id} bwrap_child_pid={:?} worker_pid={pid} ms={}",
            self.launched.child_pid,
            began.elapsed().as_millis()
        );
        Ok(())
    }
    pub fn reply(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.conn
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?
            .reply(tag, payload)
    }
    pub fn build_id(&mut self) -> io::Result<()> {
        let t = Instant::now();
        let body = expect_ok(self.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
        let json = Unpack::new(&body).str()?;
        println!("BUILD_ID ms={} json={json}", t.elapsed().as_millis());
        if !json.contains(EXPECTED_BUILD)
            || !json.contains("\"ProductVersion\": \"26.2\"")
            || !json.contains("\"ElyLogMark\": \"1\"")
        {
            return err(format!("unexpected version info: {json}"));
        }
        Ok(())
    }
    pub fn load(&mut self, guest: &str) -> io::Result<(u64, usize)> {
        let t = Instant::now();
        let reply = self.reply(T_LOAD, &payload_for_load(&file_url_of(Path::new(guest)), ""))?;
        let (doc_id, kind) = parse_load(reply)?;
        let ms = t.elapsed().as_millis() as usize;
        println!("LOAD guest={guest} doc_id={doc_id} kind={kind} ms={ms}");
        Ok((doc_id, ms))
    }
    pub fn edit(&mut self, format: &str, doc_id: u64) -> io::Result<usize> {
        let t = Instant::now();
        let (command, values): (&str, Vec<&str>) = match format {
            "docx" => (
                "text.replace",
                vec![
                    "Detail 1.1",
                    "false",
                    "3",
                    "0",
                    "0",
                    "1",
                    "ElyQuotaEdit Detail 1.1",
                    "true",
                ],
            ),
            "xlsx" => ("cell.set", vec!["t!C3", EDIT_MARK]),
            "pptx" => ("notes.set", vec![EDIT_MARK, "0"]),
            other => return err(format!("unknown format {other}")),
        };
        expect_ok(
            self.reply(crate::wire::T_POST_UNO, &crate::wire::payload_for_uno(doc_id, command, &values))?,
            command,
        )?;
        let ms = t.elapsed().as_millis() as usize;
        println!("EDIT format={format} command={command} ms={ms}");
        Ok(ms)
    }
    pub fn save_request(&mut self, format: &str, doc_id: u64, guest: &str) -> io::Result<Reply> {
        self.reply(
            T_SAVE_AS,
            &payload_for_save(doc_id, &file_url_of(Path::new(guest)), format),
        )
    }
    pub fn save(&mut self, format: &str, doc_id: u64, guest: &str) -> io::Result<PathBuf> {
        let t = Instant::now();
        let reply = self.save_request(format, doc_id, guest)?;
        expect_ok(reply, "SAVE_AS")?;
        let host = self
            .dirs
            .out_dir
            .join(Path::new(guest).file_name().ok_or_else(|| io::Error::other("no save name"))?);
        let data = fs::read(&host)?;
        let zip = out_scan::zip_check(&data);
        println!(
            "SAVE format={format} host={} bytes={} zip={} zip_complete={} entries={} sha256={} ms={}",
            host.display(),
            data.len(),
            zip.magic_pk,
            zip.complete,
            zip.entries,
            sha256_host(&host),
            t.elapsed().as_millis()
        );
        if !zip.complete {
            return err(format!(
                "saved output incomplete/invalid: bytes={} magic={} eocd={}",
                data.len(),
                zip.magic_pk,
                zip.eocd
            ));
        }
        Ok(host)
    }
    pub fn export_pdf(&mut self, doc_id: u64, guest: &str) -> io::Result<PathBuf> {
        let t = Instant::now();
        let reply = self.reply(
            T_EXPORT_PDF,
            &payload_for_export_pdf(doc_id, &file_url_of(Path::new(guest))),
        )?;
        expect_ok(reply, "EXPORT_PDF")?;
        let host = self
            .dirs
            .out_dir
            .join(Path::new(guest).file_name().ok_or_else(|| io::Error::other("no pdf name"))?);
        let data = fs::read(&host)?;
        let (header, eof) = out_scan::pdf_check(&data);
        println!(
            "EXPORT_PDF guest={guest} host={} bytes={} sha256={} header_pdf={} eof_pdf={} complete={} ms={}",
            host.display(),
            data.len(),
            sha256_host(&host),
            header,
            eof,
            header && eof,
            t.elapsed().as_millis()
        );
        if !header || !eof || data.len() < 1000 {
            return err(format!("export pdf incomplete: bytes={}", data.len()));
        }
        Ok(host)
    }
    pub fn close(&mut self, doc_id: u64) -> io::Result<usize> {
        let mut payload = Vec::new();
        pack_u64(&mut payload, doc_id);
        let t = Instant::now();
        expect_ok(self.reply(T_CLOSE_DOC, &payload)?, "CLOSE_DOC")?;
        let ms = t.elapsed().as_millis() as usize;
        println!("CLOSE ms={ms}");
        Ok(ms)
    }
    pub fn shutdown(&mut self) -> io::Result<ExitStatus> {
        let t = Instant::now();
        let reply = self.reply(T_SHUTDOWN, &[])?;
        if let Reply::Err(text) = reply {
            let status = self.launched.wait_exit(Duration::from_secs(15));
            return err(format!(
                "shutdown refused: {text}; exit={:?}",
                status.map(|s| status_text(&s))
            ));
        }
        let status = self.launched.wait_exit(Duration::from_secs(30))?;
        println!("SHUTDOWN exit={} ms={}", status_text(&status), t.elapsed().as_millis());
        Ok(status)
    }
    pub fn cleanup(&self, label: &str) -> (Vec<u32>, bool, bool) {
        let left = scan_token(&self.dirs.endpoint);
        let socket = self.socket_host().exists();
        let temp = self.temp_host().exists();
        println!("CLEANUP {label} token_pids={left:?} socket_exists={socket} temp_exists={temp}");
        (left, socket, temp)
    }
    pub fn fail_cleanup(&mut self, label: &str, error: &io::Error) {
        if self.conn.is_some() {
            let _ = self.reply(T_SHUTDOWN, &[]);
        }
        let status = self.launched.wait_exit(Duration::from_secs(8));
        let left = scan_token(&self.dirs.endpoint);
        let socket_pre = self.socket_host().exists();
        let temp_pre = self.temp_host().exists();
        let _ = fs::remove_file(self.socket_host());
        if temp_pre {
            let _ = fs::remove_dir_all(self.temp_host());
        }
        println!(
            "FAIL {label} error={error} exit={:?} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} post_socket={} post_temp={}",
            status.map(|s| status_text(&s)),
            self.socket_host().exists(),
            self.temp_host().exists()
        );
    }
    /// Stop the worker (optional SHUTDOWN), wait for exit, remove supervisor-
    /// owned socket/temp, and print the cleanup facts. Does not touch /out:
    /// per the claim contract the supervisor never deletes spawned output.
    pub fn stop_and_cleanup(&mut self, label: &str, send_shutdown: bool) -> (String, Vec<u32>, bool) {
        if send_shutdown && self.conn.is_some() {
            let _ = self.reply(T_SHUTDOWN, &[]);
        }
        let status = self.launched.wait_exit(Duration::from_secs(10));
        let status_text_value = match &status {
            Ok(s) => status_text(s),
            Err(e) => format!("no_exit:{e}"),
        };
        let left = wait_token_gone(&self.dirs.endpoint, Duration::from_secs(2));
        let socket_pre = self.socket_host().exists();
        let temp_pre = self.temp_host().exists();
        let _ = fs::remove_file(self.socket_host());
        if temp_pre {
            let _ = fs::remove_dir_all(self.temp_host());
        }
        let socket_post = self.socket_host().exists();
        let temp_post = self.temp_host().exists();
        println!(
            "STOP_CLEANUP {label} status={status_text_value} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} post_socket={socket_post} post_temp={temp_post}"
        );
        (status_text_value, left, !temp_post && !socket_post)
    }
    pub fn log_tail(&self, label: &str, lines: usize) {
        let text = self.launched.log_text();
        let tail: Vec<&str> = text
            .lines()
            .rev()
            .take(lines)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let joined = tail.join(" | ");
        let total_chars = joined.chars().count();
        let shown: String = if total_chars > 1200 {
            joined.chars().skip(total_chars - 1200).collect()
        } else {
            joined
        };
        println!(
            "LOG {label} bytes={} tail_chars={total_chars} tail=...{shown}",
            text.len()
        );
    }
    pub fn log_markers(&self, label: &str) {
        let text = self.launched.log_text();
        let needles = [
            "Fatal exception",
            "Signal 25",
            "terminate called",
            "NotConnectedException",
            "write cache",
            "saveAs failed",
        ];
        let mut markers: Vec<String> = Vec::new();
        for line in text.lines() {
            if needles.iter().any(|needle| line.contains(needle)) {
                let trimmed = out_scan::truncate_rel(line.trim(), 180);
                if !markers.contains(&trimmed) {
                    markers.push(trimmed);
                }
                if markers.len() >= 8 {
                    break;
                }
            }
        }
        println!(
            "LOG_MARKERS {label} bytes={} lines={} markers={markers:?}",
            text.len(),
            text.lines().count()
        );
    }
}

pub fn inspect_out(
    dir: &Path,
    prefix: &str,
    label: &str,
    max_files: u64,
    max_total_bytes: u64,
) -> Result<out_scan::ScanSummary, out_scan::ScanError> {
    let out_cache = dir.join(".cache");
    println!(
        "OUT_INFO {prefix} label={label} path={} exists={} out_cache_exists={}",
        dir.display(),
        dir.exists(),
        out_cache.exists()
    );
    match out_scan::scan_out(dir, max_files, max_total_bytes) {
        Ok(summary) => {
            println!(
                "OUT_SCAN {prefix} label={label} file_count={} total_bytes={} dir_count={} out_cache_exists={} max_files={} max_total_bytes={} exceeded_files={} exceeded_bytes={} accepted={}",
                summary.file_count,
                summary.total_bytes,
                summary.dir_count,
                out_cache.exists(),
                summary.max_files,
                summary.max_total_bytes,
                summary.exceeded_files,
                summary.exceeded_bytes,
                summary.accepted()
            );
            for fact in &summary.files {
                let xattrs = out_scan::xattr_summary(&dir.join(&fact.rel));
                println!(
                    "OUT_FILE {prefix} label={label} rel={} bytes={} mode=0o{:04o} uid={} gid={} xattr={}",
                    fact.rel, fact.bytes, fact.mode, fact.uid, fact.gid, xattrs
                );
            }
            Ok(summary)
        }
        Err(error) => {
            println!("OUT_SCAN_ERROR {prefix} label={label} error={error}");
            Err(error)
        }
    }
}

pub fn kernel_id_of(instdir: &Path) -> io::Result<String> {
    Ok(fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string())
}

pub fn worker_args(endpoint: &str) -> Vec<String> {
    vec!["/opt/lo/program".into(), "/profile".into(), endpoint.to_string()]
}

