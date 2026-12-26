/**
 * How a drawing and the file it was opened from differ, as the person reads it. The engine names, in
 * the drawing's state, what the file holds and the drawing does not (`unread`: the file is not saved
 * over then) and what of it the DXF of a save goes without (`notKept`: the save goes on); each has
 * a sentence of the editor's own (`unread.<kind>`, `notKept.<kind>` in `strings.ts`). Pure, so Node
 * runs it (tests/loss-notice.mjs).
 */
export type Loss = { kind: string; name: string; count: number; text: string }

type Strings = (key: string, values?: Record<string, string | number>) => string

/** The kinds of each the editor words itself. */
export const UNREAD_KINDS = ['codePage', 'noCodePage', 'invalidText', 'flatSpline', 'hatchEdges', 'tableCells'] as const
export const NOT_KEPT_KINDS = ['release', 'solids', 'flatWipeout', 'wipeoutBoundary', 'objects', 'dimStyles', 'xdata', 'classes'] as const

/** How long the notice shows: long enough to read it and choose. */
export const LOSS_NOTICE_MS = 30_000

/** The notice for `losses`, or `null` for none: each as one sentence of `t`'s, then what to do. */
export function lossNotice(t: Strings, group: 'unread' | 'notKept', losses: readonly Loss[]): { title: string; message: string } | null {
  if (!losses.length) return null
  const said = losses.map((loss) => {
    const key = `${group}.${loss.kind}`
    const text = t(key, { name: loss.name, count: loss.count })
    return text === key ? `${loss.text}.` : text
  })
  return { title: t(`${group}.title`), message: [...said, t(`${group}.whatNow`)].join(' ') }
}
