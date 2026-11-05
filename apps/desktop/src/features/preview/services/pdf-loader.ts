/**
 * The one place that touches pdf.js.
 *
 * pdf.js is a large module, so it is imported dynamically: a vault that never
 * opens a PDF pays nothing for this feature. The worker URL, on the other
 * hand, is a static `?url` import — Vite only emits the asset, and the browser
 * does not fetch the worker source until `new Worker` runs.
 */
import type { PDFDocumentProxy } from 'pdfjs-dist'
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url'

export interface OpenedPdf {
  document: PDFDocumentProxy
  /** Destroy the document, stop its worker and release its port. Idempotent. */
  dispose(): Promise<void>
}

type PdfjsModule = typeof import('pdfjs-dist')

let pdfjsModule: Promise<PdfjsModule> | null = null

function loadPdfjs(): Promise<PdfjsModule> {
  pdfjsModule ??= import('pdfjs-dist').catch((error: unknown) => {
    // Do not cache a failed chunk load: a transient network/build error should
    // be retryable by opening the file again.
    pdfjsModule = null
    throw error
  })
  return pdfjsModule
}

/**
 * Open one PDF with a worker of its own.
 *
 * `GlobalWorkerOptions.workerPort` is global state, but pdf.js reads it
 * synchronously inside `getDocument`. There is no `await` between assigning
 * the port and calling `getDocument`, so two concurrent opens cannot observe
 * each other's worker.
 */
export async function openPdf(url: string): Promise<OpenedPdf> {
  const pdfjs = await loadPdfjs()
  const worker = new Worker(workerUrl, { type: 'module' })
  pdfjs.GlobalWorkerOptions.workerPort = worker

  let document: PDFDocumentProxy
  try {
    document = await pdfjs.getDocument({ url, isEvalSupported: false }).promise
  } catch (error) {
    // A rejected load (a password, a corrupt file, a refused asset URL) never
    // produces a document to dispose, but the worker and its port still exist.
    worker.terminate()
    if (pdfjs.GlobalWorkerOptions.workerPort === worker) {
      pdfjs.GlobalWorkerOptions.workerPort = null
    }
    throw error
  }

  let disposed = false
  async function dispose(): Promise<void> {
    if (disposed) return
    disposed = true
    try {
      await document.destroy()
    } catch {
      // destroy() is best-effort: the document may have failed mid-load and
      // already torn down its transport. The worker still has to go.
    }
    // The worker was created here, not by pdf.js, so destroying the document
    // does not terminate it. PDFWorker.destroy() only drops its port binding.
    worker.terminate()
    // Leave a newer document's port alone: the global is shared, and clearing
    // it unconditionally would detach whichever PDF was opened last.
    if (pdfjs.GlobalWorkerOptions.workerPort === worker) {
      pdfjs.GlobalWorkerOptions.workerPort = null
    }
  }

  return { document, dispose }
}
