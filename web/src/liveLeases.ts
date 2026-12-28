import { useLayoutEffect, useRef } from 'react'
import { KitRpcError } from '@kition/base/protocol'
import { kitLeases, withObjectLease, type HostConnection, type KitEngine, type Strings } from '@kition/base/editor'
import { describe, gripping } from './cad'
import { threadScope } from './engine'
import { children, confirmHeld, conflicts, object, page, parseScope, planScopes, refusal, sceneOf, subjectScopes, type Diff, type Scene, type Scope } from './leaseRules'

export { parseScope, sceneOf, type Extents, type Scene, type Subject } from './leaseRules'

// Hold the SDK callback open for the lifetime of the gesture. All target grants
// precede the first write. A refused later grant unwinds the earlier ones.
class Grants {
  private held = new Map<string, () => Promise<void>>()
  private host: HostConnection
  private t: Strings
  constructor(host: HostConnection, t: Strings) {
    this.host = host
    this.t = t
  }
  async take(scene: Scene, requested: Scope[], borrowed?: Grants) {
    const scopes = requested.flatMap(scope => scope.type === 'page' ? [scope,...children(scene,scope.page).map(object)] : [scope])
    for (const key of [...new Set(scopes.map(s => JSON.stringify(s)))].sort()) {
      if (this.held.has(key) || borrowed?.held.has(key)) {
        // Held since a press, a command's first step or a dialog's opening: the lease may have
        // expired while the connection was down, and someone else may hold it now. Before the
        // step that writes, confirm it is still this session's, else ask again (L2).
        await confirmHeld(kitLeases(this.host), this.host, this.t, key)
        continue
      }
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

/** A step whose leases cannot be planned (its trial run failed) is not run: told, never written unleased (L4). */
class Unplanned extends Error {}

/**
 * Runs a comment command under its thread's lease (`threadScope`), taken with the comment
 * permission, which a person who may only comment has; a new thread and the list take none.
 * Comments never take the drawing's leases. An agent's step already has it: the session takes what
 * `agentLeaseScope` names. Refused, it fails: the words were not written, so nothing counts them
 * or tells the people they mention (`withObjectLease` has said who holds the thread).
 */
async function underThread<T>(host: HostConnection, execute: KitEngine['execute'], command: string, params: Record<string, unknown>, edit: () => Promise<T>): Promise<T> {
  const scope = await threadScope(command, params, async () => JSON.parse(await execute('comment.list', {})))
  if (!scope) return edit()
  let result: T | undefined
  const outcome = await withObjectLease(host, scope, async () => { result = await edit() }, { permission: 'comment' })
  if (!outcome.granted) {
    const message = outcome.reason === 'unavailable' ? 'The other editors cannot be reached: this comment thread cannot be changed until the connection is back' : 'Someone else is changing this comment thread'
    throw new KitRpcError(-32000, message, { reason: outcome.reason === 'read-only' ? 'read-only' : 'cancelled' })
  }
  return result as T
}

export function useCadLeases(doc: KitEngine | null, host: HostConnection, t: Strings) {
  const holdDialog = useRef<((handles: string[], open: () => void) => Promise<void>) | null>(null)
  const closeDialog = useRef<(() => void) | null>(null)
  useLayoutEffect(() => {
    if (!doc || !kitLeases(host).available) return
    if (host.readOnly) {
      // A page that may only comment: comment commands alone write, each under its thread's lease.
      const execute = doc.execute.bind(doc)
      doc.execute = (command, params = {}, origin, ...rest) => {
        const edit = () => execute(command, params, origin, ...rest)
        return command.startsWith('comment.') && origin?.kind !== 'agent' ? underThread(host, execute, command, params, edit) : edit()
      }
      return () => { doc.execute = execute }
    }
    const execute = doc.execute.bind(doc), tool = doc.tool.bind(doc), live = doc.liveUpdate.bind(doc)
    // An agent can write through commands such as object.set that the editor does not list.
    const commands = Promise.all([doc.commands(), doc.agentCommands()]).then(lists =>
      new Set(lists.flat().filter(c => c.mutates).map(c => c.id)))
    const gesture = new Grants(host, t)
    const dialog = new Grants(host, t)
    let pressed = false
    let closed = false
    let queue = Promise.resolve()
    const ordered = <T,>(call: () => Promise<T>): Promise<T> => {
      const result = queue.then(call)
      queue = result.then(() => {}, () => {})
      return result
    }
    // The trial run that names a step's leases; when it fails the step is refused and told.
    const plan = async (command: string, params: string, context: string): Promise<Diff> => {
      try {
        return JSON.parse(await doc.invoke<string>('collaborationPlan', command, params, context)) as Diff
      } catch {
        host.notify({ level: 'warning', title: t('lease.unplanned') })
        throw new Unplanned('the change cannot be coordinated with the other editors')
      }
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
    // What a caller states beyond the agent's place (the revision its answer rests on, …) reaches the engine as it came.
    doc.execute = (command, params = {}, origin, ...rest) => ordered(async () => {
      const [agent] = rest
      const edit = () => execute(command, params, origin, ...rest)
      // Comments are beside the drawing: a thread's commands hold the thread, never the drawing's leases.
      if (command.startsWith('comment.')) {
        try { return origin?.kind === 'agent' ? await edit() : await underThread(host, execute, command, params, edit) } finally { await finish() }
      }
      const writes = command === 'file.properties' ? params.set !== undefined : command === 'grip.edit' || (await commands).has(command)
      if (!writes || ['edit.undo','edit.redo','file.export'].includes(command)) {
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
      if (command === 'grip.edit') scopes.push(...subjectScopes(scene,scene.objects.filter(o => o.handle === params.id)))
      try {
        const diff: Diff = await plan(command,JSON.stringify(params),JSON.stringify(context))
        scopes.push(...planScopes(scene,diff))
        if (command === 'arrange.bringToFront' || command === 'arrange.sendToBack') {
          const handles = Array.isArray(params.ids) ? params.ids : []
          for (const row of scene.objects) {
            const targeted = row.handle && handles.includes(origin?.kind === 'agent' ? `entity:${row.handle}` : row.handle)
            if (handles.length ? targeted : scene.selection.includes(row.id)) scopes.push(page(row.parent))
          }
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
          const diff: Diff = await plan('',JSON.stringify(args),JSON.stringify({tool:method}))
          scopes.push(...planScopes(scene,diff))
        }
        await gesture.take(scene,scopes,dialog)
        if (closed) throw new Error('Drawing closed')
        const result = await call()
        if (p?.action !== 'down') await finish()
        return result
      } catch (error) {
        await cancel()
        if (!(error instanceof KitRpcError) && !(error instanceof Unplanned)) throw error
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
  }, [doc,host,t])
  return {
    open: (handles: string[], show: () => void) => holdDialog.current ? void holdDialog.current(handles,show) : show(),
    close: () => closeDialog.current?.(),
  }
}

function editingCommand(id: string) {
  return /^(object\.(?!copy|query|properties)|arrange\.|polyline\.edit|hatch\.edit|dimension\.edit|modify\.|move$|rotate$|scale$|stretch$|trim$|extend$|fillet$|erase$|mirror$|chamfer$)/i.test(id)
}
