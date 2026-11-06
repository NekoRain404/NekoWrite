import { createI18n } from 'vue-i18n'
import { zh } from './zh'
import { en } from './en'
import zhHant from './locales/zh-Hant.json'
import jaOverlay from './locales/ja.json'
import koOverlay from './locales/ko.json'
import esOverlay from './locales/es.json'

/**
 * The interface languages. `zh` is the full Simplified Chinese catalogue and
 * `en` is the full English one; `zh-Hant` is a generated Traditional Chinese
 * conversion of `zh`, and the other three are translated overlays merged over
 * the English catalogue. An overlay may omit keys — the merge leaves English
 * in place — but it may not invent a key, which `i18n.test.ts` checks.
 */
export type Locale = 'zh' | 'zh-Hant' | 'en' | 'ja' | 'ko' | 'es'

export const LOCALES: readonly Locale[] = ['zh', 'zh-Hant', 'en', 'ja', 'ko', 'es']

/** BCP 47 tags for the document's `lang` attribute. */
const HTML_LANG: Record<Locale, string> = {
  zh: 'zh-Hans',
  'zh-Hant': 'zh-Hant',
  en: 'en',
  ja: 'ja',
  ko: 'ko',
  es: 'es',
}

type Tree = { [key: string]: unknown }

function isTree(value: unknown): value is Tree {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

/** Merge an overlay over a base without mutating either. Arrays and scalars are
 *  values in the catalogue, so they are replaced rather than merged. */
function mergeTree<T extends Tree>(base: T, overlay: Tree): T {
  const out: Tree = { ...base }
  for (const [key, value] of Object.entries(overlay)) {
    const current = out[key]
    out[key] = isTree(current) && isTree(value) ? mergeTree(current, value) : value
  }
  return out as T
}

export const messages = {
  zh,
  en,
  'zh-Hant': zhHant,
  ja: mergeTree(en, jaOverlay as Tree),
  ko: mergeTree(en, koOverlay as Tree),
  es: mergeTree(en, esOverlay as Tree),
} as const

export const LOCALE_KEY = 'nekowite.locale'

function isLocale(value: string | null): value is Locale {
  return value !== null && (LOCALES as readonly string[]).includes(value)
}

function storedLocale(): Locale {
  try {
    const stored = localStorage.getItem(LOCALE_KEY)
    if (isLocale(stored)) return stored
  } catch {
    // storage unavailable (e.g. tests) — the default below still applies
  }
  // Chinese stays the default: the interface was written in it and existing
  // installations should not switch language because their OS locale changed.
  return 'zh'
}

const initialLocale = storedLocale()

export const i18n = createI18n({
  legacy: false,
  globalInjection: true,
  locale: initialLocale,
  // English is the fallback for the translated overlays. `zh` and `en` are
  // complete, and `zh-Hant` is converted from the complete `zh` catalogue.
  fallbackLocale: 'en',
  messages,
})

/** Keep the document's language in step with the interface, so screen readers
 *  and the browser's own hyphenation/spellcheck use the right language. */
function applyDocumentLanguage(locale: Locale): void {
  if (typeof document !== 'undefined') document.documentElement.lang = HTML_LANG[locale]
}

applyDocumentLanguage(initialLocale)

export function getLocale(): Locale {
  return i18n.global.locale.value as Locale
}

export function setLocale(locale: Locale): void {
  if (!isLocale(locale)) return
  i18n.global.locale.value = locale
  applyDocumentLanguage(locale)
  try {
    localStorage.setItem(LOCALE_KEY, locale)
  } catch {
    // storage unavailable (e.g. tests) — the in-memory locale still switches
  }
}

/** Translate a message key, interpolating `{name}` placeholders.
 *  Reads the shared i18n singleton, so it is reactive to locale changes and
 *  safe to call from non-component code (services, catalog data, …). */
export function t(key: string, params?: Record<string, unknown>): string {
  return i18n.global.t(key, params ?? {})
}
