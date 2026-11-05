import { afterEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import ImagePreview, {
  MAX_ZOOM,
  MIN_ZOOM,
  clampZoom,
  fitScale,
} from './ImagePreview.vue'
import { t } from '../../../i18n'

const mounted: App[] = []

afterEach(() => {
  for (const app of mounted.splice(0)) app.unmount()
  document.body.innerHTML = ''
})

function mount(props: { src: string; name: string }): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(ImagePreview, props)
  app.mount(host)
  mounted.push(app)
  return host
}

/** happy-dom has no image decoder, so the intrinsic size a real browser would
 *  report is stamped onto the element before `load` fires. */
function finishLoad(img: HTMLImageElement, width: number, height: number): void {
  Object.defineProperty(img, 'naturalWidth', { configurable: true, value: width })
  Object.defineProperty(img, 'naturalHeight', { configurable: true, value: height })
  img.dispatchEvent(new Event('load'))
}

describe('fitScale', () => {
  it('fits a landscape image by its wider axis', () => {
    expect(fitScale(800, 600, 2000, 1000)).toBeCloseTo(0.4)
  })

  it('fits a portrait image by its taller axis', () => {
    expect(fitScale(800, 600, 1000, 2000)).toBeCloseTo(0.3)
  })

  it('never enlarges a small image beyond its natural size', () => {
    expect(fitScale(800, 600, 100, 100)).toBe(1)
  })

  it('falls back to 100% until both boxes have been measured', () => {
    expect(fitScale(0, 0, 2000, 1000)).toBe(1)
    expect(fitScale(800, 600, 0, 0)).toBe(1)
  })
})

describe('clampZoom', () => {
  it('keeps the multiplier inside the supported range', () => {
    expect(clampZoom(0.01)).toBe(MIN_ZOOM)
    expect(clampZoom(100)).toBe(MAX_ZOOM)
    expect(clampZoom(2)).toBe(2)
  })
})

describe('ImagePreview', () => {
  it('loads the URL directly and uses the file name as alt text', () => {
    const src = 'asset://localhost/vault/cat.png'
    const host = mount({ src, name: 'cat.png' })
    const img = host.querySelector('img')!

    expect(img.getAttribute('src')).toBe(src)
    expect(img.getAttribute('alt')).toBe('cat.png')
    expect(img.getAttribute('decoding')).toBe('async')
  })

  it('replaces a broken image with the decode failure', async () => {
    const host = mount({ src: 'asset://localhost/vault/broken.png', name: 'broken.png' })

    host.querySelector('img')!.dispatchEvent(new Event('error'))
    await nextTick()

    expect(host.querySelector('img')).toBeNull()
    expect(host.textContent).toContain(t('preview.imageFailed'))
  })

  it('zooms from the loaded size and resets to the fitted size', async () => {
    const host = mount({ src: 'asset://localhost/vault/cat.png', name: 'cat.png' })
    const img = host.querySelector('img')!
    finishLoad(img, 2000, 1000)
    await nextTick()

    // No viewport box exists under happy-dom, so the fitted scale is 1 and the
    // rendered size is the image's own size.
    expect(img.style.width).toBe('2000px')
    expect(img.style.height).toBe('1000px')
    expect(host.textContent).toContain(t('preview.percent', { percent: 100 }))

    host.querySelector<HTMLButtonElement>('[data-test="preview-zoom-in"]')!.click()
    await nextTick()
    expect(img.style.width).toBe('2500px')
    expect(host.textContent).toContain(t('preview.percent', { percent: 125 }))

    host.querySelector<HTMLButtonElement>('[data-test="preview-zoom-reset"]')!.click()
    await nextTick()
    expect(img.style.width).toBe('2000px')

    host.querySelector<HTMLButtonElement>('[data-test="preview-zoom-out"]')!.click()
    await nextTick()
    expect(img.style.width).toBe('1600px')
  })
})
