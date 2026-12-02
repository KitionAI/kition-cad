import { useLayoutEffect, useRef } from 'react'
import { KitRpcError } from '@kition/sdk/protocol'
import { kitLeases, withObjectLease, type HostConnection, type KitEngine } from '@kition/sdk/editor'
import { describe, gripping, type TextBox } from './cad'

export type Subject = {
  id: string
  parent: string
  handle?: string
  name?: string
  container?: boolean
  members?: string[]
  bounds?: [number, number, number, number]
  edit?: { text: string; box: TextBox }
}
export type Scene = { objects: Subject[]; selection: string[]; running: string | null; grip: boolean }
export const sceneOf = async (doc: KitEngine): Promise<Scene> => JSON.parse(await doc.invoke<string>('collaborationScene'))
type Scope = { type: 'page'; page: string } | { type: 'object'; page: string; id: string }
const page = (id: string): Scope => ({ type: 'page', page: id })
const object = (row: Subject): Scope => ({ type: 'object', page: row.parent, id: row.id })
export function parseScope(key: string): Scope | null {
  if (!key.startsWith('{')) return null
  try {
    const s = JSON.parse(key)
    if (typeof s.page === 'string' && (s.type === 'page' || (s.type === 'object' && typeof s.id === 'string'))) return s
  } catch { /* Other kit scopes have no drawing location. */ }
  return null
}

function subjectScopes(scene: Scene, rows: Subject[]): Scope[] {
  return rows.flatMap(row => [
    object(row), ...(row.container ? [page(row.id)] : []),
    ...scene.objects.filter(child => row.members?.includes(child.id)).map(object),
  ])
}

type Entry = { id: string; type: string; fields: string[] }
type Diff = { created: Entry[]; changed: Entry[]; deleted: Entry[]; moved: { id: string; from?: {parent:string}; to?: {parent:string} }[] }
const orderTable: Record<string,string> = { Layer: 'layers', Layout: 'layouts' }
function planScopes(scene: Scene, diff: Diff): Scope[] {
  const rows = new Map(scene.objects.map(r => [r.id,r]))
  const result: Scope[] = []
  for (const e of [...diff.changed,...diff.deleted]) {
    if (e.fields.length && e.fields.every(f => f === 'text' || f === 'removedText')) continue
    const row = rows.get(e.id)
    if (row) result.push(...subjectScopes(scene,[row]))
    if (e.type === 'Drawing' && e.fields.includes('header')) result.push(object({ id:'header',parent:'drawing' }))
    if (e.fields.includes('order') && orderTable[e.type]) result.push(page(orderTable[e.type]!))
  }
  for (const e of [...diff.created,...diff.deleted]) if (orderTable[e.type]) result.push(page(orderTable[e.type]!))
  for (const e of diff.moved) {
    const row = rows.get(e.id)
    if (row) result.push(object(row),page(row.parent))
    for (const p of [e.from,e.to]) if (p) result.push(page(p.parent === 'drawing' ? 'model' : p.parent))
  }
  return result
}

// A group references entities in a space. Block and layout entities also have
// a structural parent. Enumerating the children lets exact-scope hosts arbitrate
// simultaneous container and descendant requests before their broadcasts arrive.
function children(scene: Scene, container: string) {
  const owner = scene.objects.find(o => o.id === container)
  return scene.objects.filter(o => o.parent === container || owner?.members?.includes(o.id))
}

function conflicts(scene: Scene, scope: Scope, held: string) {
  if (held === '*') return true
  const other = parseScope(held)
  if (!other) return false
  if (scope.type === 'object' && other.type === 'object') return scope.id === other.id
  if (scope.page === other.page) return true
  if (scope.type === 'page' && other.type === 'object') return children(scene,scope.page).some(o => o.id === other.id)
  if (other.type === 'page' && scope.type === 'object') return children(scene,other.page).some(o => o.id === scope.id)
  return false
}

// Hold the SDK callback open for the lifetime of the gesture. All target grants
// precede the first write. A refused later grant unwinds the earlier ones.
class Grants {
  private held = new Map<string, () => Promise<void>>()
  constructor(private host: HostConnection) {}
  async take(scene: Scene, requested: Scope[], borrowed?: Grants) {
    const scopes = requested.flatMap(scope => scope.type === 'page' ? [scope,...children(scene,scope.page).map(object)] : [scope])
    for (const key of [...new Set(scopes.map(s => JSON.stringify(s)))].sort()) {
      if (this.held.has(key) || borrowed?.held.has(key)) continue
      const scope = parseScope(key)!
      const conflict = kitLeases(this.host).list().find(l => !l.holder.self && conflicts(scene,scope,l.scope))
      if (conflict) {
        // Let the SDK display the holder. If it disappeared between the list and
        // the request, release that scope and acquire our own canonical key below.
        const outcome = await withObjectLease(this.host, conflict.scope, async () => {})
        if (!outcome.granted) throw refusal(outcome, key)
      }
      let enter!: () => void
      let close!: () => void
      const ready = new Promise<void>(r => {enter = r})
      const end = new Promise<void>(r => {close = r})
      const finished = withObjectLease(this.host, key, async () => { enter(); await end }).then(outcome => {
        if (!outcome.granted) throw refusal(outcome, key)
      })
      await Promise.race([ready,finished])
      this.held.set(key, async () => { close(); await finished })
    }
  }
  async release() {
    const releases = [...this.held.values()].reverse()
    this.held.clear()
    await Promise.all(releases.map(drop => drop()))
  }
}

function refusal(outcome: Extract<Awaited<ReturnType<typeof withObjectLease>>, {granted:false}>, scope: string) {
  return new KitRpcError(-32000, (outcome.holder?.name ?? 'Another editor') + ' is editing this object', { reason:outcome.reason, holder:outcome.holder, scope })
}

export function useCadLeases(doc: KitEngine | null, host: HostConnection) {
  const holdDialog = useRef<((handles: string[], open: () => void) => Promise<void>) | null>(null)
  const closeDialog = useRef<(() => void) | null>(null)
  useLayoutEffect(() => {
    if (!doc || host.readOnly || !kitLeases(host).available) return
    const execute = doc.execute.bind(doc), tool = doc.tool.bind(doc), live = doc.liveUpdate.bind(doc)
    const commands = doc.commands().then(all => new Set(all.filter(c => c.mutates).map(c => c.id)))
    const gesture = new Grants(host)
    const dialog = new Grants(host)
    let pressed = false
    let closed = false
    let queue = Promise.resolve()
    const ordered = <T,>(call: () => Promise<T>): Promise<T> => {
      const result = queue.then(call)
      queue = result.then(() => {}, () => {})
      return result
    }
    holdDialog.current = (handles, open) => ordered(async () => {
      const scene = await sceneOf(doc)
      const rows = scene.objects.filter(o => o.handle && handles.includes(o.handle))
      if (rows.length !== handles.length) return
      try {
        await dialog.take(scene, subjectScopes(scene, rows))
        if (!closed) open()
      } catch (error) {
        await dialog.release()
        if (!(error instanceof KitRpcError)) throw error
      }
    })
    closeDialog.current = () => { void ordered(() => dialog.release()) }
    async function finish() {
      const state = describe(doc!.info)
      if (closed || (!pressed && !state.running && !gripping(state))) await gesture.release()
    }
    async function cancel() {
      pressed = false
      await gesture.release()
      const state = describe(doc!.info)
      if (state.running || gripping(state)) await tool('toolKey',['Escape','{}',1],true)
    }
    doc.liveUpdate = request => ordered(() => live(request))
    doc.execute = (command, params = {}, origin, agent) => ordered(async () => {
      const edit = () => execute(command,params,origin,agent)
      if (!(await commands).has(command) && command !== 'grip.edit' || ['edit.undo','edit.redo','file.export'].includes(command)) {
        try { return await edit() } finally { await finish() }
      }
      const scene = await sceneOf(doc)
      const active = describe(doc.info)
      const text = command === 'command.runLine' ? String(params.text ?? '').trim() : ''
      const interactive = command === 'command.runLine' && (active.running || gripping(active) || !text.includes('{'))
      const scopes: Scope[] = []
      const subjects = scene.objects.filter(o => scene.selection.includes(o.id))
      if (interactive) {
        const action = active.running ?? text
        if (gripping(active) || editingCommand(action)) scopes.push(...subjectScopes(scene,subjects))
      }
      const context = { state:agent?.state.state, set:agent?.set, origin: origin && [origin.kind,origin.principal,origin.label ?? null] }
      if (command === 'grip.edit') scopes.push(...subjectScopes(scene,scene.objects.filter(o => o.handle === params.handle)))
      try {
        const diff: Diff = JSON.parse(await doc.invoke<string>('collaborationPlan',command,JSON.stringify(params),JSON.stringify(context)))
        scopes.push(...planScopes(scene,diff))
        if (command === 'arrange.bringToFront' || command === 'arrange.sendToBack') {
          const handles = Array.isArray(params.handles) ? params.handles : []
          for (const o of scene.objects.filter(o => handles.length ? handles.includes(o.handle) : scene.selection.includes(o.id))) scopes.push(page(o.parent))
        }
        await gesture.take(scene,scopes,dialog)
        if (closed) throw new Error('Drawing closed')
        return await edit()
      }
      catch (error) { await cancel(); throw error }
      finally { await finish() }
    })
    doc.tool = <T,>(method: Parameters<KitEngine['tool']>[0], args: unknown[] = [], settled = false, quiet = false) => ordered(async () => {
      const call = () => tool<T>(method,args,settled,quiet)
      const p = method === 'pointer' ? JSON.parse(String(args[0])) : null
      if (p?.action === 'move' || p?.action === 'drag' || method === 'toolState') return call()
      const scene = await sceneOf(doc)
      if (p?.action === 'up' || method === 'toolKey' && args[0] === 'Escape') pressed = false
      const rows = scene.objects.filter(o => scene.selection.includes(o.id))
      const action = scene.running ?? (method === 'selectTool' ? String(args[0]) : '')
      const scopes: Scope[] = []
      if (editingCommand(action) || scene.grip || (method === 'toolKey' && ['Delete','Backspace'].includes(String(args[0])))) scopes.push(...subjectScopes(scene,rows))
      if (p?.action === 'down') {
        const hit = JSON.parse(await doc.invoke<string>('collaborationPick',p.x,p.y,p.zoom))
        pressed = hit.grip
        if (hit.grip || editingCommand(action)) scopes.push(...subjectScopes(scene,scene.objects.filter(o => o.id === hit.id)))
      }
      try {
        if (method === 'selectTool' || method === 'toolKey' || method === 'toolText' || p?.action === 'up' && (scene.running || scene.grip)) {
          const diff: Diff = JSON.parse(await doc.invoke<string>('collaborationPlan','',JSON.stringify(args),JSON.stringify({tool:method})))
          scopes.push(...planScopes(scene,diff))
        }
        await gesture.take(scene,scopes,dialog)
        if (closed) throw new Error('Drawing closed')
        const result = await call()
        if (p?.action !== 'down') await finish()
        return result
      } catch (error) {
        await cancel()
        if (!(error instanceof KitRpcError)) throw error
        return { value: null as T, changed:false }
      }
    })
    return () => {
      closed = true
      holdDialog.current = null
      closeDialog.current = null
      void queue.finally(() => Promise.all([gesture.release(), dialog.release()]))
      doc.execute = execute
      doc.tool = tool
      doc.liveUpdate = live
    }
  }, [doc,host])
  return {
    open: (handles: string[], show: () => void) => holdDialog.current ? void holdDialog.current(handles,show) : show(),
    close: () => closeDialog.current?.(),
  }
}

function editingCommand(id: string) {
  return /^(object\.(?!copy|query|properties)|arrange\.|polyline\.edit|hatch\.edit|dimension\.edit|modify\.|move$|rotate$|scale$|stretch$|trim$|extend$|fillet$|erase$|mirror$|chamfer$)/i.test(id)
}
