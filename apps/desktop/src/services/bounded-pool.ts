/**
 * Run an async mapper over `items` with at most `limit` calls in flight.
 *
 * The results keep the input order, and one rejected item rejects the whole
 * call — callers that want per-item tolerance catch inside the mapper, which is
 * what the attachment library does: a directory that cannot be listed or a file
 * that vanished between listing and stat is an ordinary gap, not a failed
 * library.
 *
 * The pool exists because `Promise.all(items.map(...))` is not a concurrency
 * limit. For a vault with hundreds of attachments it queues one IPC call per
 * file at once, and the Tauri worker pool and the filesystem see the whole
 * burst before the first answer arrives. A limit turns that into a steady
 * stream without changing the work.
 */
export async function mapPool<T, R>(
  items: readonly T[],
  limit: number,
  fn: (item: T, index: number) => Promise<R>,
): Promise<R[]> {
  if (!Number.isInteger(limit) || limit < 1) {
    throw new RangeError(`mapPool limit must be a positive integer, got ${limit}`)
  }
  const results = new Array<R>(items.length)
  if (items.length === 0) return results
  let cursor = 0
  const workers = Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (cursor < items.length) {
      const index = cursor
      cursor += 1
      results[index] = await fn(items[index], index)
    }
  })
  await Promise.all(workers)
  return results
}
