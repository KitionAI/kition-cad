import { useEffect, useRef, useState, type MutableRefObject, type PointerEvent as ReactPointerEvent, type RefObject } from 'react'
import { CommentMarker, useFrameComments, useKitEditor, type CommentAnchor, type KitCanvasView } from '@kition/base/editor'
import type { CadInfo } from './cad'
import { sceneOf, type Extents } from './liveLeases'

/** A pin's size (Tessera's `CommentMarker`); pins on one spot step aside by this. */
const PIN = 24
/** How far the mark of entities being commented keeps out from their extents (screen pixels). */
const PENDING_GAP = 4

/** Where `comment.list` says a thread shows: the space's name and the point in drawing units. */
export type CommentPlace = { readonly id: string; readonly space?: string; readonly at?: readonly [number, number] }

/**
 * A new comment's place as the person gives it (comments-by-hand-1216), shared by the editor's
 * `selectionAnchor` (App.tsx) and the canvas: the anchor the next New Comment takes (`next`: a
 * point the drawing's menu opened at, the point clicked while a place was asked for, words of a
 * text) and whether a place is asked for (`asking`).
 */
export type CommentDraft = {
  readonly next: MutableRefObject<CommentAnchor | null>
  readonly asking: boolean
  readonly setAsking: (asking: boolean) => void
  /** The anchor of a point of the space shown, `[x, y]` in drawing units. */
  readonly pointAnchor: (at: readonly [number, number]) => CommentAnchor | null
  /** The anchor of an entity typed in place, carrying the words selected in it. */
  readonly quoteAnchor: (handle: string, kind: string, quote: string) => CommentAnchor
  /** The hint while a place is asked for. */
  readonly hint: string
}

export function useCommentDraft(pointAnchor: CommentDraft['pointAnchor'], quoteAnchor: CommentDraft['quoteAnchor'], hint: string): CommentDraft {
  const next = useRef<CommentAnchor | null>(null)
  const [asking, setAsking] = useState(false)
  return { next, asking, setAsking, pointAnchor, quoteAnchor, hint }
}

/** Whether a new thread's anchor names no place yet: no entities, no space, no point. */
const unplaced = (anchor: CommentAnchor | null): boolean => anchor !== null && !anchor.ids?.length && anchor.page === undefined && anchor.point === undefined

/** The new thread's field in the comments panel and its Send button. */
const NEW_THREAD = '[data-testid="cad-comments-panel-new-thread"]'
const NEW_SEND = `${NEW_THREAD} [data-testid$="-composer-send"]`

/**
 * While the new thread's field has no place, its Send is held: disabled (again whenever the panel
 * draws it enabled, as typing does), and Cmd/Ctrl+Enter in the field sends nothing. Once a place
 * is chosen, Send is as the field's text says. The panel has no prop for this, so the kit holds
 * the button itself.
 */
function useHoldSend(hold: boolean) {
  useEffect(() => {
    if (!hold) return undefined
    const disable = () => {
      const send = document.querySelector<HTMLButtonElement>(NEW_SEND)
      if (send && !send.disabled) send.disabled = true
    }
    disable()
    const watch = new MutationObserver(disable)
    watch.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['disabled'] })
    const keys = (event: KeyboardEvent) => {
      if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && event.target instanceof Element && event.target.closest(NEW_THREAD)) {
        event.preventDefault()
        event.stopPropagation()
      }
    }
    window.addEventListener('keydown', keys, true)
    return () => {
      watch.disconnect()
      window.removeEventListener('keydown', keys, true)
      const send = document.querySelector<HTMLButtonElement>(NEW_SEND)
      const field = document.querySelector<HTMLTextAreaElement>(`${NEW_THREAD} textarea`)
      if (send) send.disabled = !field?.value.trim()
    }
  }, [hold])
}

/** The field of the panel's new thread, which takes the keyboard once its place is chosen. */
export const focusComposer = () =>
  window.setTimeout(() => document.querySelector<HTMLTextAreaElement>('[data-testid$="-comments-panel-composer-input"]')?.focus({ preventScroll: true }), 0)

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

/** The extents (document pixels) of the entities a new comment is on, by handle. */
function useExtents(handles: readonly string[] | null): ReadonlyMap<string, Extents> {
  const { session } = useKitEditor()
  const doc = session.doc
  const revision = session.change?.revision
  const key = handles?.join(',') ?? ''
  const [extents, setExtents] = useState<ReadonlyMap<string, Extents>>(new Map())
  useEffect(() => {
    let current = true
    if (!doc || !key) {
      setExtents(new Map())
      return undefined
    }
    const wanted = new Set(key.split(','))
    void (async () => {
      if (!doc.info.kdmState) await doc.kdmStateVersion()
      const scene = await sceneOf(doc)
      if (current) setExtents(new Map(scene.objects.flatMap((object) => (object.handle && wanted.has(object.handle) && object.extents ? [[object.handle, object.extents] as const] : []))))
    })().catch(() => undefined)
    return () => { current = false }
  }, [doc, key, revision])
  return extents
}

/**
 * The comment marks of the space shown (KitCommon CM-C8; comments-by-hand-1216, H2-H7):
 *
 * - a pin (Tessera's `CommentMarker`) for each open thread (the editor frame's threads,
 *   `comment.list`) at the point the engine places it (`space`, `at`: on its first entity, so it
 *   follows the entity as it moves, or a point of the space), its bottom-left corner on the spot.
 *   A resolved thread has none, unless the person selected it in the panel after it was resolved
 *   (resolving the selected thread takes its pin away, as `web/tests/comments.mjs` fixes); the
 *   selected thread's pin is drawn stronger.
 * - A press on a pin shows its thread beside the pin (`markers: 'kit'`, Tessera's popover on the
 *   pin's right, clear of the entity under its bottom-left corner) and selects it in the panel;
 *   closing it lets go of the selection, so selecting it in the panel later goes to its place.
 * - While a new comment is written its place stays marked: its entities outlined, or a pending
 *   spot at its point.
 * - New Comment with nothing selected opens the field without a place (it says to click the
 *   drawing, its Send is held) and asks for a place: a click on the drawing answers it, selecting
 *   entities gives it them, Escape cancels it (and the new comment with it); the pointer is a
 *   crosshair and a hint says so. A thread is never put where the person did not point (plan 5.2
 *   D5, D10).
 *
 * The marks are page elements over the canvas: never in the drawing's pixels, so exports and
 * prints have none.
 */
export function CommentPins({ info, view, region, draft }: { info: CadInfo | null; view: KitCanvasView | null; region: RefObject<HTMLDivElement | null>; draft: CommentDraft }) {
  const comments = useFrameComments()
  const places = usePlaces(comments?.threads)
  const writing = (comments?.panelProps.newThread ?? null) as CommentAnchor | null
  const cancelNew = comments?.panelProps.onCancelNew
  const extents = useExtents(writing?.ids?.length ? writing.ids : null)
  const { asking, setAsking, next } = draft
  // The new comment's field closed (sent or cancelled): a place still asked for is not any more.
  const wasWriting = useRef(writing !== null)
  useEffect(() => {
    if (wasWriting.current && writing === null) setAsking(false)
    wasWriting.current = writing !== null
  }, [writing, setAsking])
  // A field without a place: Send is held until a click on the drawing or a selection gives one.
  const placeless = unplaced(writing)
  useHoldSend(placeless)
  const startNew = comments?.startNew
  const selection = (info?.selectedObjects ?? []).map((object) => object.id).join(' ')
  const chosen = useRef(selection)
  useEffect(() => {
    const was = chosen.current
    chosen.current = selection
    if (placeless && selection && selection !== was) startNew?.()
  }, [selection, placeless, startNew])
  // Escape while a place is asked for cancels it, and the new comment with it.
  useEffect(() => {
    if (!asking) return undefined
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      event.stopPropagation()
      setAsking(false)
      cancelNew?.()
    }
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [asking, cancelNew, setAsking])
  // The resolved thread the person selected (in the panel or by a pin), whose pin shows while it
  // stays selected and resolved.
  const selected = comments?.selected ?? null
  const selectedResolved = selected !== null && comments?.threads.find((thread) => thread.id === selected)?.resolved === true
  const [revealed, setRevealed] = useState<string | null>(null)
  const lastSelected = useRef(selected)
  useEffect(() => {
    if (lastSelected.current !== selected) {
      lastSelected.current = selected
      setRevealed(selected !== null && selectedResolved ? selected : null)
    } else if (!selectedResolved) setRevealed(null)
  }, [selected, selectedResolved])
  const units = info?.units
  if (!comments || !info || !units || !(units.perPixel > 0) || !view) return null
  const surface = region.current?.querySelector('[data-testid="kit-canvas-surface"]')?.getBoundingClientRect()
  const layer = region.current?.getBoundingClientRect()
  const left = surface && layer ? surface.left - layer.left : 0
  const top = surface && layer ? surface.top - layer.top : 0
  const space = info.space ?? 'Model'
  /** A point of the drawing (drawing units) in the layer's pixels. */
  const toLayer = (dx: number, dy: number) => ({
    x: left + (units.origin[0] + dx / units.perPixel - view.x) * view.zoom,
    y: top + (units.origin[1] - dy / units.perPixel - view.y) * view.zoom,
  })
  const taken = new Map<string, number>()
  const pins = comments.threads.flatMap((thread) => {
    const shown = places.get(thread.id)
    if ((thread.resolved && thread.id !== revealed) || !shown?.at || (shown.space ?? 'Model').toLowerCase() !== space.toLowerCase()) return []
    const { x, y } = toLayer(shown.at[0], shown.at[1])
    if (x < -PIN || y < 0 || x > left + view.width + PIN || y > top + view.height + PIN) return []
    const key = `${Math.round(x)},${Math.round(y)}`
    const stack = taken.get(key) ?? 0
    taken.set(key, stack + 1)
    return [{ thread: thread.id, x: x + stack * (PIN + 2), y }]
  })
  // The place of the comment being written: its entities, or its point.
  const outlines = writing?.ids?.length
    ? writing.ids.flatMap((handle) => {
        const box = extents.get(handle)
        return box ? [{ handle, x: left + (box.x - view.x) * view.zoom - PENDING_GAP, y: top + (box.y - view.y) * view.zoom - PENDING_GAP, width: box.width * view.zoom + 2 * PENDING_GAP, height: box.height * view.zoom + 2 * PENDING_GAP }] : []
      })
    : []
  const point = writing && !writing.ids?.length && writing.point ? writing.point : null
  const spaceName = space === 'Model' ? 'model' : space.toLowerCase()
  const pendingSpot = point && (writing?.page ?? '').toLowerCase() === spaceName ? toLayer(point.x, point.y) : null
  // The thread beside its pin closed: it is not the selected one any more.
  const closed = (thread: string) => (open: boolean) => {
    if (!open && comments.selected === thread) comments.select(null)
  }
  const press = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return
    event.preventDefault()
    event.stopPropagation()
    const bounds = region.current?.querySelector('[data-testid="kit-canvas-surface"]')?.getBoundingClientRect()
    if (!bounds) return
    const x = view.x + (event.clientX - bounds.left) / view.zoom
    const y = view.y + (event.clientY - bounds.top) / view.zoom
    const anchor = draft.pointAnchor([(x - units.origin[0]) * units.perPixel, (units.origin[1] - y) * units.perPixel])
    if (!anchor) return
    next.current = anchor
    setAsking(false)
    comments.startNew()
    focusComposer()
  }
  return (
    <>
      {pins.length || outlines.length || pendingSpot ? (
        <div className="cad-comment-pins" data-testid="cad-comment-pins">
          {pins.map(({ thread, x, y }) => {
            const props = comments.markerProps(thread, { onThreadOpenChange: closed(thread) })
            return props ? (
              <span key={thread} className="cad-comment-pin" data-thread={thread} style={{ left: x, top: y }} onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()} onContextMenu={(event) => event.stopPropagation()}>
                <CommentMarker {...props} />
              </span>
            ) : null
          })}
          {outlines.map((outline) => (
            <span key={outline.handle} className="cad-comment-pending cad-comment-pending-entity" data-testid="cad-comment-pending" data-handle={outline.handle} style={{ left: outline.x, top: outline.y, width: outline.width, height: outline.height }} />
          ))}
          {pendingSpot ? <span className="cad-comment-pending cad-comment-pending-spot" data-testid="cad-comment-pending" style={{ left: pendingSpot.x, top: pendingSpot.y }} /> : null}
        </div>
      ) : null}
      {asking ? (
        <div className="cad-comment-place" data-testid="cad-comment-place" onPointerDown={press} onMouseDown={(event) => event.preventDefault()} onContextMenu={(event) => event.preventDefault()}>
          <span className="cad-comment-place-hint">{draft.hint}</span>
        </div>
      ) : null}
    </>
  )
}
