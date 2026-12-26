//! Independent craft-pdf raster probe for NKO-126/PDF evidence.
//! Reads a PDF, opens it with craft-pdf's bounded reader, renders every page
//! to raw premultiplied RGBA8, and emits timing/diagnostic metadata.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use craft_pdf::interpret::InterpreterSettings;
use craft_pdf::raster::{self, Options, RenderCache};
use craft_pdf::open_slice;

fn peak_rss_kb() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse().ok())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: nekooffice-pdf-probe <input.pdf> <output-dir> [dpi]");
        std::process::exit(2);
    }
    let input = PathBuf::from(&args[1]);
    let out_dir = PathBuf::from(&args[2]);
    let dpi: f32 = args
        .get(3)
        .and_then(|value| value.parse().ok())
        .unwrap_or(72.0);
    if !(dpi.is_finite() && dpi > 0.0) {
        eprintln!("dpi must be a positive finite number");
        std::process::exit(2);
    }
    if let Err(error) = fs::create_dir_all(&out_dir) {
        eprintln!("cannot create output dir {}: {error}", out_dir.display());
        std::process::exit(1);
    }
    let bytes = match fs::read(&input) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("cannot read {}: {error}", input.display());
            std::process::exit(1);
        }
    };
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("document");

    let open_started = Instant::now();
    let pdf = match open_slice(&bytes, None) {
        Ok(pdf) => pdf,
        Err(error) => {
            eprintln!("open failed for {}: {error}", input.display());
            std::process::exit(1);
        }
    };
    let open_ms = open_started.elapsed().as_secs_f64() * 1000.0;
    let pages = pdf.pages();
    let page_count = pages.len();
    let cache = RenderCache::new();
    println!(
        "file={} input_bytes={} pages={} open_ms={:.3} peak_rss_kb={}",
        input.display(),
        bytes.len(),
        page_count,
        open_ms,
        peak_rss_kb().unwrap_or(0)
    );

    let total_started = Instant::now();
    for (index, page) in pages.iter().enumerate() {
        let (width_pt, height_pt) = page.render_dimensions();
        let scale = dpi / 72.0;
        let options = Options {
            scale: [scale, scale],
            background: [255, 255, 255, 255],
            ..Default::default()
        };
        let started = Instant::now();
        let rendered = match raster::render(
            page,
            &cache,
            &InterpreterSettings::default(),
            &options,
        ) {
            Ok(raster) => raster,
            Err(error) => {
                eprintln!(
                    "render failed for {} page {}: {error}",
                    input.display(),
                    index + 1
                );
                std::process::exit(1);
            }
        };
        let render_ms = started.elapsed().as_secs_f64() * 1000.0;
        let rgba = rendered.bytes();
        let page_no = index + 1;
        let rgba_path = out_dir.join(format!("{stem}-p{page_no}.rgba"));
        let meta_path = out_dir.join(format!("{stem}-p{page_no}.meta"));
        if let Err(error) = fs::write(&rgba_path, rgba) {
            eprintln!("cannot write {}: {error}", rgba_path.display());
            std::process::exit(1);
        }
        let diagnostics = rendered.diagnostics;
        let meta = format!(
            "input={}\ninput_bytes={}\npage={}\npages={}\nwidth_pt={:.3}\nheight_pt={:.3}\ndpi={:.3}\nwidth_px={}\nheight_px={}\nrgba_bytes={}\nrender_ms={:.3}\nimage_decode_failed={}\nunsupported_font={}\ncontent_truncated={}\nformat=premultiplied_rgba8\n",
            input.display(),
            bytes.len(),
            page_no,
            page_count,
            width_pt,
            height_pt,
            dpi,
            rendered.width,
            rendered.height,
            rgba.len(),
            render_ms,
            diagnostics.image_decode_failed,
            diagnostics.unsupported_font,
            diagnostics.content_truncated
        );
        if let Err(error) = fs::write(&meta_path, meta) {
            eprintln!("cannot write {}: {error}", meta_path.display());
            std::process::exit(1);
        }
        println!(
            "page={} width_pt={:.3} height_pt={:.3} width_px={} height_px={} rgba_bytes={} render_ms={:.3} image_decode_failed={} unsupported_font={} content_truncated={} out={}",
            page_no,
            width_pt,
            height_pt,
            rendered.width,
            rendered.height,
            rgba.len(),
            render_ms,
            diagnostics.image_decode_failed,
            diagnostics.unsupported_font,
            diagnostics.content_truncated,
            rgba_path.display()
        );
    }
    println!(
        "total_ms={:.3} peak_rss_kb={} out_dir={}",
        total_started.elapsed().as_secs_f64() * 1000.0,
        peak_rss_kb().unwrap_or(0),
        out_dir.display()
    );
    let _ = Path::new(&out_dir);
}
