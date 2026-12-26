#!/usr/bin/env python3
"""Aggregate out/extended/runs/* into results.tsv (evidence summarizer)."""

import csv
import glob
import os

HERE = os.path.dirname(os.path.abspath(__file__))
RUNS = os.path.join(HERE, "runs")


def read_kv(path):
    values = {}
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            line = line.rstrip("\n")
            if "=" in line:
                key, value = line.split("=", 1)
                values.setdefault(key, value)
    return values


rows = []
for run_dir in sorted(glob.glob(os.path.join(RUNS, "*"))):
    if not os.path.isdir(run_dir):
        continue
    label = os.path.basename(run_dir)
    exit_code = open(os.path.join(run_dir, "exit_code.txt"), encoding="utf-8").read().strip()
    summary = {}
    for summary_path in glob.glob(os.path.join(run_dir, "*.summary")):
        summary.update(read_kv(summary_path))
    metas = []
    for meta_path in glob.glob(os.path.join(run_dir, "*.meta")):
        metas.append(read_kv(meta_path))
    metas.sort(key=lambda meta: int(meta.get("page", "0")))
    stats = {}
    stats_path = os.path.join(run_dir, "pixel_stats.txt")
    if os.path.exists(stats_path):
        with open(stats_path, encoding="utf-8") as handle:
            for line in handle:
                values = dict(part.split("=", 1) for part in line.strip().split() if "=" in part)
                if "page" in values:
                    stats[int(values["page"])] = values
    width_pt = summary.get("width_pt", "")
    height_pt = summary.get("height_pt", "")
    width_px = height_px = ""
    render_sum = render_max = 0.0
    rgba_total = 0
    diag = set()
    first_sha = ""
    if metas:
        first = metas[0]
        width_pt = first.get("width_pt", width_pt)
        height_pt = first.get("height_pt", height_pt)
        width_px = first.get("width_px", "")
        height_px = first.get("height_px", "")
        for meta in metas:
            render_sum += float(meta.get("render_ms", "0"))
            render_max = max(render_max, float(meta.get("render_ms", "0")))
            rgba_total += int(meta.get("rgba_bytes", "0"))
            for key in ("image_decode_failed", "unsupported_font", "content_truncated"):
                if meta.get(key) == "true":
                    diag.add(key)
        first_page = int(first.get("page", "1"))
        if first_page in stats:
            first_sha = stats[first_page].get("sha256", "")
    nonwhite_total = 0
    nonwhite_pages = 0
    for values in stats.values():
        nonwhite = int(values.get("nonwhite_pixels", "0"))
        nonwhite_total += nonwhite
        if nonwhite > 0:
            nonwhite_pages += 1
    dpi = summary.get("dpi", "") or (metas[0].get("dpi", "") if metas else "")
    rows.append([
        label, exit_code, summary.get("status", "missing"), summary.get("error_kind", ""),
        summary.get("pages", ""), summary.get("pages_rendered", ""),
        width_pt, height_pt, width_px, height_px, dpi,
        summary.get("open_ms", ""), summary.get("render_total_ms", ""), summary.get("wall_ms", ""),
        summary.get("peak_rss_kb", ""),
        f"{render_sum:.3f}", f"{render_max:.3f}", str(rgba_total),
        ",".join(sorted(diag)), str(nonwhite_total), str(nonwhite_pages), first_sha,
        summary.get("error", ""),
    ])

header = [
    "run", "exit_code", "status", "error_kind", "pages", "pages_rendered",
    "width_pt", "height_pt", "width_px", "height_px", "dpi",
    "open_ms", "render_total_ms", "wall_ms", "peak_rss_kb",
    "page_render_ms_sum", "page_render_ms_max", "rgba_bytes_total", "diagnostics",
    "nonwhite_pixels_total", "nonwhite_pages", "first_page_output_sha256", "error",
]
with open(os.path.join(HERE, "results.tsv"), "w", encoding="utf-8", newline="") as handle:
    writer = csv.writer(handle, delimiter="\t", lineterminator="\n")
    writer.writerow(header)
    writer.writerows(rows)
print(f"wrote results.tsv with {len(rows)} runs")
