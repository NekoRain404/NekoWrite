/**
 * A note card's "Export PDF" opens the app's own preview, on that note.
 *
 * This is the path that used to diverge: the settings section opened the
 * in-app PDF dialog, while the card menu printed through the webview's print
 * dialog. Both now mean the same surface, and the dialog is mounted by the
 * shell rather than by the settings section — a dialog owned by a section the
 * user has not opened is the "built but unreachable" shape this suite exists
 * to catch.
 *
 * The pixel check at the end is deliberate. The PDF once opened with a page
 * frame and no glyphs at all: the bundled CJK face has no ASCII and PDFKit
 * embeds the UI's variable WOFF2 with empty glyphs. A blank page still has a
 * valid page count, so the count alone would pass on that regression; dark
 * pixels in the rendered canvas are what prove text was actually drawn.
 */
import { expect, test } from '@playwright/test'
import { openNote } from './support/editorHarness'

test('the card menu exports the right-clicked note through the shared PDF preview', async ({
  page,
}) => {
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))

  // Long enough to run past one page: the page count is then a reading of
  // WHICH note was laid out, since the active note is a short one.
  const body = [
    // Traditional characters the old GB2312 subset could not draw: the export
    // must keep them on the page, not turn them into blank cells.
    '繁體中文：開關門間長東車國發',
    ...Array.from({ length: 90 }, (_, i) => `Delta paragraph ${i + 1}.`),
  ].join('\n\n')
  await openNote(page, {
    files: { 'test-fixtures/notes/delta.md': `# Delta\n\n${body}\n` },
  })

  // The active note is welcome; the target is delta, which is NOT open.
  await expect(page.locator('.pane.rendered .ProseMirror h1')).toHaveText('Welcome')
  // `openNote` leaves the column in its folder tree; the cards are a mode.
  await page.locator('.nav-item', { hasText: '全部笔记' }).click()
  const card = page.locator('.note-card', { hasText: /delta/i }).first()
  await expect(card).toBeVisible()
  await card.click({ button: 'right' })
  await page.getByRole('menuitem', { name: '导出 PDF' }).click()

  await expect(page.locator('[data-test="export-pdf-dialog"]')).toBeVisible()
  // Wait for the viewer's own ready state: a page count is set before the
  // first paint, so it alone cannot tell a drawn page from a failed render.
  await expect(page.locator('[data-test="pdf-preview"]')).toHaveAttribute('data-status', 'ready', {
    timeout: 60_000,
  })
  await expect(page.locator('[data-test="pdf-error"]')).toHaveCount(0)

  // The dialog was aimed at the card's note, not at the active tab.
  await expect(page.locator('[data-test="export-pdf-dialog"]')).toHaveAttribute(
    'data-note',
    'test-fixtures/notes/delta.md',
  )
  // ...and what it laid out is that note, not a one-page fallback: ninety
  // paragraphs cannot fit on one page.
  await expect(page.locator('[data-test="pdf-page-of"]')).toHaveText(/\/ [2-9]\d* 页/, {
    timeout: 30_000,
  })

  // Text is drawn, not merely paginated: sample the page canvas for ink.
  await expect
    .poll(
      async () =>
        page.evaluate(() => {
          const canvas = document.querySelector<HTMLCanvasElement>('[data-test="pdf-canvas"]')
          if (!canvas || canvas.width === 0) return 0
          const context = canvas.getContext('2d')
          if (!context) return 0
          const width = Math.min(canvas.width, 600)
          const height = Math.min(canvas.height, 600)
          const data = context.getImageData(0, 0, width, height).data
          let dark = 0
          for (let i = 0; i < data.length; i += 4) {
            // A transparent canvas reads as RGB 0,0,0, so count ink only where the
            // pixel actually exists.
            if (data[i + 3]! > 0 && (data[i]! < 200 || data[i + 1]! < 200 || data[i + 2]! < 200)) {
              dark += 1
            }
          }
          return dark
        }),
      { timeout: 20_000 },
    )
    .toBeGreaterThan(200)

  // Opening the preview did not switch the note behind it.
  await expect(page.locator('.pane.rendered .ProseMirror h1')).toHaveText('Welcome')
  expect(errors).toEqual([])
})


test('a Traditional Chinese note keeps its characters on the page', async ({ page }) => {
  // The CJK face used to be a GB2312 subset: it had no traditional characters,
  // so a zh-Hant note exported as blank cells. Ink on a page whose ONLY text is
  // traditional is what proves the Big5 coverage reached the PDF.
  await openNote(page, {
    files: {
      'test-fixtures/traditional.md': '# 繁體中文\n\n開關門間長東車國發說個們來時會無為與後發國東車長門問間開關\n',
    },
  })
  await page.locator('.nav-item', { hasText: '全部笔记' }).click()
  const card = page.locator('.note-card', { hasText: /traditional|繁體/ }).first()
  await expect(card).toBeVisible()
  await card.click({ button: 'right' })
  await page.getByRole('menuitem', { name: '导出 PDF' }).click()

  await expect(page.locator('[data-test="pdf-preview"]')).toHaveAttribute('data-status', 'ready', {
    timeout: 60_000,
  })
  await expect
    .poll(
      async () =>
        page.evaluate(() => {
          const canvas = document.querySelector<HTMLCanvasElement>('[data-test="pdf-canvas"]')
          if (!canvas || canvas.width === 0) return 0
          const context = canvas.getContext('2d')
          if (!context) return 0
          const data = context.getImageData(
            0,
            0,
            Math.min(canvas.width, 600),
            Math.min(canvas.height, 600),
          ).data
          let dark = 0
          for (let i = 0; i < data.length; i += 4) {
            if (data[i + 3]! > 0 && (data[i]! < 200 || data[i + 1]! < 200 || data[i + 2]! < 200)) {
              dark += 1
            }
          }
          return dark
        }),
      { timeout: 20_000 },
    )
    .toBeGreaterThan(200)
})

/** A real 600x300 PNG: enough coloured area that a page which drew it cannot
 *  be mistaken for one that only drew its alt text. */
const PHOTO_PNG =
  'iVBORw0KGgoAAAANSUhEUgAAAlgAAAEsCAIAAACQX1rBAAAEmklEQVR4nO3XUQ2EQBAFwYWcmJWFNOQgCxc3JF1l4M1fZ45n7wUAVef0AQAwSQgBSBNCANKEEIA0IQQgTQgBSBNCANKEEIA0IQQgTQgBSBNCANKEEIA0IQQgTQgBSBNCANKEEIA0IQQgTQgBSBNCANKEEIA0IQQgTQgBSBNCANKEEIA0IQQgTQgBSBNCANKEEIA0IQQgTQgBSBNCANKEEIA0IQQgTQgBSBNCANKEEIA0IQQgTQgBSBNCANJ+U8PXuqemAfime13/H/URApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQJoQApAmhACkCSEAaUIIQNrx7D19AwCM8RECkCaEAKQJIQBpQghAmhACkCaEAKQJIQBpQghAmhACkCaEAKQJIQBpQghAmhACkCaEAKQJIQBpQghAmhACkCaEAKQJIQBpQghAmhACkCaEAKQJIQBpQghAmhACkCaEAKQJIQBpQghAmhACkCaEAKQJIQBpQghAmhACkCaEAKQJIQBpQghAmhACkCaEAKS9enkGibet2vgAAAAASUVORK5CYII='

/** A vector chart, base64. The vault stores SVG like any other picture, and
 *  the PDF engine cannot embed one — the export has to redraw it as a raster. */
const VECTOR_SVG =
  'PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI2MDAiIGhlaWdodD0iMzAwIj48cmVjdCB3aWR0aD0iNjAwIiBoZWlnaHQ9IjMwMCIgZmlsbD0iIzIyNjZjYyIvPjxjaXJjbGUgY3g9IjE1MCIgY3k9IjE1MCIgcj0iMTAwIiBmaWxsPSIjZmZkZDU1Ii8+PC9zdmc+'

test('a note with a vector and a raster picture draws both pictures', async ({ page }) => {
  await openNote(page, {
    doc: [
      '# Pictures',
      '',
      '![vector diagram](welcome_assets/diagram.svg)',
      '',
      '![photo](welcome_assets/pic.png)',
      '',
      ...Array.from({ length: 40 }, (_, i) => `Filler paragraph ${i + 1}.`),
      '',
    ].join('\n'),
    attachments: {
      'welcome_assets/diagram.svg': VECTOR_SVG,
      'welcome_assets/pic.png': PHOTO_PNG,
    },
  })
  await page.locator('.nav-item', { hasText: '全部笔记' }).click()
  const card = page.locator('.note-card').first()
  await expect(card).toBeVisible()
  await card.click({ button: 'right' })
  await page.getByRole('menuitem', { name: '导出 PDF' }).click()

  await expect(page.locator('[data-test="pdf-preview"]')).toHaveAttribute('data-status', 'ready', {
    timeout: 60_000,
  })
  await expect(page.locator('[data-test="export-pdf-error"]')).toHaveCount(0)

  // The picture is drawn, not described: sample the page canvas for the
  // saturated colours both fixtures are made of. Alt text would leave the
  // page monochrome.
  await expect
    .poll(
      async () =>
        page.evaluate(() => {
          const canvas = document.querySelector<HTMLCanvasElement>('[data-test="pdf-canvas"]')
          if (!canvas || canvas.width === 0) return 0
          const context = canvas.getContext('2d')
          if (!context) return 0
          const data = context.getImageData(0, 0, canvas.width, canvas.height).data
          let colourful = 0
          for (let i = 0; i < data.length; i += 4 * 41) {
            const r = data[i]!
            const g = data[i + 1]!
            const b = data[i + 2]!
            if (Math.max(r, g, b) - Math.min(r, g, b) > 60) colourful += 1
          }
          return colourful
        }),
      { timeout: 20_000 },
    )
    .toBeGreaterThan(500)
})

test('the preview scrolls through every page instead of showing one', async ({ page }) => {
  // Twelve pages of filler: one canvas with page buttons was the old reader,
  // and a wheel that stops after the first page is the defect this pins.
  const body = Array.from({ length: 240 }, (_, i) => `Long paragraph ${i + 1}.`).join('\n\n')
  await openNote(page, { files: { 'test-fixtures/notes/long.md': `# Long\n\n${body}}\n` } })
  await page.locator('.nav-item', { hasText: '全部笔记' }).click()
  const card = page.locator('.note-card', { hasText: /long/i }).first()
  await expect(card).toBeVisible()
  await card.click({ button: 'right' })
  await page.getByRole('menuitem', { name: '导出 PDF' }).click()

  await expect(page.locator('[data-test="pdf-preview"]')).toHaveAttribute('data-status', 'ready', {
    timeout: 60_000,
  })
  const viewport = page.locator('[data-test="pdf-viewport"]')
  const before = await viewport.evaluate((el) => ({
    scrollHeight: el.scrollHeight,
    clientHeight: el.clientHeight,
  }))
  expect(before.scrollHeight).toBeGreaterThan(before.clientHeight * 3)
  await expect(page.locator('[data-test="pdf-page-of"]')).toHaveText(/第 1 \/ /)

  await viewport.hover()
  await page.mouse.wheel(0, 1400)
  await expect
    .poll(async () => viewport.evaluate((el) => el.scrollTop), { timeout: 10_000 })
    .toBeGreaterThan(400)
  // The page readout follows the scroll, and the canvas for the page now on
  // screen exists — a scroll surface with no page drawn in it is not a reader.
  await expect(page.locator('[data-test="pdf-page-of"]')).not.toHaveText(/第 1 \/ /)
  await expect(page.locator('[data-test="pdf-canvas"]').first()).toBeVisible()
})
