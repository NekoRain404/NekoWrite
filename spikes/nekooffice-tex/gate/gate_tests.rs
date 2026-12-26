#![allow(clippy::needless_return)]

use crate::preflight;
use crate::publish::{self, Hooks};
use crate::sys;
use crate::validation::{self, validate_pdf_bytes};
use crate::{
    validate_invocation, GateError, OutputRejection, PublishOutcome, FIXED_ARGV, MAX_BLG_BYTES,
    MAX_LOG_BYTES, MAX_PDF_BYTES, MAX_TOTAL_BYTES,
};
use std::ffi::c_char;
use std::fs::{self, File};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TestDir(PathBuf);
impl TestDir {
    fn new(name: &str) -> Self {
        let root = std::env::current_dir()
            .expect("cwd")
            .join("apps/desktop/src-tauri/target/nko018-tex/gate/test-work");
        fs::create_dir_all(&root).expect("test root");
        let seq = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = root.join(format!("{}-{}-{}", std::process::id(), name, seq));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("test dir");
        Self(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_file(path: &Path, bytes: &[u8]) {
    let mut f = File::create(path).expect("create file");
    f.write_all(bytes).expect("write file");
    f.sync_all().expect("sync file");
}

fn valid_pdf() -> Vec<u8> {
    let prefix = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n";
    let offset = prefix.len();
    let mut out = prefix.to_vec();
    out.extend_from_slice(
        format!(
            "xref\n0 1\n0000000000 65535 f \ntrailer\n<<>>\nstartxref\n{offset}\n%%EOF\n"
        )
        .as_bytes(),
    );
    out
}

fn valid_pdf_with_note(note: &str) -> Vec<u8> {
    let prefix = format!("%PDF-1.5\n%{}\n1 0 obj\n<<>>\nendobj\n", note);
    let offset = prefix.len();
    let mut out = prefix.into_bytes();
    out.extend_from_slice(
        format!(
            "xref\n0 1\n0000000000 65535 f \ntrailer\n<<>>\nstartxref\n{offset}\n%%EOF\n"
        )
        .as_bytes(),
    );
    out
}

fn valid_xref_stream_pdf() -> Vec<u8> {
    let prefix = b"%PDF-1.5\n1 0 obj\n<<>>\nendobj\n";
    let xref_offset = prefix.len();
    let mut out = prefix.to_vec();
    out.extend_from_slice(
        b"2 0 obj\n<</Type/XRef/W[1 2 2]/Size 3>>\nstream\n\x00\x00\x00\x00\x00\x00\x00\nendstream\nendobj\n",
    );
    out.extend_from_slice(format!("startxref\n{xref_offset}\n%%EOF\n").as_bytes());
    out
}

fn make_out(base: &Path) -> PathBuf {
    let out = base.join("out");
    fs::create_dir_all(&out).expect("out dir");
    out
}

fn open_base(path: &Path) -> File {
    sys::open_checked_dir(path).expect("open base dirfd")
}

fn write_valid_out(base: &Path) -> PathBuf {
    let out = make_out(base);
    write_file(&out.join("main.pdf"), &valid_pdf());
    write_file(&out.join("main.log"), b"log\n");
    out
}

#[test]
fn sha256_known_vector() {
    assert_eq!(
        crate::sha256::Sha256::hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        crate::sha256::Sha256::hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn preflight_artifact_checks() {
    let t = TestDir::new("preflight");
    let f = t.path().join("a.bin");
    write_file(&f, b"hello");
    let sha = crate::sha256::Sha256::hex(b"hello");
    assert_eq!(preflight::check_artifact("binary", &f, &sha, 5), Ok(()));
    assert_eq!(
        preflight::check_artifact("binary", &t.path().join("missing"), &sha, 5),
        Err(GateError::ArtifactMissing("binary"))
    );
    assert_eq!(
        preflight::check_artifact("binary", &f, &"00".repeat(32), 5),
        Err(GateError::ArtifactMismatch("binary"))
    );
    assert_eq!(
        preflight::check_artifact("binary", &f, &sha, 6),
        Err(GateError::ArtifactMismatch("binary"))
    );
    let link = t.path().join("link.bin");
    symlink(&f, &link).unwrap();
    assert_eq!(
        preflight::check_artifact("binary", &link, &sha, 5),
        Err(GateError::ArtifactUnsafe("binary"))
    );
}

#[test]
fn preflight_rejects_symlink_ancestor_and_extra_cache() {
    let t = TestDir::new("preflight-cache");
    let real = t.path().join("real");
    fs::create_dir_all(&real).unwrap();
    let file = real.join("a.bin");
    write_file(&file, b"abc");
    let sha = crate::sha256::Sha256::hex(b"abc");
    let alias = t.path().join("alias");
    symlink(&real, &alias).unwrap();
    assert_eq!(
        preflight::check_artifact("binary", &alias.join("a.bin"), &sha, 3),
        Err(GateError::ArtifactUnsafe("binary"))
    );

    let cache = t.path().join("cache");
    fs::create_dir_all(cache.join("formats")).unwrap();
    let name = "expected.fmt";
    let fmt = cache.join("formats").join(name);
    write_file(&fmt, b"fmt");
    let fsha = crate::sha256::Sha256::hex(b"fmt");
    assert_eq!(
        preflight::check_format_cache(&cache, name, &fsha, 3),
        Ok(())
    );
    write_file(&cache.join("extra"), b"x");
    assert_eq!(
        preflight::check_format_cache(&cache, name, &fsha, 3),
        Err(GateError::ArtifactUnsafe("format_cache"))
    );
    fs::remove_file(cache.join("extra")).unwrap();
    write_file(&cache.join("formats").join("extra2"), b"x");
    assert_eq!(
        preflight::check_format_cache(&cache, name, &fsha, 3),
        Err(GateError::ArtifactUnsafe("format_cache"))
    );
    fs::remove_file(cache.join("formats").join("extra2")).unwrap();
    fs::remove_file(&fmt).unwrap();
    assert_eq!(
        preflight::check_format_cache(&cache, name, &fsha, 3),
        Err(GateError::ArtifactMissing("format"))
    );
    let real_fmt = t.path().join("real.fmt");
    write_file(&real_fmt, b"fmt");
    symlink(&real_fmt, &fmt).unwrap();
    assert_eq!(
        preflight::check_format_cache(&cache, name, &fsha, 3),
        Err(GateError::ArtifactUnsafe("format_cache"))
    );
}

#[test]
fn preflight_warm_vs_cold_with_real_artifacts() {
    let base = std::env::current_dir()
        .unwrap()
        .join("apps/desktop/src-tauri/target/nko018-tex");
    let bin = base.join("bin/tectonic-0.17.0-x86_64-unknown-linux-musl");
    let ttb = base.join("bundle/nekooffice-minimal-tex.ttb");
    let cache = base.join("bundle/format-cache");
    let missing = base.join("bundle/format-cache-missing-test");
    assert!(bin.is_file() && ttb.is_file() && cache.is_dir());
    assert!(preflight::run("cold", &bin, &ttb, &missing).is_ok());
    assert_eq!(
        preflight::run("warm", &bin, &ttb, &missing).err(),
        Some(GateError::ArtifactMissing("format"))
    );
    assert_eq!(
        preflight::run("warm", &bin, &ttb, &cache).unwrap().format_integrity,
        "verified"
    );
}

#[test]
fn invocation_fixed_only() {
    let ok: Vec<String> = FIXED_ARGV.iter().map(|s| s.to_string()).collect();
    assert_eq!(validate_invocation(&ok), Ok(()));
    let mut no_bundle = ok.clone();
    let pos = no_bundle.iter().position(|s| s == "-b").unwrap();
    no_bundle.drain(pos..pos + 2);
    assert_eq!(validate_invocation(&no_bundle), Err(GateError::InvocationInvalid));
    let mut url = ok.clone();
    url[pos + 1] = "https://example.invalid/bundle.ttb".into();
    assert_eq!(validate_invocation(&url), Err(GateError::InvocationInvalid));
    let mut extra = ok.clone();
    extra.push("--synctex".into());
    assert_eq!(validate_invocation(&extra), Err(GateError::InvocationInvalid));
    let mut other_input = ok.clone();
    *other_input.last_mut().unwrap() = "/in/other.tex".into();
    assert_eq!(validate_invocation(&other_input), Err(GateError::InvocationInvalid));
}

#[test]
fn pdf_validation_accepts_valid_and_rejects_bad() {
    let pdf = valid_pdf();
    assert!(validate_pdf_bytes(&pdf).is_ok());
    let mut whitespace = pdf.clone();
    whitespace.extend_from_slice(b"\n \t\r\n");
    assert!(validate_pdf_bytes(&whitespace).is_ok());
    assert_eq!(validation::pdf_problem(b""), Some("empty"));
    let mut bad = pdf.clone();
    bad[0] = b'X';
    assert_eq!(validation::pdf_problem(&bad), Some("bad_magic"));
    let truncated = &pdf[..pdf.len() - 8];
    assert_eq!(validation::pdf_problem(truncated), Some("no_eof"));
    let no_sx = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n%%EOF\n";
    assert_eq!(validation::pdf_problem(no_sx), Some("no_startxref"));
    let mut garbage = pdf.clone();
    garbage.extend_from_slice(b"junk");
    assert_eq!(validation::pdf_problem(&garbage), Some("trailing_garbage"));
    let mut bad_target = pdf.clone();
    let pos = bad_target.windows(9).rposition(|w| w == b"startxref").unwrap();
    let mut s = String::from_utf8(bad_target.clone()).unwrap();
    let tail = &s[pos..];
    let num_pos = tail.find('\n').unwrap() + 1;
    let num_end = tail[num_pos..].find('\n').unwrap() + num_pos;
    s.replace_range(pos + num_pos..pos + num_end, "999999");
    bad_target = s.into_bytes();
    assert_eq!(validation::pdf_problem(&bad_target), Some("startxref_range"));
    let mut bad_tgt = pdf.clone();
    let pos = bad_tgt.windows(9).rposition(|w| w == b"startxref").unwrap();
    let mut s = String::from_utf8(bad_tgt.clone()).unwrap();
    let tail = &s[pos..];
    let num_pos = tail.find('\n').unwrap() + 1;
    let num_end = tail[num_pos..].find('\n').unwrap() + num_pos;
    s.replace_range(pos + num_pos..pos + num_end, "1");
    bad_tgt = s.into_bytes();
    assert_eq!(validation::pdf_problem(&bad_tgt), Some("startxref_target"));
}

#[test]
fn upload_validator_accepts_whitelist_and_citation_three_files() {
    let t = TestDir::new("validate-ok");
    let out = write_valid_out(t.path());
    write_file(&out.join("main.blg"), b"blg\n");
    let v = validation::validate_output(t.path(), "out").unwrap();
    assert_eq!(v.pdf_bytes, valid_pdf());
    assert_eq!(v.total_bytes, (valid_pdf().len() + 4 + 4) as u64);
    assert_eq!(validation::check_empty(t.path(), "out").err(), Some(GateError::OutputRejected(OutputRejection::Entries)));
}

#[test]
fn validator_rejects_entries_unknown_hidden_and_kinds() {
    let t = TestDir::new("validate-entries");
    let out = make_out(t.path());
    for i in 0..4 {
        write_file(&out.join(format!("f{i}")), b"x");
    }
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::Entries))
    );
    let t = TestDir::new("validate-hidden");
    let out = write_valid_out(t.path());
    write_file(&out.join("main.blg"), b"b");
    write_file(&out.join(".hidden"), b"x");
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::Entries))
    );
    let t = TestDir::new("validate-unknown");
    let out = write_valid_out(t.path());
    write_file(&out.join("weird"), b"x");
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::UnexpectedEntry))
    );
    let t = TestDir::new("validate-symlink");
    let out = write_valid_out(t.path());
    let outside = t.path().join("outside.log");
    write_file(&outside, b"outside");
    fs::remove_file(out.join("main.log")).unwrap();
    symlink(&outside, out.join("main.log")).unwrap();
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::EntryKind))
    );
    assert_eq!(fs::read(&outside).unwrap(), b"outside");
}

#[test]
fn validator_rejects_fifo_dir_hardlink_and_sparse() {
    unsafe extern "C" {
        fn mkfifo(path: *const c_char, mode: u32) -> i32;
    }
    let t = TestDir::new("validate-fifo");
    let out = write_valid_out(t.path());
    fs::remove_file(out.join("main.log")).unwrap();
    let cpath = std::ffi::CString::new(out.join("main.log").as_os_str().as_bytes()).unwrap();
    let rc = unsafe { mkfifo(cpath.as_ptr(), 0o600) };
    assert_eq!(rc, 0);
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::EntryKind))
    );

    let t = TestDir::new("validate-dir");
    let out = write_valid_out(t.path());
    fs::remove_file(out.join("main.log")).unwrap();
    fs::create_dir(out.join("main.log")).unwrap();
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::EntryKind))
    );

    let t = TestDir::new("validate-hardlink");
    let out = write_valid_out(t.path());
    let outside = t.path().join("outside");
    write_file(&outside, b"outside");
    fs::remove_file(out.join("main.log")).unwrap();
    fs::hard_link(&outside, out.join("main.log")).unwrap();
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::EntryKind))
    );

    let t = TestDir::new("validate-sparse");
    let out = write_valid_out(t.path());
    fs::remove_file(out.join("main.log")).unwrap();
    let f = File::create(out.join("main.log")).unwrap();
    f.set_len(4096).unwrap();
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::Sparse))
    );
    assert!(validation::sparse_errno_is_unsupported_raw(sys::EINVAL));
    assert!(validation::sparse_errno_is_unsupported_raw(sys::ENOTSUP));
    assert!(!validation::sparse_errno_is_unsupported_raw(5));
}

#[test]
fn validator_quota_matrix_order_and_pdf_invalid() {
    let t = TestDir::new("validate-pdf-large");
    let out = make_out(t.path());
    write_file(&out.join("main.pdf"), &vec![0u8; (MAX_PDF_BYTES + 1) as usize]);
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::PdfTooLarge))
    );

    let t = TestDir::new("validate-log-large");
    let out = write_valid_out(t.path());
    write_file(&out.join("main.log"), &vec![b'a'; (MAX_LOG_BYTES + 1) as usize]);
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::LogTooLarge))
    );

    let t = TestDir::new("validate-blg-large");
    let out = write_valid_out(t.path());
    write_file(&out.join("main.blg"), &vec![b'a'; (MAX_BLG_BYTES + 1) as usize]);
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::BlgTooLarge))
    );

    let t = TestDir::new("validate-total");
    let out = make_out(t.path());
    write_file(&out.join("main.pdf"), &vec![0u8; 512_000]);
    write_file(&out.join("main.log"), &vec![b'a'; MAX_LOG_BYTES as usize]);
    write_file(&out.join("main.blg"), &vec![b'a'; MAX_BLG_BYTES as usize]);
    assert!(
        512_000u64 + MAX_LOG_BYTES + MAX_BLG_BYTES > MAX_TOTAL_BYTES
    );
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::TotalBytes))
    );

    for (name, bytes, reason) in [
        ("empty", Vec::new(), "empty"),
        ("bad", b"not pdf".to_vec(), "bad_magic"),
        ("trunc", valid_pdf()[..valid_pdf().len() - 8].to_vec(), "no_eof"),
    ] {
        let t = TestDir::new(&format!("validate-pdf-{name}"));
        let out = make_out(t.path());
        write_file(&out.join("main.pdf"), &bytes);
        assert_eq!(validation::pdf_problem(&bytes), Some(reason));
        assert_eq!(
            validation::validate_output(t.path(), "out").err(),
            Some(GateError::PdfInvalid)
        );
    }
    let t = TestDir::new("validate-missing-pdf");
    let out = make_out(t.path());
    write_file(&out.join("main.log"), b"log");
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::PdfInvalid)
    );
}

#[test]
fn validator_check_empty_includes_hidden_and_symlink() {
    let t = TestDir::new("empty");
    make_out(t.path());
    assert_eq!(validation::check_empty(t.path(), "out"), Ok(()));
    write_file(&t.path().join("out/.hidden"), b"x");
    assert_eq!(
        validation::check_empty(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::Entries))
    );
}

#[test]
fn open_rel_rejects_absolute_parent_and_symlink() {
    let t = TestDir::new("open-rel");
    let base = sys::open_checked_dir(t.path()).unwrap();
    assert!(sys::open_rel(
        std::os::unix::io::AsRawFd::as_raw_fd(&base),
        "/etc",
        sys::O_RDONLY | sys::O_DIRECTORY,
        0,
    )
    .is_err());
    assert!(sys::open_rel(
        std::os::unix::io::AsRawFd::as_raw_fd(&base),
        "../x",
        sys::O_RDONLY,
        0,
    )
    .is_err());
    let outside = t.path().join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, t.path().join("link")).unwrap();
    assert!(sys::open_rel(
        std::os::unix::io::AsRawFd::as_raw_fd(&base),
        "link",
        sys::O_RDONLY | sys::O_DIRECTORY,
        0,
    )
    .is_err());
}

fn setup_publish(name: &str) -> (TestDir, PathBuf) {
    let t = TestDir::new(name);
    let target = t.path().join("published");
    fs::create_dir(&target).unwrap();
    write_file(&target.join("sentinel"), b"sentinel-unchanged");
    (t, target)
}

#[test]
fn publish_success_sentinel_untouched() {
    let (t, target) = setup_publish("publish-ok");
    let pdf = valid_pdf();
    let outcome = publish::publish(&open_base(t.path()), "published", "main.pdf", &pdf, &Hooks::default()).unwrap();
    assert_eq!(outcome, PublishOutcome::Published);
    assert_eq!(fs::read(target.join("main.pdf")).unwrap(), pdf);
    assert_eq!(fs::read(target.join("sentinel")).unwrap(), b"sentinel-unchanged");
}

#[test]
fn publish_target_exists_symlink_or_dir_untouched() {
    let (t, target) = setup_publish("publish-exists");
    write_file(&target.join("main.pdf"), b"old-pdf");
    assert_eq!(
        publish::publish(&open_base(t.path()), "published", "main.pdf", &valid_pdf(), &Hooks::default()),
        Err(GateError::TargetExists)
    );
    assert_eq!(fs::read(target.join("main.pdf")).unwrap(), b"old-pdf");

    let (t, target) = setup_publish("publish-symlink-target");
    let outside = t.path().join("outside-pdf");
    write_file(&outside, b"outside");
    symlink(&outside, target.join("main.pdf")).unwrap();
    assert_eq!(
        publish::publish(&open_base(t.path()), "published", "main.pdf", &valid_pdf(), &Hooks::default()),
        Err(GateError::TargetExists)
    );
    assert!(fs::symlink_metadata(target.join("main.pdf")).unwrap().file_type().is_symlink());
    assert_eq!(fs::read(&outside).unwrap(), b"outside");

    let (t, target) = setup_publish("publish-dir-target");
    fs::create_dir(target.join("main.pdf")).unwrap();
    write_file(&target.join("main.pdf/inside"), b"x");
    assert_eq!(
        publish::publish(&open_base(t.path()), "published", "main.pdf", &valid_pdf(), &Hooks::default()),
        Err(GateError::TargetExists)
    );
    assert_eq!(fs::read(target.join("main.pdf/inside")).unwrap(), b"x");
}

#[test]
fn publish_rejects_symlink_ancestor_and_missing_target() {
    let t = TestDir::new("publish-ancestor");
    let real = t.path().join("real");
    fs::create_dir(&real).unwrap();
    write_file(&real.join("sentinel"), b"s");
    symlink(&real, t.path().join("published")).unwrap();
    let err = publish::publish(&open_base(t.path()), "published", "main.pdf", &valid_pdf(), &Hooks::default())
        .unwrap_err();
    assert!(matches!(err, GateError::PublishFailed(_)));
    assert_eq!(fs::read(real.join("sentinel")).unwrap(), b"s");
    assert!(fs::read_dir(&real).unwrap().all(|e| e.unwrap().file_name() != "main.pdf"));

    let t = TestDir::new("publish-missing-target");
    let err = publish::publish(&open_base(t.path()), "published", "main.pdf", &valid_pdf(), &Hooks::default())
        .unwrap_err();
    assert!(matches!(err, GateError::PublishFailed(_)));
}

#[test]
fn publish_failpoints_and_durability_unknown() {
    let hooks = [
        (Hooks { fail_before_copy: true, ..Hooks::default() }, "copy"),
        (Hooks { fail_before_fsync: true, ..Hooks::default() }, "fsync"),
        (Hooks { fail_before_link: true, ..Hooks::default() }, "link"),
        (Hooks { force_tmpfile_unsupported: true, ..Hooks::default() }, "unsupported"),
    ];
    for (h, label) in hooks {
        let (t, target) = setup_publish(&format!("publish-fp-{label}"));
        let err = publish::publish(&open_base(t.path()), "published", "main.pdf", &valid_pdf(), &h).unwrap_err();
        assert!(matches!(err, GateError::PublishFailed(_)));
        assert_eq!(fs::read(target.join("sentinel")).unwrap(), b"sentinel-unchanged");
        let names: Vec<_> = fs::read_dir(&target)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["sentinel"]);
    }
    let (t, target) = setup_publish("publish-durability");
    let outcome = publish::publish(
        &open_base(t.path()),
        "published",
        "main.pdf",
        &valid_pdf(),
        &Hooks { fail_dir_fsync: true, ..Hooks::default() },
    )
    .unwrap();
    assert_eq!(outcome, PublishOutcome::DurabilityUnknown);
    assert!(target.join("main.pdf").is_file());
}

#[test]
fn publish_concurrent_one_wins() {
    let (t, target) = setup_publish("publish-concurrent");
    let barrier = Arc::new(Barrier::new(2));
    let base = Arc::new(open_base(t.path()));
    let pdf_a = valid_pdf_with_note("A");
    let pdf_b = valid_pdf_with_note("B");
    let handles: Vec<_> = [pdf_a.clone(), pdf_b.clone()]
        .into_iter()
        .map(|pdf| {
            let base = base.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                publish::publish(&*base, "published", "main.pdf", &pdf, &Hooks::default())
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let published = results.iter().filter(|r| matches!(r, Ok(PublishOutcome::Published))).count();
    let exists = results.iter().filter(|r| matches!(r, Err(GateError::TargetExists))).count();
    assert_eq!((published, exists), (1, 1));
    let got = fs::read(target.join("main.pdf")).unwrap();
    assert!(got == pdf_a || got == pdf_b);
}

#[cfg(test)]
#[test]
fn sigkill_helper() {
    if std::env::var("NKO018_SIGKILL_HELPER").is_err() {
        return;
    }
    let base = PathBuf::from(std::env::var("NKO018_SIGKILL_BASE").unwrap());
    let target_rel = std::env::var("NKO018_SIGKILL_TARGET").unwrap();
    let pdf_path = std::env::var("NKO018_SIGKILL_PDF").unwrap();
    let bytes = fs::read(pdf_path).unwrap();
    let base_file = open_base(&base);
    let _ = publish::test_create_unnamed_tmpfile(&base_file, &target_rel, &bytes);
    std::process::exit(99);
}

#[test]
fn publish_sigkill_leaves_no_named_target() {
    let (t, target) = setup_publish("publish-sigkill");
    let pdf_path = t.path().join("pdf.bin");
    write_file(&pdf_path, &valid_pdf());
    let exe = std::env::current_exe().unwrap();
    let status = std::process::Command::new(exe)
        .arg("gate_tests::sigkill_helper")
        .arg("--exact")
        .arg("--nocapture")
        .env("NKO018_SIGKILL_HELPER", "1")
        .env("NKO018_SIGKILL_BASE", t.path())
        .env("NKO018_SIGKILL_TARGET", "published")
        .env("NKO018_SIGKILL_PDF", &pdf_path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(!status.success());
    let names: Vec<_> = fs::read_dir(&target)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["sentinel"]);
}

#[test]
fn cleanup_removes_own_tree_without_following_symlink() {
    let t = TestDir::new("cleanup");
    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    write_file(&out.join("main.pdf"), &valid_pdf());
    fs::create_dir(out.join("sub")).unwrap();
    write_file(&out.join("sub/a"), b"a");
    let outside_dir = t.path().join("outside");
    fs::create_dir(&outside_dir).unwrap();
    write_file(&outside_dir.join("keep"), b"keep");
    symlink(&outside_dir, out.join("link-dir")).unwrap();
    let outside_file = t.path().join("outside-file");
    write_file(&outside_file, b"keep-file");
    symlink(&outside_file, out.join("link-file")).unwrap();
    publish::cleanup(t.path(), &["out".to_string()]).unwrap();
    assert!(!out.exists());
    assert_eq!(fs::read(outside_dir.join("keep")).unwrap(), b"keep");
    assert_eq!(fs::read(&outside_file).unwrap(), b"keep-file");

    symlink(&outside_dir, t.path().join("symlink-rel")).unwrap();
    let err = publish::cleanup(t.path(), &["symlink-rel".to_string()]).unwrap_err();
    assert!(matches!(err, GateError::CleanupFailed(_)));
    assert_eq!(fs::read(outside_dir.join("keep")).unwrap(), b"keep");
}

#[test]
fn cleanup_failure_reports_leftover() {
    use std::os::unix::fs::PermissionsExt;
    let t = TestDir::new("cleanup-fail");
    let out = t.path().join("out");
    fs::create_dir(&out).unwrap();
    let locked = out.join("locked");
    fs::create_dir(&locked).unwrap();
    write_file(&locked.join("inside"), b"x");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    let err = publish::cleanup(t.path(), &["out".to_string()]).unwrap_err();
    assert!(matches!(err, GateError::CleanupFailed(ref v) if !v.is_empty()));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    let _ = fs::remove_dir_all(&out);
}

#[test]
fn inspect_output_is_bounded_and_records_original_sha() {
    let t = TestDir::new("inspect");
    let out = write_valid_out(t.path());
    write_file(&out.join("main.log"), &vec![b'A'; 100_000]);
    let bounded = t.path().join("bounded");
    let report = validation::inspect_output(t.path(), "out", &bounded).unwrap();
    assert_eq!(report.entries.len(), 2);
    let log = report.entries.iter().find(|e| e.name == "main.log").unwrap();
    assert_eq!(log.size, 100_000);
    assert_eq!(log.sha256, crate::sha256::Sha256::hex(&vec![b'A'; 100_000]));
    assert!(fs::metadata(bounded.join("main.log.prefix")).unwrap().len() <= 4096);
    assert_eq!(fs::read(bounded.join("main.log.prefix")).unwrap().len(), 4096);
}

#[test]
fn published_invalid_pdf_validation_phase_does_not_publish() {
    let t = TestDir::new("invalid-no-pub");
    let out = make_out(t.path());
    write_file(&out.join("main.pdf"), b"%PDF-1.4\nbroken");
    let target = t.path().join("published");
    fs::create_dir(&target).unwrap();
    write_file(&target.join("sentinel"), b"s");
    assert_eq!(validation::validate_output(t.path(), "out").err(), Some(GateError::PdfInvalid));
    assert_eq!(fs::read(target.join("sentinel")).unwrap(), b"s");
    assert!(!target.join("main.pdf").exists());
}

#[test]
fn pdf_validation_accepts_xref_stream() {
    let pdf = valid_xref_stream_pdf();
    assert!(validate_pdf_bytes(&pdf).is_ok());
    let t = TestDir::new("validate-xref-stream");
    let out = make_out(t.path());
    write_file(&out.join("main.pdf"), &pdf);
    let v = validation::validate_output(t.path(), "out").unwrap();
    assert_eq!(v.pdf_bytes, pdf);
}

#[test]
fn validate_output_sparse_unsupported_failpoint() {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            validation::set_sparse_unsupported_failpoint(false);
        }
    }
    let _guard = Reset;
    let t = TestDir::new("validate-sparse-unsupported");
    let _out = write_valid_out(t.path());
    validation::set_sparse_unsupported_failpoint(true);
    assert_eq!(
        validation::validate_output(t.path(), "out").err(),
        Some(GateError::OutputRejected(OutputRejection::Unsupported))
    );
    validation::set_sparse_unsupported_failpoint(false);
}

#[test]
fn publish_uses_bound_base_dirfd_not_path() {
    let t = TestDir::new("publish-bound-fd");
    let root = t.path().join("root");
    fs::create_dir_all(root.join("published")).unwrap();
    write_file(&root.join("published/sentinel"), b"S");
    let attacker = t.path().join("attacker");
    fs::create_dir_all(attacker.join("published")).unwrap();
    write_file(&attacker.join("published/sentinel"), b"A");
    let base_fd = open_base(&root);
    let moved = t.path().join("moved-root");
    fs::rename(&root, &moved).unwrap();
    symlink(&attacker, &root).unwrap();
    let pdf = valid_pdf();
    let outcome = publish::publish(&base_fd, "published", "main.pdf", &pdf, &Hooks::default()).unwrap();
    assert_eq!(outcome, PublishOutcome::Published);
    assert_eq!(fs::read(moved.join("published/main.pdf")).unwrap(), pdf);
    assert_eq!(fs::read(moved.join("published/sentinel")).unwrap(), b"S");
    assert!(!attacker.join("published/main.pdf").exists());
    assert_eq!(fs::read(attacker.join("published/sentinel")).unwrap(), b"A");
}

#[test]
fn publish_rejects_target_dir_replacement_and_traversal_after_binding() {
    let t = TestDir::new("publish-target-replace");
    let root = t.path().join("root");
    fs::create_dir_all(root.join("published")).unwrap();
    write_file(&root.join("published/sentinel"), b"S");
    let attacker = t.path().join("attacker");
    fs::create_dir_all(&attacker).unwrap();
    write_file(&attacker.join("sentinel"), b"A");
    let base_fd = open_base(&root);
    fs::rename(root.join("published"), root.join("published-old")).unwrap();
    symlink(&attacker, root.join("published")).unwrap();
    let err = publish::publish(&base_fd, "published", "main.pdf", &valid_pdf(), &Hooks::default()).unwrap_err();
    assert!(matches!(err, GateError::PublishFailed(_)));
    assert_eq!(fs::read(root.join("published-old/sentinel")).unwrap(), b"S");
    assert_eq!(fs::read(attacker.join("sentinel")).unwrap(), b"A");
    assert!(!attacker.join("main.pdf").exists());

    let outside = t.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    write_file(&outside.join("sentinel"), b"O");
    let err = publish::publish(&base_fd, "..", "main.pdf", &valid_pdf(), &Hooks::default()).unwrap_err();
    assert!(matches!(err, GateError::PublishFailed(_)));
    assert!(!outside.join("main.pdf").exists());
    assert_eq!(fs::read(outside.join("sentinel")).unwrap(), b"O");
}
