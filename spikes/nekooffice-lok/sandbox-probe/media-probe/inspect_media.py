#!/usr/bin/env python3
"""Compare media parts of an input OOXML package and its LO-saved output.

Read-only: prints MEDIA_* lines; does not enforce a retention policy because
LibreOffice may rename/re-encode parts on save.
"""
import hashlib
import struct
import sys
import zipfile


def png_dims(data: bytes):
    if data[:8] != b"\x89PNG\r\n\x1a\n" or len(data) < 24:
        return None
    return struct.unpack(">II", data[16:24])


def read_package(path: str):
    with zipfile.ZipFile(path) as z:
        entries = {}
        for info in z.infolist():
            if info.is_dir() or info.filename.endswith("/"):
                continue
            entries[info.filename] = z.read(info.filename)
    return entries


def media_parts(entries):
    return {
        name: data
        for name, data in entries.items()
        if "/media/" in name or name.startswith("media/")
    }


def describe(name: str, data: bytes):
    dims = png_dims(data) if name.lower().endswith(".png") else None
    dim_text = f"{dims[0]}x{dims[1]}" if dims else "-"
    return (
        f"path={name} bytes={len(data)} sha256={hashlib.sha256(data).hexdigest()} "
        f"dims={dim_text}"
    )


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: inspect_media.py <input> <output>", file=sys.stderr)
        return 2
    src, dst = sys.argv[1], sys.argv[2]
    with open(src, "rb") as f:
        src_raw = f.read()
    with open(dst, "rb") as f:
        dst_raw = f.read()
    src_entries = read_package(src)
    dst_entries = read_package(dst)
    src_media = media_parts(src_entries)
    dst_media = media_parts(dst_entries)

    print(
        f"MEDIA_INPUT_FILE path={src} zip_entries={len(src_entries)} bytes={len(src_raw)} "
        f"sha256={hashlib.sha256(src_raw).hexdigest()} media_entries={len(src_media)}"
    )
    print(
        f"MEDIA_OUTPUT_FILE path={dst} zip_entries={len(dst_entries)} bytes={len(dst_raw)} "
        f"sha256={hashlib.sha256(dst_raw).hexdigest()} media_entries={len(dst_media)}"
    )
    for name in sorted(src_media):
        print(f"MEDIA_INPUT_ENTRY {describe(name, src_media[name])}")
    for name in sorted(dst_media):
        print(f"MEDIA_OUTPUT_ENTRY {describe(name, dst_media[name])}")

    src_sha = {n: hashlib.sha256(d).hexdigest() for n, d in src_media.items()}
    dst_sha = {n: hashlib.sha256(d).hexdigest() for n, d in dst_media.items()}
    used_dst = set()
    exact = renamed = reencoded = dropped = 0
    for iname in sorted(src_media):
        isha = src_sha[iname]
        if iname in dst_sha and dst_sha[iname] == isha:
            used_dst.add(iname)
            exact += 1
            print(f"MEDIA_MATCH kind=exact input={iname} output={iname} sha256={isha}")
            continue
        same_sha = [
            o for o in sorted(dst_media)
            if o not in used_dst and dst_sha[o] == isha
        ]
        if same_sha:
            out = same_sha[0]
            used_dst.add(out)
            renamed += 1
            print(f"MEDIA_MATCH kind=renamed input={iname} output={out} sha256={isha}")
            continue
        # Same format and dimensions: LibreOffice re-encoded the image bytes.
        in_ext = iname.rsplit(".", 1)[-1].lower()
        in_dims = png_dims(src_media[iname]) if in_ext == "png" else None
        reenc = None
        for out in sorted(dst_media):
            if out in used_dst:
                continue
            if out.rsplit(".", 1)[-1].lower() != in_ext:
                continue
            if in_dims is not None:
                odims = png_dims(dst_media[out])
                if odims != in_dims:
                    continue
            reenc = out
            break
        if reenc:
            used_dst.add(reenc)
            reencoded += 1
            print(
                f"MEDIA_MATCH kind=reencoded input={iname} output={reenc} "
                f"input_sha256={isha} output_sha256={dst_sha[reenc]} "
                f"input_bytes={len(src_media[iname])} output_bytes={len(dst_media[reenc])}"
            )
            continue
        dropped += 1
        print(
            f"MEDIA_MATCH kind=dropped input={iname} bytes={len(src_media[iname])} sha256={isha}"
        )
    added = 0
    for out in sorted(dst_media):
        if out not in used_dst:
            added += 1
            print(
                f"MEDIA_MATCH kind=added output={out} bytes={len(dst_media[out])} "
                f"sha256={dst_sha[out]}"
            )
    print(
        f"MEDIA_SUMMARY input_entries={len(src_media)} output_entries={len(dst_media)} "
        f"exact={exact} renamed={renamed} reencoded={reencoded} dropped={dropped} added={added}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
