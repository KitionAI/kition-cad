/**
 * The person's view of the drawing (Kit UI protocol section 7n, capability `view-state`; K7): the
 * space shown (`page`: `Model` or a layout's name) and the camera (`x`, `y`: the view's top-left
 * corner in document pixels; `zoom`), kept by the host per person and device, never in the file.
 * Read once when the drawing opens, after the canvas has its first view: the camera is restored
 * when the kept space is the one the drawing opens on (switching spaces is a change of the drawing,
 * `layout.set`, so opening never switches); written a second after the view stops changing, when
 * the space changes, when the page goes away and after each save (`useKitSession`'s `viewState`).
 * A read-only person's view is kept too; a write the host refuses changes nothing else.
 */
import { useCallback, useEffect, useRef, type RefObject } from 'react'
import { readViewState, writeViewState, type HostConnection, type KitCanvasHandle, type KitViewState } from '@kition/base/editor'

export type Camera = { x: number; y: number; zoom: number }
export type CadViewState = { v: 1; page?: string; camera?: Camera }

/** How long the view rests before it is written, ms. */
export const VIEW_STATE_PAUSE_MS = 1000

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value)

/** A kept view state, or null for anything else (another version, a malformed one). */
export function parseViewState(state: unknown): CadViewState | null {
  const value = state as { v?: unknown; page?: unknown; camera?: { x?: unknown; y?: unknown; zoom?: unknown } } | null
  if (!value || typeof value !== 'object' || value.v !== 1) return null
  const out: CadViewState = { v: 1 }
  if (typeof value.page === 'string' && value.page) out.page = value.page
  const camera = value.camera
  if (camera && finite(camera.x) && finite(camera.y) && finite(camera.zoom) && camera.zoom > 0) out.camera = { x: camera.x, y: camera.y, zoom: camera.zoom }
  return out
}

/**
 * Reads the kept view as the drawing opens and keeps the person's view as it changes. `space` is
 * the space shown (null before the engine answers); `laidOut` that the canvas has its first view.
 */
export function useCadViewState(host: HostConnection, doc: unknown, canvas: RefObject<KitCanvasHandle | null>, space: string | null, laidOut: boolean) {
  const path = host.init.document.path
  // A host that keeps no view state (no capability `view-state`) has nothing to read.
  const keeps = host.files.viewState !== undefined
  const restored = useRef<unknown>(null)
  const ready = useRef(false)
  const latest = useRef(space)
  latest.current = space

  useEffect(() => {
    if (!keeps || !doc || !laidOut || space === null || restored.current === doc) return
    restored.current = doc
    ready.current = false
    let current = true
    void (async () => {
      const kept = parseViewState((await readViewState(host.files, path).catch(() => null))?.state ?? null)
      if (!current) return
      // A camera belongs to its space: kept for another one, the drawing opens on its own view.
      if (kept?.camera && (!kept.page || kept.page === latest.current)) {
        canvas.current?.zoomTo(kept.camera.zoom)
        canvas.current?.panTo(kept.camera.x, kept.camera.y)
      }
      ready.current = true
    })()
    return () => {
      current = false
      if (restored.current === doc && !ready.current) restored.current = null
    }
  }, [canvas, doc, host, keeps, laidOut, path, space])

  /** The view as kept now (undefined before it was read), for `useKitSession`'s `viewState`. */
  const now = useCallback((): KitViewState | undefined => {
    if (!keeps || !ready.current) return undefined
    const view = canvas.current?.view()
    const state: CadViewState = { v: 1, ...(latest.current ? { page: latest.current } : {}), ...(view ? { camera: { x: view.x, y: view.y, zoom: view.zoom } } : {}) }
    return { state }
  }, [canvas, keeps])

  const written = useRef<string | null>(null)
  const write = useCallback(() => {
    const value = now()
    if (!value) return
    const text = JSON.stringify(value.state)
    if (text === written.current) return
    written.current = text
    void writeViewState(host.files, path, value).catch(() => undefined)
  }, [host, now, path])

  const timer = useRef<number | null>(null)
  const moved = useCallback(() => {
    if (!keeps || !ready.current) return
    if (timer.current !== null) window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      timer.current = null
      write()
    }, VIEW_STATE_PAUSE_MS)
  }, [keeps, write])

  // Another space shown: written at once.
  useEffect(() => {
    if (ready.current) write()
  }, [space, write])

  // The page going away (closed, reloaded, hidden): written at once.
  useEffect(() => {
    const away = () => {
      if (timer.current !== null) window.clearTimeout(timer.current)
      timer.current = null
      write()
    }
    const hidden = () => {
      if (document.visibilityState === 'hidden') away()
    }
    window.addEventListener('pagehide', away)
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pagehide', away)
      document.removeEventListener('visibilitychange', hidden)
      away()
    }
  }, [write])

  return { moved, now }
}
