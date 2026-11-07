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
  const body = Array.from({ length: 90 }, (_, i) => `Delta paragraph ${i + 1}.`).join('\n\n')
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
