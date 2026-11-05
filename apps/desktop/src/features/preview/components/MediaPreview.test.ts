import { afterEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import MediaPreview from './MediaPreview.vue'
import { t } from '../../../i18n'

const mounted: App[] = []

afterEach(() => {
  for (const app of mounted.splice(0)) app.unmount()
  document.body.innerHTML = ''
})

function mount(props: {
  src: string
  kind: 'video' | 'audio'
  name: string
}): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(MediaPreview, props)
  app.mount(host)
  mounted.push(app)
  return host
}

describe('MediaPreview', () => {
  it('uses a native video element with metadata preload and no autoplay', () => {
    const src = 'asset://localhost/vault/clip.mp4'
    const host = mount({ src, kind: 'video', name: 'clip.mp4' })
    const video = host.querySelector('video')!

    expect(video.getAttribute('src')).toBe(src)
    expect(video.hasAttribute('controls')).toBe(true)
    expect(video.getAttribute('preload')).toBe('metadata')
    expect(video.hasAttribute('playsinline')).toBe(true)
    expect(video.hasAttribute('autoplay')).toBe(false)
    expect(video.getAttribute('aria-label')).toBe('clip.mp4')
    expect(host.querySelector('audio')).toBeNull()
  })

  it('shows the video failure when the element reports an error', async () => {
    const host = mount({ src: 'asset://localhost/vault/clip.mp4', kind: 'video', name: 'clip.mp4' })

    host.querySelector('video')!.dispatchEvent(new Event('error'))
    await nextTick()

    expect(host.textContent).toContain(t('preview.videoFailed'))
    expect(host.textContent).not.toContain(t('preview.audioFailed'))
  })

  it('uses a native audio element and the audio failure text', async () => {
    const src = 'asset://localhost/vault/take.opus'
    const host = mount({ src, kind: 'audio', name: 'take.opus' })
    const audio = host.querySelector('audio')!

    expect(host.querySelector('video')).toBeNull()
    expect(audio.getAttribute('src')).toBe(src)
    expect(audio.hasAttribute('controls')).toBe(true)
    expect(audio.getAttribute('preload')).toBe('metadata')
    expect(audio.hasAttribute('autoplay')).toBe(false)
    expect(audio.getAttribute('aria-label')).toBe('take.opus')

    audio.dispatchEvent(new Event('error'))
    await nextTick()
    expect(host.textContent).toContain(t('preview.audioFailed'))
    expect(host.textContent).not.toContain(t('preview.videoFailed'))
  })
})
