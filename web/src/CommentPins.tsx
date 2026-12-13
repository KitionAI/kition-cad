import { useEffect, useState, type RefObject } from 'react'
import { CommentMarker, useFrameComments, useKitEditor, type KitCanvasView } from '@kition/sdk/editor'
import type { CadInfo } from './cad'

/** A pin's size (Tessera's `CommentMarker`); pins on one spot step aside by this. */
const PIN = 24

/** Where `comment.list` says a thread shows: the space's name and the point in drawing units. */
export type CommentPlace = { readonly id: string; readonly space?: string; readonly at?: readonly [number, number] }

/**
 * Where each thread shows now, from the engine's `comment.list` (the frame's threads keep only
 * what its panel needs): read again when the threads or the drawing change.
 */
function usePlaces(threads: unknown): ReadonlyMap<string, CommentPlace> {
  const { query, session } = useKitEditor()
  const revision = session.change?.revision
  const [places, setPlaces] = useState<ReadonlyMap<string, CommentPlace>>(new Map())
  useEffect(() => {
    let current = true
    void query<{ threads?: CommentPlace[] }>('comment.list', {}).then((answer) => {
      if (current) setPlaces(new Map((answer?.threads ?? []).map((thread) => [String(thread.id), thread])))
    }).catch(() => undefined)
    return () => { current = false }
  }, [query, threads, revision])
  return places
}

/**
 * The comment pins of the space shown (KitCommon CM-C8): Tessera's `CommentMarker` for each open
 * thread (the editor frame's threads, `comment.list`) at the point the engine places it (`space`,
 * `at`: on its first entity, so it follows the entity as it moves, or a point of the space), its
 * bottom-left corner on the spot. A press opens the thread in the comments panel. The pins are
 * page elements over the canvas: never in the drawing's pixels, so exports and prints have none.
 */
export function CommentPins({ info, view, region }: { info: CadInfo | null; view: KitCanvasView | null; region: RefObject<HTMLDivElement | null> }) {
  const comments = useFrameComments()
  const places = usePlaces(comments?.threads)
  const units = info?.units
  if (!comments || !info || !units || !(units.perPixel > 0) || !view || !comments.threads.length) return null
  const surface = region.current?.querySelector('[data-testid="kit-canvas-surface"]')?.getBoundingClientRect()
  const layer = region.current?.getBoundingClientRect()
  const left = surface && layer ? surface.left - layer.left : 0
  const top = surface && layer ? surface.top - layer.top : 0
  const space = info.space ?? 'Model'
  const taken = new Map<string, number>()
  const pins = comments.threads.flatMap((thread) => {
    const shown = places.get(thread.id)
    if (!shown || thread.resolved || !shown.at || (shown.space ?? 'Model').toLowerCase() !== space.toLowerCase()) return []
    const [dx, dy] = shown.at
    const x = left + (units.origin[0] + dx / units.perPixel - view.x) * view.zoom
    const y = top + (units.origin[1] - dy / units.perPixel - view.y) * view.zoom
    if (x < -PIN || y < 0 || x > left + view.width + PIN || y > top + view.height + PIN) return []
    const key = `${Math.round(x)},${Math.round(y)}`
    const stack = taken.get(key) ?? 0
    taken.set(key, stack + 1)
    return [{ thread: thread.id, x: x + stack * (PIN + 2), y }]
  })
  if (!pins.length) return null
  return (
    <div className="cad-comment-pins" data-testid="cad-comment-pins">
      {pins.map(({ thread, x, y }) => {
        const props = comments.markerProps(thread)
        return props ? (
          <span key={thread} className="cad-comment-pin" data-thread={thread} style={{ left: x, top: y }} onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()} onContextMenu={(event) => event.stopPropagation()}>
            <CommentMarker {...props} />
          </span>
        ) : null
      })}
    </div>
  )
}
