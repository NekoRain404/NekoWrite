/** Recognising a reference file by its name, with no parser behind it.
 *
 * This lives apart from `refs.ts` because citation-js is ~300 KB: the vault
 * background only needs to know whether a changed file is a reference file, and
 * importing the parser for that put it in the startup graph.
 */
export type RefFormat = 'bib' | 'ris' | 'csl'

export function detectFormat(filename: string): RefFormat | null {
  // Lowercased first: reference managers export `Library.BIB` and `Refs.RIS`
  // routinely, and a case-sensitive suffix test made those files invisible — the
  // panel showed every citation as missing and the export printed bare keys,
  // while the user believed their library was loaded. Everything else in the app
  // that matches an extension is already case-insensitive (`/\.(md|mdx)$/i`).
  const name = filename.toLowerCase()
  if (name.endsWith('.bib')) return 'bib'
  if (name.endsWith('.ris')) return 'ris'
  if (name.endsWith('.json')) return 'csl'
  return null
}
