use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[path = "build_support/message_id_registry.rs"]
mod message_id_registry;

fn main() {
    if let Err(error) = run() {
        eprintln!("message_id_registry: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let slices = manifest.join("src/message_id_slices");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build_support/message_id_registry.rs");
    println!("cargo:rerun-if-changed=build_support/message_id_registry_support.rs");
    println!("cargo:rerun-if-changed=build_support/message_id_registry_files.rs");
    println!("cargo:rerun-if-changed=src/message_id_slices");
    print_valid_entry_reruns(&slices);

    let generated =
        message_id_registry::generate_from_root(&slices).map_err(|error| format!("{error:?}"))?;
    let out_dir =
        PathBuf::from(std::env::var_os("OUT_DIR").ok_or_else(|| "OUT_DIR is missing".to_owned())?);
    write_atomic(&out_dir, generated.as_bytes())
}

fn print_valid_entry_reruns(slices: &Path) {
    let Ok(meta) = fs::symlink_metadata(slices) else {
        return;
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(slices) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() || !file_type.is_file() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if message_id_registry::is_valid_slice_file_name(&name) {
            println!("cargo:rerun-if-changed=src/message_id_slices/{name}");
        }
    }
}

fn write_atomic(out_dir: &Path, bytes: &[u8]) -> Result<(), String> {
    let target = out_dir.join("message_id_generated.rs");
    let temp = out_dir.join(format!(
        "message_id_generated.rs.tmp-{}",
        std::process::id()
    ));
    let result = (|| -> std::io::Result<()> {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &target)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temp);
        return Err(error.to_string());
    }
    Ok(())
}
