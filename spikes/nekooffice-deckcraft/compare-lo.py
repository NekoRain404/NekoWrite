#!/usr/bin/env python3
"""Compare Deckcraft external-probe results with LO Impress headless ODP readback."""
import json
import pathlib
import sys
import xml.etree.ElementTree as ET
import zipfile

NS = {
    "office": "urn:oasis:names:tc:opendocument:xmlns:office:1.0",
    "draw": "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0",
    "presentation": "urn:oasis:names:tc:opendocument:xmlns:presentation:1.0",
    "style": "urn:oasis:names:tc:opendocument:xmlns:style:1.0",
    "text": "urn:oasis:names:tc:opendocument:xmlns:text:1.0",
}


def q(ns, tag):
    return f"{{{NS[ns]}}}{tag}"


def norm(text):
    return " ".join(str(text).split())


def parse_odp(path):
    z = zipfile.ZipFile(path)
    styles = {}
    for part in ("content.xml", "styles.xml"):
        if part not in z.namelist():
            continue
        root = ET.fromstring(z.read(part))
        for st in root.iter(q("style", "style")):
            name = st.get(q("style", "name"))
            family = st.get(q("style", "family"))
            if family != "drawing-page" or not name:
                continue
            hidden = any(
                props.get(q("presentation", "visibility")) == "hidden"
                for props in st.iter(q("style", "drawing-page-properties"))
            )
            styles[name] = hidden
    root = ET.fromstring(z.read("content.xml"))
    pages = []
    for page in root.iter(q("draw", "page")):
        style = page.get(q("draw", "style-name"))
        hidden = styles.get(style, False) or page.get(q("presentation", "visibility")) == "hidden"
        body, notes = [], []

        def walk(el, in_notes=False):
            tag = el.tag.rsplit("}", 1)[-1]
            if tag == "notes":
                in_notes = True
            if tag == "p":
                text = "".join(el.itertext()).strip()
                if text:
                    (notes if in_notes else body).append(text)
            for child in el:
                walk(child, in_notes)

        for child in page:
            walk(child, False)
        pages.append({"hidden": hidden, "body": body, "notes": notes})
    return pages


def tokens(text):
    return norm(text).split()


def main():
    spike = pathlib.Path(sys.argv[1])
    evidence = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else spike / "evidence"
    results = json.loads((evidence / "external/external-results.json").read_text())
    lo = evidence / "lo"
    rows = ["fixture\tgroup\tcheck\tpass\texpected\tactual"]
    mismatches = []

    def add(fixture, group, check, ok, expected, actual):
        rows.append(
            f"{fixture}\t{group}\t{check}\t{str(bool(ok)).lower()}\t{norm(expected)[:200]!r}\t{norm(actual)[:200]!r}"
        )
        if not ok:
            mismatches.append((fixture, group, check, norm(expected)[:120], norm(actual)[:120]))

    audio = [f for f in results["fixtures"] if f["kind"] in ("pptx", "generated-pptx") and f.get("export", {}).get("ok")]
    for fixture in audio:
        name = fixture["file"]
        stem = pathlib.Path(name).stem
        exported = lo / "exported-odp" / f"{stem}.exported.odp"
        if not exported.exists():
            add(name, "lo-exported", "file", False, "exported ODP", "missing")
            continue
        pages = parse_odp(exported)
        expected_slides = fixture["slides"]
        add(name, "lo-exported", "slide_count", len(pages) == expected_slides, expected_slides, len(pages))

        expected_hidden = fixture["hidden"]
        actual_hidden = [i for i, p in enumerate(pages) if p["hidden"]]
        add(name, "lo-exported", "hidden", actual_hidden == expected_hidden, expected_hidden, actual_hidden)

        expected_notes = [norm(t) for t in fixture["notes_texts"]]
        notes_numbers = fixture.get("notes_slide_numbers")
        if notes_numbers:
            expected_notes = [
                norm(" ".join(part for part in [text, "<number>" if i < len(notes_numbers) and notes_numbers[i] else ""] if part))
                for i, text in enumerate(expected_notes)
            ]
        actual_notes = [norm(" ".join(p["notes"])) for p in pages]
        add(name, "lo-exported", "notes_text", actual_notes == expected_notes, expected_notes, actual_notes)
        expected_notes_nonempty = sum(1 for t in expected_notes if t)
        actual_notes_nonempty = sum(1 for t in actual_notes if t)
        add(
            name,
            "lo-exported",
            "notes_nonempty_slides",
            actual_notes_nonempty == expected_notes_nonempty,
            expected_notes_nonempty,
            actual_notes_nonempty,
        )

        expected_texts = [norm(t) for t in fixture["slide_texts"]]
        actual_texts = [norm(" ".join(p["body"])) for p in pages]
        add(name, "lo-exported", "slide_text_equal", actual_texts == expected_texts, expected_texts, actual_texts)
        missing_tokens = []
        for i, expected in enumerate(expected_texts):
            actual = actual_texts[i] if i < len(actual_texts) else ""
            missing = sorted(set(tokens(expected)) - set(tokens(actual)))
            if missing:
                missing_tokens.append(f"slide {i}: {missing}")
        add(
            name,
            "lo-exported",
            "slide_text_tokens_subset",
            not missing_tokens,
            "all Deckcraft tokens present",
            "; ".join(missing_tokens) if missing_tokens else "all present",
        )

        if fixture["kind"] == "pptx":
            original = lo / "original-odp" / f"{stem}.odp"
            if not original.exists():
                add(name, "lo-original-vs-exported", "original_file", False, "original ODP", "missing")
                continue
            base_pages = parse_odp(original)
            add(name, "lo-original-vs-exported", "slide_count", len(base_pages) == len(pages), len(base_pages), len(pages))
            base_hidden = [i for i, p in enumerate(base_pages) if p["hidden"]]
            add(name, "lo-original-vs-exported", "hidden", base_hidden == actual_hidden, base_hidden, actual_hidden)
            base_notes = [norm(" ".join(p["notes"])) for p in base_pages]
            add(name, "lo-original-vs-exported", "notes_text", base_notes == actual_notes, base_notes, actual_notes)
            base_texts = [norm(" ".join(p["body"])) for p in base_pages]
            missing_tokens = []
            for i, expected in enumerate(base_texts):
                actual = actual_texts[i] if i < len(actual_texts) else ""
                missing = sorted(set(tokens(expected)) - set(tokens(actual)))
                if missing:
                    missing_tokens.append(f"slide {i}: {missing}")
            add(
                name,
                "lo-original-vs-exported",
                "text_tokens_subset",
                not missing_tokens,
                "original LO tokens present in exported LO readback",
                "; ".join(missing_tokens) if missing_tokens else "all present",
            )
            add(
                name,
                "lo-original-vs-exported",
                "slide_text_equal",
                base_texts == actual_texts,
                base_texts,
                actual_texts,
            )

    (evidence / "lo-compare.tsv").write_text("\n".join(rows) + "\n")
    checks = len(rows) - 1
    print(f"lo-compare: fixture groups checks={checks} mismatches={len(mismatches)}")
    for m in mismatches[:40]:
        print(f"  MISMATCH {m[0]} [{m[1]}] {m[2]}: expected={m[3]!r} actual={m[4]!r}")
    if mismatches:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
