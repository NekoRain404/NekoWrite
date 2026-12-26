#!/usr/bin/env python3
"""Verify embedded-media fixtures survived hardened and unconfined LOAD/SAVE."""
import hashlib
import pathlib
import sys
import zipfile


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: verify-media.py <workdir>", file=sys.stderr)
        return 2
    work = pathlib.Path(sys.argv[1])
    png = (work / "media-fixtures" / "probe.png").read_bytes()
    expected = sha(png)
    checks = []

    def check(name: str, ok: bool, detail: str) -> None:
        print(f"MEDIA_VERIFY {name} pass={ok} {detail}")
        checks.append(ok)

    fixture = zipfile.ZipFile(work / "media-fixtures" / "input.docx")
    fixture_png = fixture.read("word/media/image1.png")
    check(
        "fixture_embedded_png",
        sha(fixture_png) == expected and len(fixture_png) == len(png),
        f"bytes={len(fixture_png)} sha256={sha(fixture_png)}",
    )

    for label, case in [
        ("hardened", work / "media-hardened"),
        ("direct", work / "media-direct"),
    ]:
        saved = case / "out" / "saved.docx"
        z = zipfile.ZipFile(saved)
        names = z.namelist()
        media_names = [n for n in names if n.startswith("word/media/")]
        data = z.read("word/media/image1.png") if "word/media/image1.png" in names else b""
        doc = z.read("word/document.xml").decode("utf-8", "replace")
        check(
            f"{label}_saved_embedded_png",
            media_names == ["word/media/image1.png"] and sha(data) == expected,
            f"members={media_names} sha256={sha(data)}",
        )
        check(
            f"{label}_saved_edit_marker",
            "ElyHardeningEdit" in doc,
            "marker=ElyHardeningEdit",
        )
        pdf = (case / "out" / "export.pdf").read_bytes()
        images = pdf.count(b"/Subtype /Image") + pdf.count(b"/Subtype/Image")
        check(
            f"{label}_pdf_decoded_image",
            pdf.startswith(b"%PDF") and images > 0 and b"/Width 160" in pdf and b"/Height 100" in pdf,
            f"bytes={len(pdf)} image_objects={images} width160={b'/Width 160' in pdf} height100={b'/Height 100' in pdf}",
        )

    print(f"MEDIA_VERIFY_RESULT pass={all(checks)} checks={len(checks)}")
    if all(checks):
        print("MEDIA_VERIFY_OK")
        return 0
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
