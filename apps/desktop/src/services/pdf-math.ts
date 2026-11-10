/**
 * MathML in, pdfmake runs out.
 *
 * The PDF walker reads the HTML the export renderer produces, and KaTeX's
 * output for one formula is three copies of it: an `<math>` tree for assistive
 * technology, a `<span class="katex-html">` of positioned glyph boxes, and the
 * original TeX in an `<annotation>`. Walking that as ordinary inline markup
 * concatenated all three — `K_3` arrived in the PDF as `K3K_3K3`, and a
 * display line arrived as its own source followed by a jumble of fragments.
 *
 * So the `<math>` tree is the only copy that is read, and it is read as what it
 * is: an expression tree. Structure maps to what the PDF layout engine can
 * actually draw — `msub`/`msup` become pdfmake's own sub/superscript (0.58×
 * size, engine-computed offsets), and `mfrac` becomes a linear numerator /
 * denominator, with parentheses around a half that is not a single atom.
 * Anything unknown still contributes its text, which is the same forgiving rule
 * the rest of the walker follows.
 *
 * A relation can be written on one line and still be unreadable: `p²−p²=KQ` is
 * algebra only because a reader supplies the space. TeX's own spacing rules are
 * replayed in `walkChildren`, which is the one place the sequence of terms is
 * visible — a relation always gets air on both sides, a binary operator gets
 * air only when something precedes it (`−2χ` is a sign, `a − b` is a
 * subtraction), and a subscript stays tight against its base.
 *
 * The fonts are chosen here rather than by the caller: the bundled Inter has no
 * Greek at all and its math coverage stops at `±`, so a formula set in it loses
 * μ, σ, the minus sign and every relation operator. Each character is routed to
 * the face that can draw it — KaTeX Main for symbols, KaTeX Math Italic for
 * variables (the italic algebra a reader expects), KaTeX AMS for the relations
 * only it carries (`≳`, `≲`, `⩾`), and the CJK face for the handful of marks
 * none of the others has (`≠`, `·`, `″`).
 */
import type { Content } from 'pdfmake/interfaces'
import { mathFontFor } from './pdf-fonts'

/** A pdfmake text item that carries text, with the properties this module
 *  sets. Named locally so callers can spread it without an assertion. */
export type MathItem = {
  text: string
  font?: string
  italics?: boolean
  bold?: boolean
  sup?: boolean
  sub?: boolean
  fontSize?: number
  color?: string
}

/** How deep nesting may go before the recursion gives up. A hostile or
 *  malformed tree must not be able to hang the export; KaTeX itself produces
 *  a handful of levels for real formulas. */
const MAX_DEPTH = 24

/** Where a piece of a formula sits relative to the baseline. */
type Sink = 0 | 1 | -1

interface WalkState {
  /** 0 = base size, 1 = superscript, -1 = subscript. */
  sink: Sink
  /** Visual weight for this branch; a bold formula keeps its weight in the
   *  scripts too. */
  bold: boolean
  depth: number
}

/** The run a character belongs in, given the branch it is in.
 *
 *  Variables are italic and everything else is upright, which is the rule
 *  TeX applies and what a reader of `p_1^2` expects. */
function mathFont(codePoint: number, italic: boolean): string {
  return mathFontFor(codePoint, italic)
}

function textItem(text: string, state: WalkState): MathItem {
  const item: MathItem = { text, font: mathFont(text.codePointAt(0) ?? 0, false) }
  if (state.sink === 1) item.sup = true
  else if (state.sink === -1) item.sub = true
  if (state.bold) item.bold = true
  return item
}

function localName(element: Element): string {
  const name = element.localName ?? element.nodeName
  return name.includes(':') ? name.slice(name.indexOf(':') + 1) : name
}

/** The text of every descendant, which is what an unrecognised construct
 *  contributes. */
function rawText(element: Element): string {
  return (element.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** Split a run of characters into one item per face, keeping the sink and the
 *  weight of the branch. */
function runs(text: string, state: WalkState, italic: boolean): MathItem[] {
  const out: MathItem[] = []
  for (const character of text) {
    if (character.trim() === '') {
      if (character === ' ' || character === ' ') {
        out.push({ ...textItem(character, state) })
      }
      continue
    }
    const item: MathItem = { text: character, font: mathFont(character.codePointAt(0) ?? 0, italic) }
    if (state.sink === 1) item.sup = true
    else if (state.sink === -1) item.sub = true
    if (state.bold) item.bold = true
    const last = out[out.length - 1]
    // Merge, so a word is one run: pdfmake measures per item, and a per-glyph
    // array makes its line breaking and kerning wrong for no benefit.
    if (
      last &&
      last.font === item.font &&
      (last.sup ?? false) === (item.sup ?? false) &&
      (last.sub ?? false) === (item.sub ?? false) &&
      (last.bold ?? false) === (item.bold ?? false)
    ) {
      last.text += character
    } else {
      out.push(item)
    }
  }
  return out
}

/** The children of a token element (`mi`, `mn`, `mo`, `mtext`): `<mglyph>` and
 *  friends inside contribute their text, everything else is already text. */
function tokenText(element: Element): string {
  if (element.childElementCount === 0) return element.textContent ?? ''
  return rawText(element)
}

function spaceItem(state: WalkState): MathItem {
  const item: MathItem = { text: ' ', font: mathFont(0x20, false) }
  if (state.bold) item.bold = true
  return item
}

/** True when the last emitted item ends with something a binary operator can
 *  follow: a value. A leading operator, or one right after another operator,
 *  is unary and takes no space before it. */
function endsWithOperand(items: MathItem[]): boolean {
  for (let index = items.length - 1; index >= 0; index -= 1) {
    const text = items[index]!.text.trim()
    if (text === '') continue
    const last = text.slice(-1)
    if (RELATIONS.has(last) || BINARY.has(last) || PUNCTUATION.has(last) || last === '(' || last === '[') {
      return false
    }
    return true
  }
  return false
}

/**
 * Walk the children of a container, inserting the spacing TeX would.
 *
 * The PDF engine lays text out as one run per face, so a formula written
 * `p_1^2-p_2^2=K_1Q` arrives as exactly that string: the reader has to
 * re-derive where the terms begin. TeX's own spacing is the answer, and it
 * needs look-behind — which is why it is applied here, where the sequence of
 * children is visible, rather than per element.
 */
function mergeAdjacent(items: MathItem[]): MathItem[] {
  const out: MathItem[] = []
  for (const item of items) {
    const last = out[out.length - 1]
    if (
      last &&
      last.font === item.font &&
      (last.sup ?? false) === (item.sup ?? false) &&
      (last.sub ?? false) === (item.sub ?? false) &&
      (last.bold ?? false) === (item.bold ?? false) &&
      last.fontSize === item.fontSize
    ) {
      last.text += item.text
    } else {
      out.push({ ...item })
    }
  }
  return out
}

function walkChildren(element: Element, state: WalkState): MathItem[] {
  const out: MathItem[] = []
  for (const child of Array.from(element.children)) {
    const name = localName(child)
    if (name === 'mo') {
      const text = tokenText(child).trim()
      if (RELATIONS.has(text)) {
        // A relation always gets air on both sides, unary or not: `=` is never
        // a prefix.
        out.push(spaceItem(state), ...runs(text, state, false), spaceItem(state))
        continue
      }
      if (PUNCTUATION.has(text)) {
        out.push(...runs(text, state, false), spaceItem(state))
        continue
      }
      if (BINARY.has(text) && endsWithOperand(out)) {
        out.push(spaceItem(state), ...runs(text, state, false), spaceItem(state))
        continue
      }
      // A unary sign (`−2χ`), a bracket, or anything else: no space of its own.
      out.push(...walkElement(child, state))
      continue
    }
    out.push(...walkElement(child, state))
  }
  return mergeAdjacent(out)
}

/** A child of a script element. The base is walked at the baseline; a script is
 *  walked with the sink its case chose, which is why this does NOT reset it. */
function walkScript(element: Element | undefined, state: WalkState): MathItem[] {
  if (!element) return []
  return walkElement(element, { ...state, depth: state.depth + 1 })
}

/** `mfrac` as a linear fraction: numerator, solidus, denominator.
 *
 *  The engine has no rational layout — a stacked fraction is not something a
 *  text run can be — so the division is written inline. That reads correctly
 *  both inline and in a display line, and a fraction that spans a page
 *  boundary stays one paragraph instead of splitting into two halves.
 *
 *  `fontSize: undefined` on every item is deliberate: pdfmake has no "relative
 *  size" and the items a child produced may carry their own, so the size is
 *  left to the paragraph rather than guessed per fraction. */
/** True when a sub-expression is more than one atom, so writing it before or
 *  after a solidus would change what it means. `\frac{a}{b}` never needs
 *  parentheses; `\frac{2-\alpha}{\alpha}` does — without them `2 − α/α` reads
 *  as `2 − (α/α)`, which is the wrong formula. */
function needsParens(element: Element): boolean {
  if (Array.isArray(element.children) && element.children.length > 1) return true
  const text = rawText(element)
  return /[+−=<>≤≥≈≠±×·÷]/.test(text.replace(/^[−+-]/, ''))
}

/** The items of one half of a fraction, parenthesised when it is not a single
 *  atom. */
function fractionHalf(element: Element | undefined, state: WalkState): MathItem[] {
  if (!element) return []
  const items = walkElement(element, state)
  if (items.length === 0 || !needsParens(element)) return items
  const open: MathItem = { text: '(', font: mathFont(0x28, false) }
  const close: MathItem = { text: ')', font: mathFont(0x29, false) }
  if (state.sink === 1) open.sup = close.sup = true
  if (state.sink === -1) open.sub = close.sub = true
  if (state.bold) open.bold = close.bold = true
  return [open, ...items, close]
}

function fraction(element: Element, state: WalkState): MathItem[] {
  const numerator = element.children[0]
  const denominator = element.children[1]
  const inner: WalkState = { ...state, sink: 0, depth: state.depth + 1 }
  // No bundled face has U+2044 (fraction slash); the solidus reads the same at
  // this size and every face has it. Thin spaces around it are what keep
  // `K₁Q/2` from reading as one identifier.
  return [
    ...fractionHalf(numerator, inner),
    spaceItem(state),
    { text: '/', font: mathFont(0x2f, false) },
    spaceItem(state),
    ...fractionHalf(denominator, inner),
  ]
}

/** `mroot` and `msqrt`: the radical with its body in parentheses when the body
 *  is more than one token, so `√x²+y²` cannot be misread. */
function radical(element: Element, state: WalkState): MathItem[] {
  const inner: WalkState = { ...state, sink: 0, depth: state.depth + 1 }
  const bodyEl = localName(element) === 'mroot' ? element.children[0] : element
  const indexEl = localName(element) === 'mroot' ? element.children[1] : undefined
  const body = bodyEl ? walkChildren(bodyEl, inner) : []
  const plain = body.map((item) => item.text).join('')
  const needsParens = localName(element) === 'msqrt' && body.length > 1 && !/^\(.*\)$/.test(plain)
  const items: MathItem[] = [{ text: '√', font: mathFont(0x221a, false) }]
  if (indexEl) {
    const indexText = rawText(indexEl)
    if (indexText) {
      items.push({ text: indexText, font: mathFont(0x221a, false), sup: true })
    }
  }
  if (needsParens) items.push({ text: '(', font: mathFont(0x28, false) })
  items.push(...body)
  if (needsParens) items.push({ text: ')', font: mathFont(0x29, false) })
  return items
}

/** Operators TeX spaces on both sides because they *relate* two expressions.
 *  A formula set without that space reads as a run of letters — `p²−p²=K Q`
 *  versus `p² − p² = KQ` — which is the difference between algebra and a
 *  product code. */
const RELATIONS = new Set([
  '=', '≠', '≤', '≥', '<', '>', '≈', '≃', '≅', '≡', '∝', '∼', '≳', '≲', '≧', '≦',
  '⩾', '⩽', '≫', '≪', '∈', '∉', '⊂', '⊃', '⊆', '⊇', '→', '←', '↔', '⇒', '⇐', '⇔',
  ':',
])

/** Operators that take a space on both sides when they are binary (`a + b`)
 *  and none when they are unary (`−2`). Which one it is depends on what came
 *  before, exactly as it does in TeX. */
const BINARY = new Set(['+', '−', '×', '·', '⋅', '±', '∓', '÷', '∘', '⊕', '⊗', '∧', '∨'])

/** Punctuation that reads with a space after it and none before. */
const PUNCTUATION = new Set([',', ';'])

function walkElement(element: Element, state: WalkState): MathItem[] {
  if (state.depth > MAX_DEPTH) {
    // Past the recursion limit the subtree is written as its text. The face
    // still comes from the per-character route: forcing one face here would
    // put Latin letters in the CJK subset, which has no ASCII.
    const fallback = rawText(element)
    return fallback ? runs(fallback, state, false) : []
  }
  const inner: WalkState = { ...state, depth: state.depth + 1 }
  switch (localName(element)) {
    case 'math':
    case 'mrow':
    case 'mstyle':
    case 'mpadded':
    case 'mphantom':
    case 'merror':
    case 'semantics':
      return walkChildren(element, inner)
    case 'mtext':
      // Verbatim prose inside math (`\text{pref}`, units): upright, but the
      // same face routing as the rest so a Chinese label still draws.
      return runs(tokenText(element), { ...state, sink: state.sink }, false)
    case 'mi': {
      const text = tokenText(element)
      const variant = element.getAttribute('mathvariant')
      const isConstant = text.length > 1 || variant === 'normal' || /[0-9]/.test(text)
      return runs(text, state, !isConstant)
    }
    case 'mn':
      return runs(tokenText(element), state, false)
    case 'mo':
      return runs(tokenText(element), state, false)
    case 'msub':
    case 'msup':
    case 'msubsup': {
      const base = element.children[0]
      const baseItems = walkScript(base, { ...state, sink: 0 })
      const isSub = localName(element) === 'msub'
      const isSup = localName(element) === 'msup'
      const scripts: MathItem[] = []
      if (isSub || localName(element) === 'msubsup') {
        scripts.push(...walkScript(element.children[1], { ...state, sink: -1 }))
      }
      if (isSup) {
        scripts.push(...walkScript(element.children[1], { ...state, sink: 1 }))
      } else if (localName(element) === 'msubsup') {
        scripts.push(...walkScript(element.children[2], { ...state, sink: 1 }))
      }
      return [...baseItems, ...scripts]
    }
    case 'mfrac':
      return fraction(element, state)
    case 'msqrt':
    case 'mroot':
      return radical(element, state)
    case 'mover':
    case 'munder':
    case 'munderover': {
      // An overset is an accent (`\bar`, `\vec`) or a limit (`\sum_{i}^{n}`).
      // The engine can draw neither above the other, so an accent character is
      // written before its base and a limit after it: `x̄` becomes `x̄` when a
      // precomposed glyph exists and `x‾`-free `x` plus nothing when it does
      // not — in which case the TeX source beside the formula says what it was.
      const base = element.children[0]
      const over = element.children[1]
      const under = element.children[2]
      const accent = over ? rawText(over) : ''
      const baseItems = walkScript(base, { ...state, sink: 0 })
      const items: MathItem[] = []
      const ACCENTS: Record<string, string> = {
        '¯': '̄',
        '‾': '̄',
        '^': '̂',
        '˜': '̃',
        '~': '̃',
        '→': '⃗',
        '˙': '̇',
        '¨': '̈',
        'ˇ': '̌',
      }
      const combined = accent in ACCENTS ? (rawText(base ?? element) + ACCENTS[accent]!) : ''
      if (localName(element) === 'mover' && combined && /^.[̀-ͯ]$/u.test(combined)) {
        return runs(combined.normalize('NFC'), state, false)
      }
      items.push(...baseItems)
      if (localName(element) !== 'mover' && under) {
        items.push(...walkScript(under, { ...state, sink: -1 }))
      }
      if (localName(element) !== 'munder' && over) {
        items.push(...walkScript(over, { ...state, sink: 1 }))
      }
      return items
    }
    case 'mtable':
      return walkChildren(element, inner)
    case 'mtr':
      return walkChildren(element, inner)
    case 'mtd':
      return walkChildren(element, inner)
    case 'mspace':
      return [{ text: ' ', font: mathFont(0x20, false) }]
    case 'annotation':
    case 'annotation-xml':
      // The TeX source. Reading it is what produced three copies of every
      // formula in the PDF; the structure above is the only copy needed.
      return []
    default: {
      const fallback = rawText(element)
      if (!fallback) return walkChildren(element, inner)
      return runs(fallback, state, false)
    }
  }
}

/** The runs one `<math>` element becomes, in order. */
export function mathMlToItems(math: Element): MathItem[] {
  return mergeAdjacent(walkChildren(math, { sink: 0, bold: false, depth: 0 }))
}

/**
 * Whether the `<math>` tree contains anything the walker had to lay out as
 * plain text rather than as structure. The caller uses it to decide whether
 * the TeX source is worth keeping in small print under a display formula: a
 * formula that converted exactly does not need its source repeated.
 */
export function mathMlIsExact(math: Element): boolean {
  const exact = new Set([
    'math',
    'mrow',
    'mstyle',
    'mpadded',
    'mphantom',
    'merror',
    'semantics',
    'mtext',
    'mi',
    'mn',
    'mo',
    'msub',
    'msup',
    'msubsup',
    'mfrac',
    'msqrt',
    'mroot',
    'mover',
    'munder',
    'munderover',
    'mtable',
    'mtr',
    'mtd',
    'mspace',
    'annotation',
    'annotation-xml',
  ])
  const walk = (element: Element): boolean => {
    if (!exact.has(localName(element))) return false
    return Array.from(element.children).every(walk)
  }
  return walk(math)
}

/** A display formula as pdfmake content: the expression, and — when the
 *  conversion had to approximate something — the TeX source beneath it, so a
 *  reader who needs the exact layout can still see it. */
export function mathMlToContent(math: Element, options: { display: boolean }): Content[] {
  const items = mathMlToItems(math)
  if (items.length === 0) return []
  const content: Content = {
    text: items,
    alignment: options.display ? 'center' : undefined,
    margin: options.display ? [0, 6, 0, 8] : undefined,
  } as unknown as Content
  if (!options.display || mathMlIsExact(math)) return [content]
  const source = math.querySelector('annotation')?.textContent?.trim() ?? ''
  if (!source) return [content]
  return [
    content,
    {
      text: source,
      fontSize: 8.5,
      color: '#57606a',
      alignment: 'center',
      margin: [0, -4, 0, 8],
    } as unknown as Content,
  ]
}
