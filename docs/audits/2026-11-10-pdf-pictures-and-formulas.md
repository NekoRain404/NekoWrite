# PDF export: pictures and formulas, 2026-11-10

Two reader reports — "some images do not show in the PDF" and "formulas are
still not right" — traced to one shared cause and two narrower ones. This note
records what each defect actually was, because both had a plausible-looking
implementation in front of them and neither was visible to the counts that were
already being asserted.

The gate on the final commit: `verify` 6366 tests, `fmt`, `clippy` 109 (ceiling
110), the three instruments, `scripts` 89 checks, harness 5, `build`, Rust 1475
across 86 targets, Playwright 307 — all green.

## Pictures

| Defect | Why the existing checks missed it | Fix | Evidence |
|---|---|---|---|
| Vector pictures (SVG) never reached the PDF; they arrived as their alt text | The export's image sanitiser refuses `data:image/svg+xml` **on purpose** (an SVG payload is a document, and a document can carry script). That rule is right for a saved `.html`; the PDF path inherited it. 126 of the vault's image references are SVG | The resolver draws each picture once through the webview and hands the destination a PNG — the only shape the PDF engine embeds. Vectors are drawn at 2× their declared size, capped at 2400 px | `image-raster.test.ts` (18); e2e exports one SVG and one PNG and samples both colours on the page canvas |
| WebP/GIF/AVIF attachments **failed the whole export** (`Unknown image format`) | The same allowlist passes them, and the PDF engine cannot decode them; nothing between the two ever asked | The `'pdf'` image target: `pdfReadableImage` re-encodes anything that is not PNG/JPEG | same |
| A picture taller than the page was clipped, not scaled | The cap was `width × 1.5`, unrelated to the printable height | Capped at `contentHeightPt` | `pdf-html.test.ts` |
| A picture that shared a paragraph with words vanished | The block walker treated any `<p>` with text as text-only | The words and the picture are both emitted | `pdf-html.test.ts` |
| A mislabelled picture (SVG bytes under a `.png` name — which a vault, being the user's own directory, can hold) failed decoding | The declared MIME was trusted | The MIME is sniffed from the bytes; the declared one is only a fallback | `sniffImageMime` / `relabelDataUrl` tests |

Measured on the reader's own report (40 pictures, 53 pages). Before the change
the walker's sanitiser returned `null` for every `data:image/svg+xml` payload and
the renderer emitted the `alt` text with no `src` — reproduced by driving the
real renderer and walker from the Playwright page. After it, `pdfimages -list`
reports the embedded pictures (the first is on page 8, because the report opens
with a table of contents), and the preview canvas on a picture page samples
3 736 coloured pixels.

## Formulas

KaTeX writes one formula as three copies: a `<math>` tree, a
`<span class="katex-html">` of positioned glyph boxes, and the TeX source in an
`<annotation>`. The PDF walker read all three as ordinary inline markup, so
`$K_3$` reached the page as `K3K_3K3` and a display line arrived as its own
source followed by fragments.

| Defect | Fix | Evidence |
|---|---|---|
| Three copies concatenated | Only the `<math>` tree is read, as an expression tree | `pdf-math.test.ts` (20), on real KaTeX output |
| Scripts lost their baseline | `msub`/`msup` map to pdfmake's own `sub`/`sup`; the sink propagates into the script and resets on the base | same |
| Fractions and roots ambiguous | `mfrac` becomes `numerator / denominator`, parenthesising a half that is not one atom; `msqrt`/`mroot` keep their radicand parenthesised when compound | same |
| Formulas set without spacing read as one identifier | TeX's rules replay in `walkChildren`: relations get air on both sides, a binary operator only when an operand precedes it, scripts stay tight | same |
| Greek, the minus sign and relations were blank | Inter has no Greek; the CJK subset has no `−` or `∂`. Three KaTeX faces are now bundled (Main, Math Italic, AMS — 88 KB) and each character is routed to the face that carries it, from coverage tables measured against the files | `mathFontFor` tests |
| `\gtrsim` (U+2273) was a blank cell | It exists in exactly one bundled file — KaTeX AMS — which was not bundled until this round | routing test |
| Body-text `×10⁻¹⁰` lost its exponent | No bundled face has the Unicode superscripts; they are drawn as engine scripts instead | `pdf-html` test |
| Body-text `(2−α)/α` lost its minus | `runFont` routed by "is it in the Latin block"; Inter carries `−` above it and Noto does not | routing test |
| The glyph-coverage scan read a formula three times over | `plainText` collapses each KaTeX wrapper to its MathML text | `pdf-math.test.ts` |

## Left open

- **Multi-line aligned systems** (`aligned`, `cases`) are laid out linearly.
  There is no cross-line alignment reading, and no test asserts one.
- **Chinese inside `\text{}`** draws, but no test measures how it is spaced
  against the Latin around it.
- **Stacked fractions** are written linearly on purpose. The engine has no
  rational layout, and a two-line approximation paginates apart.
