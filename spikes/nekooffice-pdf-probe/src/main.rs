//! Independent craft-pdf raster probe for NKO-126/PDF evidence: opens a PDF with
//! craft-pdf's bounded reader, renders pages to premultiplied RGBA8 and prints timing/diagnostics.
//! Default: `nekooffice-pdf-probe <input.pdf> <output-dir> [dpi]` (original path).
//! Extended: `nekooffice-pdf-probe --extended <input.pdf> <output-dir> [dpi] [--password <pw>]`.

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use craft_pdf::interpret::InterpreterSettings;
use craft_pdf::raster::{self, Options, RenderCache};
use craft_pdf::{OpenError, open_slice};

fn peak_rss_kb() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse().ok())
}

struct Config {
    input: PathBuf,
    out_dir: PathBuf,
    dpi: f32,
    password: Option<String>,
    extended: bool,
    summary_path: Option<PathBuf>,
    wall_started: Instant,
}

fn parse_default(args: &[String]) -> Result<Config, String> {
    if args.len() < 3 {
        return Err("usage: nekooffice-pdf-probe <input.pdf> <output-dir> [dpi]".to_string());
    }
    let dpi: f32 = args
        .get(3)
        .and_then(|value| value.parse().ok())
        .unwrap_or(72.0);
    if !(dpi.is_finite() && dpi > 0.0) {
        return Err("dpi must be a positive finite number".to_string());
    }
    Ok(Config {
        input: PathBuf::from(&args[1]),
        out_dir: PathBuf::from(&args[2]),
        dpi,
        password: None,
        extended: false,
        summary_path: None,
        wall_started: Instant::now(),
    })
}

fn parse_extended(args: &[String]) -> Result<Config, String> {
    let mut positional: Vec<&String> = Vec::new();
    let mut password = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--password" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| "--password requires a value".to_string())?;
                password = Some(value.clone());
            }
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            _ => positional.push(&args[index]),
        }
        index += 1;
    }
    if !(2..=3).contains(&positional.len()) {
        return Err(
            "usage: nekooffice-pdf-probe --extended <input.pdf> <output-dir> [dpi] [--password <pw>]"
                .to_string(),
        );
    }
    let dpi: f32 = match positional.get(2) {
        Some(value) => value
            .parse()
            .map_err(|_| "dpi must be a positive finite number".to_string())?,
        None => 72.0,
    };
    if !(dpi.is_finite() && dpi > 0.0) {
        return Err("dpi must be a positive finite number".to_string());
    }
    let input = PathBuf::from(positional[0]);
    let out_dir = PathBuf::from(positional[1]);
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("document")
        .to_string();
    Ok(Config {
        summary_path: Some(out_dir.join(format!("{stem}.summary"))),
        input,
        out_dir,
        dpi,
        password,
        extended: true,
        wall_started: Instant::now(),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let parsed = if args.get(1).map(String::as_str) == Some("--extended") {
        parse_extended(&args[2..])
    } else {
        parse_default(&args)
    };
    match parsed {
        Ok(config) => run(config),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    }
}

fn open_error_kind(error: &OpenError) -> String {
    match error {
        OpenError::InputLimit { .. } => "input_limit".to_string(),
        OpenError::Allocation => "allocation".to_string(),
        OpenError::BackendPanic => "backend_panic".to_string(),
        OpenError::Load(craft_pdf::syntax::LoadPdfError::Decryption(inner)) => {
            format!("decryption:{inner:?}")
        }
        OpenError::Load(craft_pdf::syntax::LoadPdfError::Invalid) => "invalid".to_string(),
    }
}

fn render_error_kind(error: &raster::Error) -> &'static str {
    match error {
        raster::Error::InvalidPage => "invalid_page",
        raster::Error::InvalidOptions => "invalid_options",
        raster::Error::OutputLimit => "output_limit",
        raster::Error::BufferLength => "buffer_length",
        raster::Error::Allocation => "allocation",
        raster::Error::Cancelled => "cancelled",
        raster::Error::BackendPanic => "backend_panic",
    }
}

fn write_summary(config: &Config, contents: &str) {
    let Some(path) = &config.summary_path else { return; };
    if let Err(error) = fs::write(path, contents) {
        eprintln!("cannot write {}: {error}", path.display());
        std::process::exit(1);
    }
}

fn fail_open(config: &Config, bytes_len: usize, open_ms: f64, error: OpenError) -> ! {
    if !config.extended {
        eprintln!("open failed for {}: {error}", config.input.display());
        std::process::exit(1);
    }
    let kind = open_error_kind(&error);
    let rss = peak_rss_kb().unwrap_or(0);
    let wall_ms = config.wall_started.elapsed().as_secs_f64() * 1000.0;
    println!(
        "file={} input_bytes={} pages=0 open_ms={:.3} peak_rss_kb={}",
        config.input.display(), bytes_len, open_ms, rss
    );
    println!("status=open_error error_kind={kind} error={error}");
    write_summary(
        config,
        &format!(
            "status=open_error\ninput={}\ninput_bytes={}\npages=0\npages_rendered=0\nopen_ms={:.3}\nrender_total_ms=0.000\nwall_ms={:.3}\npeak_rss_kb={}\nerror_kind={}\nerror={}\n",
            config.input.display(),
            bytes_len,
            open_ms,
            wall_ms,
            rss,
            kind,
            error
        ),
    );
    std::process::exit(3);
}

#[allow(clippy::too_many_arguments)]
fn fail_page(
    config: &Config,
    bytes_len: usize,
    open_ms: f64,
    page_count: usize,
    pages_rendered: usize,
    page_no: usize,
    width_pt: f32,
    height_pt: f32,
    render_total_ms: f64,
    render_ms: f64,
    error: raster::Error,
) -> ! {
    if !config.extended {
        eprintln!(
            "render failed for {} page {}: {error}",
            config.input.display(),
            page_no
        );
        std::process::exit(1);
    }
    let kind = render_error_kind(&error);
    let rss = peak_rss_kb().unwrap_or(0);
    let wall_ms = config.wall_started.elapsed().as_secs_f64() * 1000.0;
    println!(
        "page={} width_pt={:.3} height_pt={:.3} page_error=1 render_ms={:.3} error_kind={} error={}",
        page_no, width_pt, height_pt, render_ms, kind, error
    );
    println!("status=page_error page={page_no} error_kind={kind} error={error}");
    write_summary(
        config,
        &format!(
            "status=page_error\ninput={}\ninput_bytes={}\npages={}\npages_rendered={}\nopen_ms={:.3}\nrender_total_ms={:.3}\nwall_ms={:.3}\npeak_rss_kb={}\npage={}\nwidth_pt={:.3}\nheight_pt={:.3}\ndpi={:.3}\nerror_kind={}\nerror={}\n",
            config.input.display(),
            bytes_len,
            page_count,
            pages_rendered,
            open_ms,
            render_total_ms,
            wall_ms,
            rss,
            page_no,
            width_pt,
            height_pt,
            config.dpi,
            kind,
            error
        ),
    );
    std::process::exit(4);
}

/// Shared render/IO path for both modes. Default mode keeps the original exit-1
/// behavior on failure; extended mode turns expected failures into status lines,
/// a summary file and exit codes 3 (open) / 4 (page) so evidence collection never
/// confuses an expected rejection with a crash.
fn run(config: Config) {
    if let Err(error) = fs::create_dir_all(&config.out_dir) {
        eprintln!("cannot create output dir {}: {error}", config.out_dir.display());
        std::process::exit(1);
    }
    let bytes = match fs::read(&config.input) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("cannot read {}: {error}", config.input.display());
            std::process::exit(1);
        }
    };
    let stem = config.input.file_stem().and_then(|value| value.to_str()).unwrap_or("document");
    let open_started = Instant::now();
    let pdf = match open_slice(&bytes, config.password.as_deref()) {
        Ok(pdf) => pdf,
        Err(error) => fail_open(
            &config,
            bytes.len(),
            open_started.elapsed().as_secs_f64() * 1000.0,
            error,
        ),
    };
    let open_ms = open_started.elapsed().as_secs_f64() * 1000.0;
    let pages = pdf.pages();
    let page_count = pages.len();
    let cache = RenderCache::new();
    println!(
        "file={} input_bytes={} pages={} open_ms={:.3} peak_rss_kb={}",
        config.input.display(),
        bytes.len(),
        page_count,
        open_ms,
        peak_rss_kb().unwrap_or(0)
    );

    let total_started = Instant::now();
    let mut pages_rendered = 0usize;
    for (index, page) in pages.iter().enumerate() {
        let (width_pt, height_pt) = page.render_dimensions();
        let page_no = index + 1;
        let scale = config.dpi / 72.0;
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
            Err(error) => fail_page(
                &config,
                bytes.len(),
                open_ms,
                page_count,
                pages_rendered,
                page_no,
                width_pt,
                height_pt,
                total_started.elapsed().as_secs_f64() * 1000.0,
                started.elapsed().as_secs_f64() * 1000.0,
                error,
            ),
        };
        let render_ms = started.elapsed().as_secs_f64() * 1000.0;
        let rgba = rendered.bytes();
        let rgba_path = config.out_dir.join(format!("{stem}-p{page_no}.rgba"));
        let meta_path = config.out_dir.join(format!("{stem}-p{page_no}.meta"));
        if let Err(error) = fs::write(&rgba_path, rgba) {
            eprintln!("cannot write {}: {error}", rgba_path.display());
            std::process::exit(1);
        }

        let diagnostics = rendered.diagnostics;
        let meta = format!(
            "input={}\ninput_bytes={}\npage={}\npages={}\nwidth_pt={:.3}\nheight_pt={:.3}\ndpi={:.3}\nwidth_px={}\nheight_px={}\nrgba_bytes={}\nrender_ms={:.3}\nimage_decode_failed={}\nunsupported_font={}\ncontent_truncated={}\nformat=premultiplied_rgba8\n",
            config.input.display(),
            bytes.len(),
            page_no,
            page_count,
            width_pt,
            height_pt,
            config.dpi,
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
        pages_rendered += 1;
    }
    let render_total_ms = total_started.elapsed().as_secs_f64() * 1000.0;
    let rss = peak_rss_kb().unwrap_or(0);
    println!(
        "total_ms={:.3} peak_rss_kb={} out_dir={}",
        render_total_ms,
        rss,
        config.out_dir.display()
    );
    if config.extended {
        println!("status=ok pages_rendered={pages_rendered}");
        write_summary(
            &config,
            &format!(
                "status=ok\ninput={}\ninput_bytes={}\npages={}\npages_rendered={}\nopen_ms={:.3}\nrender_total_ms={:.3}\nwall_ms={:.3}\npeak_rss_kb={}\nerror_kind=\nerror=\n",
                config.input.display(),
                bytes.len(),
                page_count,
                pages_rendered,
                open_ms,
                render_total_ms,
                config.wall_started.elapsed().as_secs_f64() * 1000.0,
                rss
            ),
        );
    }
}
