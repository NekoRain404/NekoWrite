/**
 * Surface area for an export's pictures.
 *
 * Two exports are narrower than the browser that made them:
 *
 *  - The PDF engine decodes PNG and JPEG only. A WebP or AVIF reaches it as a
 *    `data:` path it tries to open as a file, and the whole export fails with
 *    an `ENOENT` naming the payload.
 *  - The saved `.html` goes through an allowlist that refuses
 *    `data:image/svg+xml` on purpose (an SVG payload is a document that can
 *    carry script). An inlined SVG therefore became alt text in the one export
 *    that claims to be self-contained.
 *
 * Both are answered by drawing the picture once through the webview's decoder
 * and handing the destination a PNG. That is the PDF engine's only supported
 * shape and a format the HTML sanitiser already allows. Vectors lose their
 * infinite resolution, so they are drawn at twice their declared size (capped)
 * rather than at 1:1 — a chart stays legible at print scale.
 *
 * Nothing here is on a startup path: it runs only while resolving an export.
 */

/** The longest side of a rasterised picture, in device pixels. A 4000px-wide
 *  chart drawn at 2× would be 8000px and several megabytes of base64 for a
 *  picture that prints at 17cm; this keeps an export's images in the same size
 *  class as the originals. */
export const RASTER_MAX_EDGE = 2400

/** Vector sources are drawn larger than their nominal box: they declare a size
 *  in CSS pixels, and a PDF page is printed at roughly twice that density. */
const VECTOR_SCALE = 2

/** The MIME a `data:` URL declares, or `''` when it declares none. */
export function dataUrlMime(url: string): string {
  const match = /^data:([^;,]+)[;,]/.exec(url)
  return match ? match[1]!.toLowerCase() : ''
}

/** The payload bytes of a `data:` URL, or null when it holds no base64. */
export function dataUrlBytes(url: string): Uint8Array | null {
  const comma = url.indexOf(',')
  if (comma < 0) return null
  const payload = url.slice(comma + 1)
  try {
    // Percent-encoded payloads are legal in a data URL and some tools write
    // SVG that way; the base64 branch is the common one.
    const binary = /;base64,/i.test(url.slice(0, comma + 1))
      ? atob(payload)
      : decodeURIComponent(payload)
    const bytes = new Uint8Array(binary.length)
    for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index)
    return bytes
  } catch {
    return null
  }
}

const ascii = (bytes: Uint8Array, start: number, length: number): string =>
  String.fromCharCode(...bytes.subarray(start, start + length))

/**
 * The format a payload actually is, from its magic bytes.
 *
 * The declared type is not trustworthy. A vault is a user's own directory: an
 * image saved as `.png` can hold a JPEG, a file served through the media
 * channel can arrive with no `Content-Type` at all, and a test fixture can
 * label SVG bytes as PNG. The PDF engine trusts the payload, so the decision
 * to pass a picture through unchanged has to be made from the bytes too —
 * otherwise a mislabelled SVG reaches PDFKit as a PNG it cannot decode and the
 * whole export fails.
 */
export function sniffImageMime(bytes: Uint8Array): string | null {
  if (bytes.length >= 8 && bytes[0] === 0x89 && ascii(bytes, 1, 3) === 'PNG') return 'image/png'
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return 'image/jpeg'
  }
  if (bytes.length >= 4 && ascii(bytes, 0, 4) === 'GIF8') return 'image/gif'
  if (bytes.length >= 12 && ascii(bytes, 0, 4) === 'RIFF' && ascii(bytes, 8, 4) === 'WEBP') {
    return 'image/webp'
  }
  if (bytes.length >= 2 && bytes[0] === 0x42 && bytes[1] === 0x4d) return 'image/bmp'
  if (
    bytes.length >= 4 &&
    ((bytes[0] === 0x49 && bytes[1] === 0x49 && bytes[2] === 0x2a && bytes[3] === 0x00) ||
      (bytes[0] === 0x4d && bytes[1] === 0x4d && bytes[2] === 0x00 && bytes[3] === 0x2a))
  ) {
    return 'image/tiff'
  }
  if (bytes.length >= 12 && ascii(bytes, 4, 4) === 'ftyp') {
    const brand = ascii(bytes, 8, 4)
    if (brand === 'avif' || brand === 'avis') return 'image/avif'
  }
  // SVG is text: skip a BOM and whitespace, then look for the root element.
  let start = 0
  if (bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf) start = 3
  while (start < bytes.length && (bytes[start] === 0x20 || bytes[start] === 0x0a || bytes[start] === 0x0d || bytes[start] === 0x09)) start += 1
  if (bytes[start] === 0x3c) {
    const head = ascii(bytes, start, Math.min(512, bytes.length - start))
    if (/<svg[\s>]/i.test(head) || /^<\?xml/i.test(head)) return 'image/svg+xml'
  }
  return null
}

/** The MIME a picture really is: what its bytes say, else what the URL claims.
 *  The bytes win because the destinations decide from the MIME. */
export function effectiveImageMime(url: string): string {
  const bytes = dataUrlBytes(url)
  return (bytes ? sniffImageMime(bytes) : null) ?? dataUrlMime(url)
}

/** True when the PDF engine can embed the payload without help. */
export function isPdfReadable(mime: string): boolean {
  return mime === 'image/png' || mime === 'image/jpeg' || mime === 'image/jpg'
}

/** The decoded text of a `data:` URL, for the SVG header parse below. */
function dataUrlText(url: string): string {
  const comma = url.indexOf(',')
  if (comma < 0) return ''
  const payload = url.slice(comma + 1)
  try {
    if (/;base64,/i.test(url.slice(0, comma + 1))) return atob(payload)
    return decodeURIComponent(payload)
  } catch {
    return ''
  }
}

/**
 * The size an SVG announces about itself.
 *
 * WebKit reports `naturalWidth` 0 for an SVG whose root only declares a
 * `viewBox`, and a canvas drawn from it comes out blank. The markup is the only
 * place that number exists, so it is parsed here.
 */
export function svgIntrinsicSize(svg: string): { width: number; height: number } | null {
  const open = /<svg\b[^>]*>/i.exec(svg)?.[0]
  if (!open) return null
  const length = (name: string): number | null => {
    const match = new RegExp(
      `\\b${name}\\s*=\\s*["']\\s*([0-9.]+)(?:px|pt|mm|cm|in)?\\s*["']`,
      'i',
    ).exec(open)
    const value = match ? Number.parseFloat(match[1]!) : Number.NaN
    return Number.isFinite(value) && value > 0 ? value : null
  }
  const width = length('width')
  const height = length('height')
  if (width !== null && height !== null) return { width, height }
  const viewBox =
    /\bviewBox\s*=\s*["']\s*([-0-9.]+)[\s,]+([-0-9.]+)[\s,]+([0-9.]+)[\s,]+([0-9.]+)\s*["']/i.exec(
      open,
    )
  if (!viewBox) return width !== null ? { width, height: width } : null
  const boxWidth = Number.parseFloat(viewBox[3]!)
  const boxHeight = Number.parseFloat(viewBox[4]!)
  if (!(boxWidth > 0) || !(boxHeight > 0)) return null
  return { width: boxWidth, height: boxHeight }
}

/**
 * The same bytes, labelled with the format they actually are.
 *
 * A decoder trusts a `data:` URL's declared type. A vault file can be served
 * under the wrong one — an SVG saved as `.png`, a host that answers every
 * attachment as `image/png` — and then a picture that is perfectly good fails
 * to decode for the only reason that its label lied. The sniffed type wins.
 */
export function relabelDataUrl(url: string): string {
  const bytes = dataUrlBytes(url)
  if (!bytes) return url
  const actual = sniffImageMime(bytes)
  if (actual === null || actual === dataUrlMime(url)) return url
  let binary = ''
  for (let index = 0; index < bytes.length; index += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(index, index + 0x8000))
  }
  return `data:${actual};base64,${btoa(binary)}`
}

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image()
    image.addEventListener('load', () => resolve(image), { once: true })
    image.addEventListener('error', () => reject(new Error('the image could not be decoded')), {
      once: true,
    })
    image.src = src
  })
}

/**
 * The picture as a PNG `data:` URL, drawn through the webview's decoder.
 *
 * A failing decode throws rather than returning a placeholder: the caller
 * still has the alt text branch, and a picture that drew as a white square is
 * worse than one that drew as its description.
 */
export async function rasterizeToPng(dataUrl: string): Promise<string> {
  const mime = effectiveImageMime(dataUrl)
  const image = await loadImage(relabelDataUrl(dataUrl))
  let width = image.naturalWidth
  let height = image.naturalHeight
  if (mime === 'image/svg+xml' && (width <= 0 || height <= 0)) {
    const declared = svgIntrinsicSize(dataUrlText(dataUrl))
    if (!declared) throw new Error('the SVG has no intrinsic size to draw')
    width = declared.width
    height = declared.height
  }
  if (!(width > 0) || !(height > 0)) throw new Error('the image has no intrinsic size to draw')

  const vector = mime === 'image/svg+xml'
  const longest = Math.max(width, height)
  const scale = Math.min(vector ? VECTOR_SCALE : 1, RASTER_MAX_EDGE / longest)
  const drawWidth = Math.max(1, Math.round(width * scale))
  const drawHeight = Math.max(1, Math.round(height * scale))

  const canvas = document.createElement('canvas')
  canvas.width = drawWidth
  canvas.height = drawHeight
  const context = canvas.getContext('2d')
  if (!context) throw new Error('this webview has no 2d canvas')
  context.drawImage(image, 0, 0, drawWidth, drawHeight)
  const png = canvas.toDataURL('image/png')
  if (!png.startsWith('data:image/png')) throw new Error('the webview could not encode a PNG')
  return png
}

/**
 * The same picture, in a form the PDF engine can embed.
 *
 * Formats it already reads are returned untouched: a PNG must not be decoded
 * and re-encoded, which would grow it and lose its exact pixels.
 */
export async function pdfReadableImage(dataUrl: string): Promise<string> {
  return isPdfReadable(effectiveImageMime(dataUrl)) ? dataUrl : rasterizeToPng(dataUrl)
}

/** The same picture, in a form the exported HTML's sanitiser accepts. Only SVG
 *  needs it; every raster format the app imports is already on the allowlist. */
export async function htmlReadableImage(dataUrl: string): Promise<string> {
  return effectiveImageMime(dataUrl) === 'image/svg+xml' ? rasterizeToPng(dataUrl) : dataUrl
}
