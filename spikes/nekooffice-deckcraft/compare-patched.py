#!/usr/bin/env python3
"""Compare the baseline Deckcraft external evidence with the isolated patched-copy evidence."""
import csv
import hashlib
import json
import pathlib
import sys
import zipfile

DECK = "tdf146223.pptx"
NOTES_DECK = "tdf149865.pptx"


def load_json(path):
    return json.loads(path.read_text())


def load_tsv(path):
    with path.open(newline="") as f:
        return list(csv.DictReader(f, delimiter="\t"))


def main():
    spike = pathlib.Path(sys.argv[1])
    base_ev = spike / "evidence"
    patched_ev = base_ev / "patched"
    base = load_json(base_ev / "external/external-results.json")
    patched = load_json(patched_ev / "external/external-results.json")
    base_fixtures = {f["file"]: f for f in base["fixtures"]}
    patched_fixtures = {f["file"]: f for f in patched["fixtures"]}

    rows = ["check\tbaseline\tpatched\tresult\tdetail"]
    failed = 0

    def add(name, ok, baseline, patched, detail=""):
        nonlocal failed
        if not ok:
            failed += 1
        rows.append(f"{name}\t{baseline}\t{patched}\t{'PASS' if ok else 'FAIL'}\t{detail}")

    def zip_notes_xml(pptx, contains):
        with zipfile.ZipFile(pptx) as z:
            for name in z.namelist():
                if name.endswith("notesSlide1.xml"):
                    return contains.encode() in z.read(name)
        return False

    def zip_has_audio(pptx):
        with zipfile.ZipFile(pptx) as z:
            names = [n for n in z.namelist() if n.lower().endswith(".wav")]
            slide = z.read("ppt/slides/slide1.xml").decode("utf-8", "ignore") if "ppt/slides/slide1.xml" in z.namelist() else ""
            rels = ""
            for n in z.namelist():
                if n.endswith("slide1.xml.rels"):
                    rels = z.read(n).decode("utf-8", "ignore")
            return names, ("<p:audio>" in slide or "<p:audio " in slide) and "sndTgt" in slide, "/relationships/audio" in rels

    # 1. LO comparison before/after.
    base_lo = {(r["fixture"], r["group"], r["check"]): r["pass"] for r in load_tsv(base_ev / "lo-compare.tsv")}
    patched_lo = {(r["fixture"], r["group"], r["check"]): r["pass"] for r in load_tsv(patched_ev / "lo-compare.tsv")}
    base_fail = sorted(k for k, v in base_lo.items() if v != "true")
    patched_fail = sorted(k for k, v in patched_lo.items() if v != "true")
    expected_fail = sorted(
        [(DECK, "lo-original-vs-exported", "notes_text"), (NOTES_DECK, "lo-original-vs-exported", "notes_text")]
    )
    add("lo-checks.count", len(base_lo) == len(patched_lo) == 94, len(base_lo), len(patched_lo))
    add("lo-checks.baseline-mismatches", base_fail == expected_fail, len(base_fail), len(patched_fail), f"{base_fail}")
    add("lo-checks.patched-no-mismatches", not patched_fail, len(base_fail), len(patched_fail), f"{patched_fail}")
    regressions = sorted(k for k in base_lo if base_lo[k] == "true" and patched_lo.get(k) != "true")
    add("lo-checks.no-baseline-pass-regressed", not regressions, 0, len(regressions), f"{regressions[:5]}")

    # 2. D2 notes slide number.
    for name, expected in [(NOTES_DECK, [True]), (DECK, [True, False])]:
        b = base_fixtures[name]
        p = patched_fixtures[name]
        add(
            f"d2.{name}.notes_slide_numbers",
            p.get("notes_slide_numbers") == expected and "notes_slide_numbers" not in b,
            "field absent" if "notes_slide_numbers" not in b else b.get("notes_slide_numbers"),
            p.get("notes_slide_numbers"),
        )
        base_export = base_ev / "external/exports" / f"{name[:-5]}.exported.pptx"
        patched_export = patched_ev / "external/exports" / f"{name[:-5]}.exported.pptx"
        add(
            f"d2.{name}.exported-xml-sldNum",
            zip_notes_xml(patched_export, 'type="sldNum"')
            and zip_notes_xml(patched_export, 'type="slidenum"')
            and zip_notes_xml(patched_export, "<a:fld")
            and not zip_notes_xml(base_export, "sldNum")
            and not zip_notes_xml(base_export, "slidenum"),
            "no sldNum/slidenum",
            "sldNum+slidenum+fld",
        )
    for name in [DECK, NOTES_DECK]:
        key = (name, "lo-original-vs-exported", "notes_text")
        add(
            f"d2.{name}.lo-notes-text",
            base_lo.get(key) == "false" and patched_lo.get(key) == "true",
            base_lo.get(key),
            patched_lo.get(key),
        )

    # 3. D1 animation sound.
    anim = "animation-sound-embedded.pptx"
    b = base_fixtures[anim]
    p = patched_fixtures[anim]
    add("d1.import-media-count", b.get("media") == 0 and p.get("media") == 1, b.get("media"), p.get("media"))
    add("d1.timing-audio-count", p.get("timing_audio_counts") == [1], "field absent", p.get("timing_audio_counts"))
    base_export = base_ev / "external/exports/animation-sound-embedded.exported.pptx"
    patched_export = patched_ev / "external/exports/animation-sound-embedded.exported.pptx"
    b_names, b_timing, b_rel = zip_has_audio(base_export)
    p_names, p_timing, p_rel = zip_has_audio(patched_export)
    orig_wav = zipfile.ZipFile(spike / "samples/animation-sound-embedded.pptx").read("ppt/media/audio1.wav")
    with zipfile.ZipFile(patched_export) as z:
        patched_wav = z.read(p_names[0]) if p_names else b""
    add(
        "d1.export-audio-part",
        not b_names and bool(p_names) and hashlib.sha256(patched_wav).hexdigest() == hashlib.sha256(orig_wav).hexdigest(),
        f"wav={b_names}",
        f"wav={p_names} sha256={hashlib.sha256(patched_wav).hexdigest()[:16]}",
    )
    add(
        "d1.export-timing-relation",
        not b_timing and p_timing and not b_rel and p_rel,
        f"timing={b_timing} audio_rel={b_rel}",
        f"timing={p_timing} audio_rel={p_rel}",
    )
    add("d1.model-losses", p.get("roundtrip", {}).get("losses") == [] and p.get("roundtrip", {}).get("ok") is True, "[]", p.get("roundtrip", {}).get("losses"))

    # 4. D9 ODP explicit refusal.
    for name in ["tdf163343.odp", "ooo72169-1.odp", "test-slide-name-fields.odp"]:
        b = base_fixtures[name]
        p = patched_fixtures[name]
        add(
            f"d9.{name}.sniff_odp",
            b.get("sniff") is False and p.get("sniff") is False and p.get("sniff_odp") is True,
            "field absent" if "sniff_odp" not in b else b.get("sniff_odp"),
            p.get("sniff_odp"),
        )
        add(
            f"d9.{name}.unsupported-error",
            p.get("import_ok") is False
            and "not a PPTX file" in (b.get("error") or "")
            and "OpenDocument Presentation (.odp) is not supported" in (p.get("error") or ""),
            (b.get("error") or "")[:60],
            p.get("error"),
        )

    # 5. No regression across the other fixtures and round trips.
    for name in sorted(base_fixtures):
        if name not in patched_fixtures:
            add(f"regression.{name}.present", False, "present", "missing")
            continue
        b = base_fixtures[name]
        p = patched_fixtures[name]
        if name.endswith(".pptx"):
            keys = ["slides", "masters", "layouts", "kept_parts", "sections", "notes_slides", "hidden", "slide_texts", "notes_texts", "shape_kinds"]
            same = all(b.get(k) == p.get(k) for k in keys)
            add(
                f"regression.{name}.shape",
                same and p.get("import_ok") is True and p.get("validate_problems") == [] and p.get("roundtrip", {}).get("ok") is True,
                "import_ok validate 0",
                f"import_ok={p.get('import_ok')} validate={len(p.get('validate_problems', []))} losses={len(p.get('roundtrip', {}).get('losses', []))}",
            )
            if name != anim:
                add(
                    f"regression.{name}.media-unchanged",
                    b.get("media") == p.get("media") and b.get("media_names") == p.get("media_names"),
                    f"{b.get('media')} {b.get('media_names')}",
                    f"{p.get('media')} {p.get('media_names')}",
                )
            add(
                f"regression.{name}.missing-entries",
                b.get("export", {}).get("missing_original_entries") == p.get("export", {}).get("missing_original_entries"),
                b.get("export", {}).get("missing_original_entries"),
                p.get("export", {}).get("missing_original_entries"),
            )
            add(
                f"regression.{name}.hit",
                all(b["hit"].get(k) == p["hit"].get(k) for k in ["tested", "some", "self", "text", "hidden_tested", "hidden_leaks"]),
                f"{b['hit'].get('tested')}/{b['hit'].get('self')}/leaks={b['hit'].get('hidden_leaks')}",
                f"{p['hit'].get('tested')}/{p['hit'].get('self')}/leaks={p['hit'].get('hidden_leaks')}",
            )
        elif name.endswith(".odp"):
            add(f"regression.{name}.rejected", b.get("import_ok") is False and p.get("import_ok") is False, "rejected", "rejected")
        else:
            add(
                f"regression.{name}.generated",
                b.get("slides") == p.get("slides")
                and b.get("hidden") == p.get("hidden")
                and b.get("notes_texts") == p.get("notes_texts")
                and b.get("slide_texts") == p.get("slide_texts")
                and p.get("roundtrip", {}).get("ok") is True,
                "unchanged",
                "unchanged",
            )

    conversions = load_tsv(patched_ev / "lo-conversions.tsv")
    bad_conv = [r for r in conversions if r["exit_code"] != "0" or r["produced"] != "yes"]
    add(
        "lo.patched-conversions",
        len(conversions) == 17 and not bad_conv,
        "17 conversions",
        f"{len(conversions)} conversions bad={len(bad_conv)}",
    )

    out = patched_ev / "before-after.tsv"
    out.write_text("\n".join(rows) + "\n")
    total = len(rows) - 1
    print(f"compare-patched: checks={total} failed={failed}")
    for row in rows[1:]:
        if row.split("\t")[3] == "FAIL":
            print("  FAIL", row)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
