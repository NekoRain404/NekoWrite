//! Attachment store: the two ways an image gets into a vault (a base64 paste
//! and a native file picker), the name and size rules both share, and the
//! name-claiming write that publishes them.
//!
//! Both entry points end in [`publish_attachment`], which chooses a free name
//! inside the target directory and CLAIMS it with the create-only write from
//! [`crate::storage::atomic_write`] (roadmap 10.4 step 2). Choosing the name and
//! writing it are therefore one step: a name another writer takes in between is
//! reported as taken and the search simply goes on, instead of two callers
//! being handed the same path and one payload being lost.
//!
//! A picked path is intentionally outside the vault (that is the point of a
//! file picker), so only the DESTINATION is confined: the extension is
//! allowlisted, the size is capped, and the directory is resolved through
//! [`crate::domain::path_policy::resolve_within_rel`].
//!
//! It also owns the public preview allowlist ([`is_previewable_media`]) that
//! the `asset://` protocol serves. Import and preview are deliberately
//! different sets: PDF, video and audio may be shown in place, but the importer
//! still copies images only.

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use chrono::Local;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::domain::path_policy::{resolve_within, resolve_within_rel};
use crate::errors::fs_error;
use crate::storage::atomic_write::{create_new_bytes, CreateFileError};
use crate::storage::temp_files::unique_nonce;

/// Decode a standard-base64 attachment payload (frontend paste data).
pub fn decode_base64(data: &str) -> Result<Vec<u8>, String> {
    BASE64_STANDARD
        .decode(data.trim())
        .map_err(|e| format!("attachment data is not valid base64: {e}"))
}

/// Largest image the picker-based import accepts, mirroring the frontend's
/// `MAX_ATTACHMENT_BYTES` so both entry points agree on what "too large" means.
pub const MAX_IMPORT_BYTES: u64 = 10 * 1024 * 1024;

/// Image extensions the import path accepts. A native file picker is a user
/// gesture, but the picked path is still an arbitrary filesystem location, so
/// the set of things we are willing to copy into a vault stays closed: an
/// allowlist of image extensions, no executables, scripts or archives.
pub const IMPORT_IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "svg", "ico", "tiff", "tif",
];

/// Extensions the preview pane renders natively but the importer must not
/// accept: documents and audio/video are streamed to the webview's own viewers,
/// not copied into the vault the way a pasted image is. Kept as a second list
/// rather than merged into [`IMPORT_IMAGE_EXTENSIONS`] so `import_attachment`
/// and `save_attachment` stay image-only while the asset scope can still serve
/// the files the preview pane opens.
pub const PREVIEW_MEDIA_EXTENSIONS: &[&str] = &[
    "pdf", "mp4", "m4v", "webm", "ogv", "mov", "mp3", "wav", "ogg", "oga", "flac", "m4a", "aac",
    "opus",
];

/// Case-insensitive extension membership, shared by both allowlists so an
/// extension is normalized exactly one way (`.PDF` and `.png` are treated
/// alike, whichever list they belong to).
fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.contains(&e.to_ascii_lowercase().as_str()))
}

/// True when `path`'s extension is on the import allowlist (case-insensitive).
pub fn is_importable_image(path: &Path) -> bool {
    has_extension(path, IMPORT_IMAGE_EXTENSIONS)
}

/// True when `path` is something the preview pane can render: an importable
/// image, or one of the document/audio/video formats above.
///
/// This is the asset protocol's public allow-set, so it is the union of the two
/// lists rather than a separate third one: a format the editor embeds and a
/// format the preview pane opens should never drift apart.
pub fn is_previewable_media(path: &Path) -> bool {
    has_extension(path, IMPORT_IMAGE_EXTENSIONS) || has_extension(path, PREVIEW_MEDIA_EXTENSIONS)
}

/// Copy an image the user picked in the native dialog into the vault,
/// returning its vault-relative path.
///
/// Unlike [`save_attachment`] the bytes never round-trip through the frontend
/// as base64: the backend reads the source path directly and writes it into the
/// vault. That keeps a large photo from being encoded (≈4/3 the byte size),
/// shipped over IPC, decoded and written — and it means the file's real name
/// and extension are preserved instead of being re-derived from MIME type.
///
/// The source path is intentionally outside the vault (that is the point of a
/// file picker), so it is NOT passed through `resolve_within`. Instead the
/// destination is confined to the vault by [`resolve_within_rel`] exactly like
/// [`save_attachment`], the extension is allowlisted, and the size is capped.
pub fn import_attachment(vault_root: &str, source_path: &str, dir: &str) -> Result<String, String> {
    let source = Path::new(source_path);
    if !source.is_absolute() {
        return Err("picked file path must be absolute".into());
    }
    let metadata =
        std::fs::metadata(source).map_err(|e| fs_error("read the picked file", source, e))?;
    if !metadata.is_file() {
        return Err("picked path is not a file".into());
    }
    if !is_importable_image(source) {
        return Err("picked file is not a supported image".into());
    }
    if metadata.len() > MAX_IMPORT_BYTES {
        return Err(format!(
            "image is larger than the {} MB import limit",
            MAX_IMPORT_BYTES / (1024 * 1024)
        ));
    }
    let file_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "picked file has no usable name".to_string())?;
    // Reuses the same name sanitizer as the paste path, so an odd source name
    // can never steer the destination out of the target directory.
    let name = sanitize_attachment_name(file_name)?;

    let (dir_abs, dir_rel) = resolve_attachment_dir(vault_root, dir)?;
    std::fs::create_dir_all(&dir_abs).map_err(|e| fs_error("create the folder", &dir_abs, e))?;
    // Bound the READ, not just the `metadata` check above: the file can be
    // replaced or grown in between, and `fs::read` would then pull an unbounded
    // amount into memory on the strength of a length that was true a moment
    // ago. One byte past the limit is enough to detect it.
    let mut bytes = Vec::new();
    std::fs::File::open(source)
        .map_err(|e| fs_error("open the picked file", source, e))?
        .take(MAX_IMPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| fs_error("read the picked file", source, e))?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(format!(
            "image is larger than the {} MB import limit",
            MAX_IMPORT_BYTES / (1024 * 1024)
        ));
    }
    let unique = publish_attachment(&dir_abs, &name, &bytes)?;
    Ok(attachment_rel_path(&dir_rel, &unique))
}

/// `dir` value meaning "the vault root itself" — the mirror of `VAULT_ROOT_DIR`
/// in `platform/gateways/contracts.ts`, which is where the frontend reads it.
///
/// A destination AT the root has no directory part, and every spelling of "no
/// directory" already means the legacy layout below: `""`, `"."` and `"/"` all
/// normalize to the same empty string, so none of them can be borrowed to mean
/// the root. Slash-free on purpose, so the normalization leaves it alone.
pub const VAULT_ROOT_DIR: &str = ":vault-root:";

/// Where an attachment write lands: the resolved absolute directory, and the
/// vault-relative form the returned path is built from.
///
/// This is the ONE place that decides what `dir` means, so `save_attachment`
/// and `import_attachment` cannot drift apart on it: empty (or `"."`) is "no
/// directory was chosen" and gets the legacy `attachments/{YYYY-MM}` layout,
/// any other value is a vault-relative directory, and [`VAULT_ROOT_DIR`] is the
/// vault root.
fn resolve_attachment_dir(vault_root: &str, dir: &str) -> Result<(PathBuf, String), String> {
    // The path-confinement guard, and the root's own absolute path as well:
    // this is the resolved base every branch below stays inside.
    let base = resolve_within(vault_root, ".")?;
    let dir = dir.trim();
    if Path::new(dir).is_absolute() {
        return Err("attachment dir must be vault-relative".into());
    }
    if dir == VAULT_ROOT_DIR {
        return Ok((base, String::new()));
    }
    let dir = if dir.is_empty() || dir == "." {
        ""
    } else {
        dir.trim_matches('/')
    };
    if dir.is_empty() {
        let month = attachment_month_dir();
        let rel = format!("attachments/{month}");
        return Ok((resolve_within(vault_root, &rel)?, rel));
    }
    resolve_within_rel(vault_root, dir)
}

/// The path an attachment write answers with: the directory's vault-relative
/// form joined onto the name [`publish_attachment`] claimed. The root's
/// relative form is empty, and a bare `format!("{dir_rel}/{unique}")` leaves a
/// leading `/` there — an absolute path, which is not what a vault-relative
/// path is, and the exact shape a caller feeds back into markdown references.
fn attachment_rel_path(dir_rel: &str, unique: &str) -> String {
    if dir_rel.is_empty() {
        unique.to_string()
    } else {
        format!("{dir_rel}/{unique}")
    }
}

/// Reduce a pasted/typed attachment name to a bare `stem.ext` file name.
/// Path separators, `..` runs and extension-less names are rejected, so the
/// name can never steer the write out of the attachments directory.
pub fn sanitize_attachment_name(name: &str) -> Result<String, String> {
    let invalid = || "invalid attachment file name".to_string();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(invalid());
    }
    let path = Path::new(name);
    if path.file_name().and_then(|n| n.to_str()) != Some(name) {
        return Err(invalid());
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .ok_or_else(invalid)?;
    Ok(format!("{stem}.{ext}"))
}

/// Local-calendar month folder for new attachments (`YYYY-MM`).
fn attachment_month_dir() -> String {
    Local::now().format("%Y-%m").to_string()
}

/// How many `-<n>` (and then `-overflow-<n>`) names a new attachment may try
/// before it gives up, so the search cannot spin forever over a directory that
/// holds every candidate.
const ATTACHMENT_NAME_ATTEMPTS: u32 = 1000;

/// `stem.ext` for `n == 0`, `stem-<n>.ext` after that — the collision scheme
/// both attachment entry points promise. Mirrors Memoir's `unique_file_name`.
fn attachment_candidate(stem: &str, ext: &str, n: u32) -> String {
    if n == 0 {
        format!("{stem}.{ext}")
    } else {
        format!("{stem}-{n}.{ext}")
    }
}

/// Publish `bytes` under the first free name derived from `preferred` inside
/// `dir_abs`, returning the name it claimed.
///
/// The name is probed first (cheap, and in the ordinary case the first
/// candidate is free) and then CLAIMED by the create-only write: a name another
/// writer takes in between is reported as taken and the search simply goes on.
/// Choosing the name and writing it are therefore one step, which the previous
/// `unique_attachment_name` + `atomic_write_bytes` pair was not — two pastes of
/// the same file name in the same millisecond both picked `paste.png` and the
/// second overwrote the first, while both callers were handed the same path and
/// only one payload was ever readable.
fn publish_attachment(dir_abs: &Path, preferred: &str, bytes: &[u8]) -> Result<String, String> {
    let path = Path::new(preferred);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
    // `Ok(Some(name))` = claimed, `Ok(None)` = someone else has it.
    let claim = |candidate: String| match create_new_bytes(&dir_abs.join(&candidate), bytes) {
        Ok(()) => Ok(Some(candidate)),
        Err(CreateFileError::AlreadyExists) => Ok(None),
        Err(CreateFileError::Failed(message)) => Err(message),
    };

    for n in 0..ATTACHMENT_NAME_ATTEMPTS {
        let candidate = attachment_candidate(stem, ext, n);
        if !dir_abs.join(&candidate).exists() {
            if let Some(name) = claim(candidate)? {
                return Ok(name);
            }
        }
    }
    for n in 0..ATTACHMENT_NAME_ATTEMPTS {
        let candidate = if n == 0 {
            format!("{stem}-overflow.{ext}")
        } else {
            format!("{stem}-overflow-{n}.{ext}")
        };
        if !dir_abs.join(&candidate).exists() {
            if let Some(name) = claim(candidate)? {
                return Ok(name);
            }
        }
    }
    // A nonce makes the name unique in practice; it is still claimed rather
    // than assumed free, so even this last resort cannot overwrite anything.
    let candidate = format!("{stem}-overflow-{}.{ext}", unique_nonce());
    match claim(candidate)? {
        Some(name) => Ok(name),
        None => Err(format!(
            "could not find a free name for {preferred} in {}",
            crate::domain::path_policy::ipc_path(dir_abs)
        )),
    }
}

/// Decode and save a base64 image attachment, deduplicating name collisions
/// with `-<n>` suffixes, and return the vault-relative path (forward slashes)
/// for embedding in markdown.
///
/// When `dir` is non-empty it is treated as a vault-relative target directory
/// (e.g. `notes/foo_assets` or `.tmp`) and the file is written there; when it
/// is empty the legacy `attachments/{YYYY-MM}` layout is used. Traversal and
/// symlink escapes in `dir` are rejected by [`resolve_within_rel`].
///
/// [`VAULT_ROOT_DIR`] is the vault root itself. It has to be a value of its
/// own: the empty string is "no directory was chosen" and means the legacy
/// month folder, so an export that let the user pick the root — the native save
/// dialog's own default — was written to `attachments/{YYYY-MM}` instead, with
/// both gateways agreeing on the wrong answer.
pub fn save_attachment(
    vault_root: &str,
    file_name: &str,
    base64: &str,
    dir: &str,
) -> Result<String, String> {
    // The frontend caps a paste at `MAX_ATTACHMENT_BYTES` before it ever
    // encodes, but that is a single caller: a plugin, the chat panel or a
    // future caller can reach this command directly, and the IPC boundary must
    // not trust any of them. Checking the encoded length BEFORE decoding also
    // means an oversized payload is rejected without allocating its bytes.
    //
    // Base64 is 4 characters per 3 bytes, so this bound is the decoded limit
    // rounded up to a whole group — slightly permissive by design, and the
    // exact check follows the decode.
    let encoded_limit = (MAX_IMPORT_BYTES as usize).div_ceil(3) * 4;
    if base64.len() > encoded_limit {
        return Err(format!(
            "attachment is larger than the {} MB limit",
            MAX_IMPORT_BYTES / (1024 * 1024)
        ));
    }
    let bytes = decode_base64(base64)?;
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(format!(
            "attachment is larger than the {} MB limit",
            MAX_IMPORT_BYTES / (1024 * 1024)
        ));
    }
    let name = sanitize_attachment_name(file_name)?;
    // `sanitize_attachment_name` only constrains the SHAPE of the name, so a
    // rename to `notes.html` used to land an arbitrary file type in the vault.
    // The paste path is for images, so it shares the picker's allowlist.
    if !is_importable_image(Path::new(&name)) {
        return Err(format!("attachment type is not an allowed image: {name}"));
    }
    let (dir_abs, dir_rel) = resolve_attachment_dir(vault_root, dir)?;
    std::fs::create_dir_all(&dir_abs).map_err(|e| fs_error("create the folder", &dir_abs, e))?;
    let unique = publish_attachment(&dir_abs, &name, &bytes)?;
    Ok(attachment_rel_path(&dir_rel, &unique))
}

#[cfg(test)]
mod create_only_write_tests {
    // `PathBuf` comes in through `super::*` (the module imports it for
    // `resolve_attachment_dir`), so it is not imported again here.
    use super::*;

    fn scratch(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nekowite-attach-{label}-{}-{}",
            std::process::id(),
            unique_nonce()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn overflow_name_is_skipped_when_it_already_exists() {
        let dir = scratch("overflow");
        for n in 0..1000u32 {
            let name = if n == 0 {
                "pic.png".to_string()
            } else {
                format!("pic-{n}.png")
            };
            std::fs::write(dir.join(&name), b"x").unwrap();
        }
        std::fs::write(dir.join("pic-overflow.png"), b"x").unwrap();
        let unique = publish_attachment(&dir, "pic.png", b"new").unwrap();
        assert_eq!(unique, "pic-overflow-1.png");
        assert_eq!(std::fs::read(dir.join(&unique)).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The claim on a name is the CREATE, not the probe before it: an entry the
    /// probe cannot see (a dangling symlink reads as absent to `exists()`) is
    /// still refused, so a writer that owns the name keeps it.
    #[test]
    #[cfg(unix)]
    fn create_new_bytes_refuses_a_name_a_probe_would_call_free() {
        let dir = scratch("claim");
        let target = dir.join("pic.png");
        std::os::unix::fs::symlink(dir.join("missing.png"), &target).unwrap();
        assert!(!target.exists(), "the probe has to miss this entry");

        assert!(
            matches!(
                create_new_bytes(&target, b"new"),
                Err(CreateFileError::AlreadyExists)
            ),
            "a create-only write must refuse the name the symlink holds"
        );
        assert!(
            std::fs::symlink_metadata(&target)
                .unwrap()
                .file_type()
                .is_symlink(),
            "the existing entry must survive the refused write"
        );

        // And the caller moves on to the next free name instead of failing.
        assert_eq!(
            publish_attachment(&dir, "pic.png", b"new").unwrap(),
            "pic-1.png"
        );
        assert_eq!(std::fs::read(dir.join("pic-1.png")).unwrap(), b"new");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod preview_media_tests {
    use super::*;

    /// The preview allowlist is wider than the import one on purpose: a PDF,
    /// video or audio file may be shown, but none of them may enter a vault
    /// through the attachment importer. Case-insensitivity is shared code, so
    /// it is pinned once here.
    #[test]
    fn preview_formats_are_servable_but_not_importable() {
        for rel in ["paper.PDF", "clip.mp4", "voice.Mp3", "track.flac"] {
            assert!(
                is_previewable_media(Path::new(rel)),
                "{rel} is a preview format"
            );
            assert!(
                !is_importable_image(Path::new(rel)),
                "{rel} must not be accepted by the image importer"
            );
        }
        assert!(is_previewable_media(Path::new("pic.PNG")));
        assert!(is_importable_image(Path::new("pic.PNG")));
        assert!(!is_previewable_media(Path::new("notes.txt")));
        assert!(!is_previewable_media(Path::new("archive.zip")));
        assert!(!is_previewable_media(Path::new("no-extension")));
    }
}
