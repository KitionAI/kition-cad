import { useEffect, useState, type RefObject } from 'react'
import { CollaborationOverlay, useKitEditor, usePresence, type CollaborationLocate, type KitCanvasHandle, type KitEngine, type KitPresence, type RasterView } from '@kition/base/editor'
import { parseScope, sceneOf, type Extents, type Scene, type Subject } from './liveLeases'

export function useScene(doc: KitEngine | null, tick: unknown, enabled: boolean) {
  const [scene, setScene] = useState<Scene | null>(null)
  useEffect(() => {
    let current = true
    if (doc && enabled) void (async () => {
      if (!doc.info.kdmState) await doc.kdmStateVersion()
      const next = await sceneOf(doc)
      if (current) setScene(next)
    })().catch(error => { if (current) console.error('Drawing collaboration geometry',error) })
    else setScene(null)
    return () => { current = false }
  }, [doc,tick,enabled])
  return scene
}

export type FieldSelection = { handle: string; anchor: number; focus: number }

export function CadCollaboration({ scene, viewport, canvas, region, field }: {
  scene: Scene; viewport: RasterView | null; canvas: RefObject<KitCanvasHandle | null>
  region: RefObject<HTMLDivElement | null>; field: FieldSelection | null
}) {
  const {host} = useKitEditor()
  const local: KitPresence = { selection:scene.selection, ...(viewport && {viewport:{...viewport}}) }
  const id = scene.objects.find(o => o.handle === field?.handle && field)?.id
  if (id && field) {
    local.caret = {object:id, field:'text', offset:field.focus}
    if (field.anchor !== field.focus) local.textRange = {anchor:{...local.caret,offset:field.anchor},focus:local.caret}
  }
  usePresence(host,local)
  const locate: CollaborationLocate = target => {
    const view = canvas.current?.view()
    const surface = region.current?.querySelector('[data-testid="kit-canvas-surface"]')?.getBoundingClientRect()
    const layer = region.current?.getBoundingClientRect()
    if (!view || !surface || !layer) return []
    const rect = (b: Extents) => ({
      x:surface.left-layer.left+(b.x-view.x)*view.zoom, y:surface.top-layer.top+(b.y-view.y)*view.zoom,
      width:Math.max(2,b.width*view.zoom), height:Math.max(2,b.height*view.zoom),
    })
    if (typeof target === 'string') {
      const scope = parseScope(target)
      const id = scope ? scope.type === 'page' ? scope.page : scope.id : target
      const row = scene.objects.find(o => o.id === id)
      const rows = row?.extents ? [row] : scene.objects.filter(o => id === '*' || o.parent === id || row?.members?.includes(o.id))
      return rows.flatMap(o => o.extents ? [rect(o.extents)] : [])
    }
    const a = 'anchor' in target ? target.anchor : target
    const b = 'focus' in target ? target.focus : target
    const row = scene.objects.find(o => o.id === a.object)
    if (a.object !== b.object || !row?.extents || !row.edit || a.field !== 'text' || b.field !== 'text') return []
    return textBoxes(row,Math.min(a.offset,b.offset),Math.max(a.offset,b.offset)).map(rect)
  }
  return <CollaborationOverlay locate={locate} />
}

// DXF labels have a baseline and paragraphs can occupy several lines. The
// text offsets used by the host count Unicode scalars, including paragraph breaks.
function textBoxes(row: Subject, first: number, last: number) {
  const {x,y,width,height} = row.extents!
  const lines = row.edit!.text.split('\n').map(s => [...s].length)
  const lineHeight = height / lines.length, advance = width / Math.max(1,...lines)
  const result: Extents[] = []
  let start = 0
  for (const [index,count] of lines.entries()) {
    const a = Math.max(first,start), b = Math.min(last,start+count)
    if (b > a || (first === last && a === b)) result.push({x:x+(a-start)*advance,y:y+index*lineHeight,width:(b-a)*advance,height:lineHeight})
    start += count+1
  }
  return result
}
