#!/usr/bin/env python3
"""Generate the synthetic PDF corpus for the NKO-126 extended craft-pdf probe.

This script is evidence tooling only; it does not touch product code or the
network. It uses local system tools/fonts:
  - pycairo 1.29.2 (Cairo PDF surface) + Noto Sans CJK SC/JP/KR (fontconfig)
  - reportlab 5.2.0 + Pillow (JPEG/PNG image embedding)
  - pdftk 3.3.3 (user-password and owner-password-only encryption samples)
  - plain Python byte edits for truncated / corrupt samples

Each generated PDF is small and deterministic enough to hash and record.
Run from the spike directory:  python3 samples/generate_synthetic.py
"""

from __future__ import annotations

import io
import math
import re
import subprocess
from pathlib import Path

import cairo
from PIL import Image, ImageDraw
from reportlab.lib.utils import ImageReader
from reportlab.pdfgen import canvas


OUT = Path(__file__).resolve().parent


def cjk_multi() -> None:
    path = OUT / "synth-cjk-multi.pdf"
    width, height = 420, 240
    surface = cairo.PDFSurface(str(path), width, height)
    ctx = cairo.Context(surface)
    ctx.set_source_rgb(1, 1, 1)
    ctx.paint()
    ctx.set_source_rgb(0.05, 0.05, 0.05)
    lines = [
        ("Noto Sans CJK SC", 22, "中文：敏捷的狐狸跨过慵懒的狗。"),
        ("Noto Sans CJK JP", 22, "日本語：素早い茶色の狐が怠けた犬を飛び越える。"),
        ("Noto Sans CJK KR", 22, "한국어: 빠른 갈색 여우가 게으른 개를 뛰어넘는다."),
        ("sans", 14, "Latin: The quick brown fox jumps over the lazy dog."),
    ]
    y = 48
    for family, size, text in lines:
        ctx.select_font_face(family, cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
        ctx.set_font_size(size)
        ctx.move_to(16, y)
        ctx.show_text(text)
        y += 46
    ctx.set_source_rgba(0.85, 0.2, 0.2, 0.6)
    ctx.rectangle(16, 196, 120, 28)
    ctx.fill()
    surface.show_page()
    surface.finish()


def transparency_blend_gradient() -> None:
    path = OUT / "synth-transparency-blend-gradient.pdf"
    width, height = 300, 200
    surface = cairo.PDFSurface(str(path), width, height)
    ctx = cairo.Context(surface)
    ctx.set_source_rgb(1, 1, 1)
    ctx.paint()

    # Linear gradient with an alpha stop (shading + transparency).
    linear = cairo.LinearGradient(0, 0, width, 0)
    linear.add_color_stop_rgb(0.0, 0.9, 0.2, 0.2)
    linear.add_color_stop_rgba(1.0, 0.2, 0.2, 0.9, 0.55)
    ctx.set_source(linear)
    ctx.rectangle(10, 10, 130, 70)
    ctx.fill()

    # Radial gradient fading to near-transparent.
    radial = cairo.RadialGradient(230, 50, 4, 230, 50, 55)
    radial.add_color_stop_rgba(0.0, 1.0, 0.9, 0.1, 1.0)
    radial.add_color_stop_rgba(1.0, 0.1, 0.8, 0.2, 0.08)
    ctx.set_source(radial)
    ctx.arc(230, 50, 55, 0, 2 * math.pi)
    ctx.fill()

    # Ordinary source-over semi-transparent shapes.
    ctx.set_source_rgba(0.0, 0.55, 1.0, 0.5)
    ctx.rectangle(40, 60, 120, 80)
    ctx.fill()
    ctx.set_source_rgba(1.0, 0.2, 0.4, 0.5)
    ctx.arc(115, 110, 48, 0, 2 * math.pi)
    ctx.fill()

    # Isolated transparent group painted with alpha, then Multiply and Screen blends.
    ctx.save()
    ctx.push_group()
    ctx.set_source_rgb(0.2, 0.8, 0.4)
    ctx.rectangle(140, 70, 110, 70)
    ctx.fill()
    ctx.pop_group_to_source()
    ctx.paint_with_alpha(0.8)
    ctx.restore()

    ctx.save()
    ctx.set_operator(cairo.OPERATOR_MULTIPLY)
    ctx.set_source_rgba(0.8, 0.1, 0.6, 0.8)
    ctx.rectangle(165, 90, 90, 65)
    ctx.fill()
    ctx.restore()

    ctx.save()
    ctx.set_operator(cairo.OPERATOR_SCREEN)
    ctx.set_source_rgba(0.1, 0.4, 0.9, 0.7)
    ctx.arc(70, 150, 40, 0, 2 * math.pi)
    ctx.fill()
    ctx.restore()

    surface.show_page()
    surface.finish()


def large_a0() -> None:
    path = OUT / "synth-large-a0.pdf"
    width, height = 2384, 3370  # A0 in points (841 x 1190.5 mm)
    surface = cairo.PDFSurface(str(path), width, height)
    ctx = cairo.Context(surface)
    background = cairo.LinearGradient(0, 0, 0, height)
    background.add_color_stop_rgb(0.0, 0.95, 0.97, 1.0)
    background.add_color_stop_rgb(1.0, 0.85, 0.9, 0.98)
    ctx.set_source(background)
    ctx.paint()
    ctx.set_source_rgba(0.1, 0.3, 0.7, 0.5)
    ctx.arc(width / 2, height / 2, 700, 0, 2 * math.pi)
    ctx.fill()
    ctx.set_source_rgba(0.9, 0.25, 0.2, 0.4)
    ctx.rectangle(200, 250, 1600, 900)
    ctx.fill()
    ctx.set_source_rgb(0.05, 0.05, 0.05)
    ctx.select_font_face("sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    ctx.set_font_size(160)
    ctx.move_to(200, 200)
    ctx.show_text("A0 2384 x 3370 pt")
    surface.show_page()
    surface.finish()


def mini_page() -> None:
    path = OUT / "synth-mini-page.pdf"
    width, height = 36, 18
    surface = cairo.PDFSurface(str(path), width, height)
    ctx = cairo.Context(surface)
    ctx.set_source_rgb(1, 1, 1)
    ctx.paint()
    ctx.set_source_rgb(0.1, 0.4, 0.9)
    ctx.rectangle(2, 2, 14, 14)
    ctx.fill()
    ctx.set_source_rgb(0.1, 0.1, 0.1)
    ctx.select_font_face("sans", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_NORMAL)
    ctx.set_font_size(6)
    ctx.move_to(19, 12)
    ctx.show_text("mini")
    surface.show_page()
    surface.finish()


def images_jpeg_png() -> None:
    path = OUT / "synth-images-jpeg-png.pdf"
    jpeg_img = Image.new("RGB", (128, 96))
    jpeg_draw = ImageDraw.Draw(jpeg_img)
    for x in range(128):
        jpeg_draw.line([(x, 0), (x, 95)], fill=(x * 2, 180 - x, 60 + (x % 64)))
    jpeg_draw.ellipse((20, 20, 80, 76), fill=(250, 240, 20))
    jpeg_draw.rectangle((80, 10, 120, 40), fill=(20, 30, 200))
    jpeg_buf = io.BytesIO()
    jpeg_img.save(jpeg_buf, format="JPEG", quality=80)

    png_img = Image.new("RGBA", (64, 64))
    png_pixels = png_img.load()
    for y in range(64):
        for x in range(64):
            checker = ((x // 8) + (y // 8)) % 2
            alpha = 220 if checker else 70
            png_pixels[x, y] = ((x * 4) % 256, (y * 4) % 256, 200, alpha)
    png_buf = io.BytesIO()
    png_img.save(png_buf, format="PNG")

    pdf = canvas.Canvas(str(path), pagesize=(300, 220), invariant=1)
    pdf.setFillColorRGB(0.97, 0.97, 0.97)
    pdf.rect(0, 0, 300, 220, fill=1, stroke=0)
    pdf.setFillColorRGB(0.05, 0.05, 0.05)
    pdf.setFont("Helvetica", 12)
    pdf.drawString(20, 200, "JPEG (DCTDecode) below; RGBA PNG (SMask) right")
    pdf.drawImage(ImageReader(io.BytesIO(jpeg_buf.getvalue())), 20, 80, 128, 96)
    pdf.drawImage(
        ImageReader(io.BytesIO(png_buf.getvalue())),
        170,
        100,
        64,
        64,
        mask="auto",
    )
    pdf.showPage()
    pdf.save()


def blank_page() -> None:
    path = OUT / "synth-blank-page.pdf"
    pdf = canvas.Canvas(str(path), pagesize=(200, 300), invariant=1)
    pdf.showPage()
    pdf.save()


def corrupt_variants() -> None:
    source_name = "synth-transparency-blend-gradient.pdf"
    source = (OUT / source_name).read_bytes()

    # Truncated mid-object: the last object/stream is cut in half.
    (OUT / "synth-truncated-half.pdf").write_bytes(source[: len(source) // 2])

    # Complete objects but no xref/trailer: exercises repair/fallback.
    marker = source.rfind(b"startxref")
    if marker <= 0:
        raise RuntimeError("startxref not found in transparency sample")
    (OUT / "synth-no-xref.pdf").write_bytes(source[:marker])

    # Same length, wrong startxref offset: exercises xref validation/repair.
    tail = source[marker:]
    bad_tail = re.sub(rb"startxref\s+\d+", b"startxref\n999999", tail, count=1)
    if bad_tail == tail:
        raise RuntimeError("startxref offset pattern not found")
    (OUT / "synth-bad-startxref.pdf").write_bytes(source[:marker] + bad_tail)

    # Not a PDF at all.
    (OUT / "synth-garbage.pdf").write_bytes(b"this is not a PDF file\n" * 6)

    # In-place byte corruption inside the JPEG DCT stream keeps xref offsets valid
    # but should make the image undecodable (diagnostic path, not an open error).
    image_source = (OUT / "synth-images-jpeg-png.pdf").read_bytes()
    dct = image_source.find(b"/DCTDecode")
    if dct < 0:
        raise RuntimeError("DCTDecode stream not found in image sample")
    stream_start = image_source.find(b"stream", dct)
    if stream_start < 0:
        raise RuntimeError("DCT stream body not found")
    body_start = stream_start + len(b"stream")
    if image_source[body_start : body_start + 2] == b"\r\n":
        body_start += 2
    elif image_source[body_start : body_start + 1] in (b"\n", b"\r"):
        body_start += 1
    corrupted = bytearray(image_source)
    for offset in range(body_start + 16, min(body_start + 64, len(corrupted))):
        corrupted[offset] ^= 0xFF
    (OUT / "synth-bad-jpeg.pdf").write_bytes(bytes(corrupted))


def encrypt_variants() -> None:
    base = OUT / "synth-images-jpeg-png.pdf"
    subprocess.run(
        [
            "pdftk",
            str(base),
            "output",
            str(OUT / "synth-encrypted-userpw.pdf"),
            "user_pw",
            "neko",
            "owner_pw",
            "owner",
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    subprocess.run(
        [
            "pdftk",
            str(base),
            "output",
            str(OUT / "synth-encrypted-owner-only.pdf"),
            "owner_pw",
            "owner",
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )


def main() -> None:
    cjk_multi()
    transparency_blend_gradient()
    large_a0()
    mini_page()
    images_jpeg_png()
    blank_page()
    corrupt_variants()
    encrypt_variants()
    print(f"generated synthetic samples in {OUT}")


if __name__ == "__main__":
    main()
