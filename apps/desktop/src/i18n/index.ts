import { createI18n } from 'vue-i18n'
import { zh } from './zh'
import { en } from './en'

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

/**
 * The catalogues known RIGHT NOW. `zh` and `en` are complete and ship in the
 * startup chunk; the other four are overlays loaded on first use, because a
 * session speaks one language and the other three are ~250 KB of text no one
 * will read. A locale's entry appears here once its overlay has loaded; until
 * then vue-i18n falls back to English for it.
 */
export const messages: Record<Locale, Tree> = {
  zh,
  en,
  'zh-Hant': {},
  ja: {},
  ko: {},
  es: {},
}

/** The overlay loaders, one chunk per locale. `zh-Hant` is a conversion of the
 *  complete Chinese catalogue; the other three are partial translations merged
 *  over English. */
const OVERLAY_LOADERS: Record<Exclude<Locale, 'zh' | 'en'>, () => Promise<Tree>> = {
  'zh-Hant': () => import('./locales/zh-Hant.json').then((module) => module.default as Tree),
  ja: () => import('./locales/ja.json').then((module) => module.default as Tree),
  ko: () => import('./locales/ko.json').then((module) => module.default as Tree),
  es: () => import('./locales/es.json').then((module) => module.default as Tree),
}

const overlayLoads = new Map<Locale, Promise<void>>()

/** Load a locale's overlay, once. Resolves immediately for the two complete
 *  catalogues and for an overlay already in memory. */
export function ensureLocale(locale: Locale): Promise<void> {
  if (locale === 'zh' || locale === 'en') return Promise.resolve()
  const existing = overlayLoads.get(locale)
  if (existing) return existing
  const load = (async () => {
    const overlay = await OVERLAY_LOADERS[locale]()
    const merged = mergeTree(locale === 'zh-Hant' ? zh : en, overlay)
    messages[locale] = merged
    i18n.global.setLocaleMessage(locale, merged)
  })()
  overlayLoads.set(locale, load)
  return load
}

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

/** The locale the app is starting in; `main.ts` loads its overlay before the
 *  first mount, so the loading surface never shows English for a Japanese
 *  install. */
export const startupLocale: Locale = initialLocale

export const i18n = createI18n<false>({
  legacy: false,
  globalInjection: true,
  locale: initialLocale,
  // English is the fallback for the translated overlays. `zh` and `en` are
  // complete, and `zh-Hant` is converted from the complete `zh` catalogue.
  fallbackLocale: 'en',
  // The complete catalogues are the only ones the instance is CREATED with;
  // overlays arrive through `setLocaleMessage` when `ensureLocale` resolves.
  messages: { zh, en },
})

/** Keep the document's language in step with the interface, so screen readers
 *  and the browser's own hyphenation/spellcheck use the right language. */
function applyDocumentLanguage(locale: Locale): void {
  if (typeof document !== 'undefined') document.documentElement.lang = HTML_LANG[locale]
}

applyDocumentLanguage(initialLocale)

/** Format a date in the interface language, not the system one: a user reading
 *  a Japanese interface should not see an American date format because their
 *  desktop is set to en-US. */
export function formatDateTime(
  value: number | Date,
  options?: Intl.DateTimeFormatOptions,
): string {
  const date = value instanceof Date ? value : new Date(value)
  try {
    return new Intl.DateTimeFormat(getLocale(), options).format(date)
  } catch {
    return date.toLocaleString()
  }
}

export function getLocale(): Locale {
  return i18n.global.locale.value as Locale
}

/** Switch the interface language. The locale is set immediately so every
 *  reactive surface starts re-rendering at once; an overlay that is not in
 *  memory yet arrives a tick later and updates the messages in place. */
export function setLocale(locale: Locale): Promise<void> {
  if (!isLocale(locale)) return Promise.resolve()
  i18n.global.locale.value = locale
  applyDocumentLanguage(locale)
  try {
    localStorage.setItem(LOCALE_KEY, locale)
  } catch {
    // storage unavailable (e.g. tests) — the in-memory locale still switches
  }
  return ensureLocale(locale).catch((error) => {
    // A missing chunk must not take the interface down: the locale switches,
    // English fills the gaps, and the failure is visible in the console.
    console.error(`[NekoWite] the ${locale} language pack could not be loaded`, error)
  })
}

/** Translate a message key, interpolating `{name}` placeholders.
 *  Reads the shared i18n singleton, so it is reactive to locale changes and
 *  safe to call from non-component code (services, catalog data, …). */
export function t(key: string, params?: Record<string, unknown>): string {
  return i18n.global.t(key, params ?? {})
}
