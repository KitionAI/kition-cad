/**
 * The rules of CAD's leases while the drawing is co-edited, apart from the editor (`liveLeases.ts`
 * runs them): the scopes a step's trial run names, when two scopes conflict, and what a refusal
 * says. Imports the SDK's protocol only, so Node runs it (tests/lease-plans.mjs).
 */
import { KitRpcError, colourOf } from '@kition/base/protocol'
import type { HostConnection, KitEngine, KitLeases, LeaseOutcome, Strings } from '@kition/base/editor'
import type { TextBox } from './cad'

export type Extents = { x: number; y: number; width: number; height: number }
export type Subject = {
  id: string
  parent: string
  handle?: string
  name?: string
  container?: boolean
  members?: string[]
  /** The object's extents on the canvas, in document pixels; absent when it does not draw. */
  extents?: Extents
  edit?: { text: string; box: TextBox }
}
export type Scene = { objects: Subject[]; selection: string[]; running: string | null; grip: boolean }
export const sceneOf = async (doc: KitEngine): Promise<Scene> => JSON.parse(await doc.invoke<string>('collaborationScene'))
export type Scope = { type: 'page'; page: string } | { type: 'object'; page: string; id: string }
export const page = (id: string): Scope => ({ type: 'page', page: id })
export const object = (row: Subject): Scope => ({ type: 'object', page: row.parent, id: row.id })
export function parseScope(key: string): Scope | null {
  if (!key.startsWith('{')) return null
  try {
    const s = JSON.parse(key)
    if (typeof s.page === 'string' && (s.type === 'page' || (s.type === 'object' && typeof s.id === 'string'))) return s
  } catch { /* Other kit scopes have no drawing location. */ }
  return null
}

export function subjectScopes(scene: Scene, rows: Subject[]): Scope[] {
  return rows.flatMap(row => [
    object(row), ...(row.container ? [page(row.id)] : []),
    ...scene.objects.filter(child => row.members?.includes(child.id)).map(object),
  ])
}

type Entry = { id: string; type: string; fields: string[] }
export type Diff = { created: Entry[]; changed: Entry[]; deleted: Entry[]; moved: { id: string; from?: {parent:string}; to?: {parent:string} }[] }
const orderTable: Record<string,string> = { Layer: 'layers', Layout: 'layouts' }
/**
 * The root's fields a step writes as its own registers (not the lists and maps whose entries the
 * created and deleted objects already name): each is leased as an object on page `drawing`.
 */
const DRAWING_REGISTERS = new Set(['header', 'parametric'])
/** Objects a step changes as a consequence of the objects it leases: a constraint follows its entities (and the constraint lease). */
const FOLLOWERS = new Set(['Constraint', 'TableCell'])
export function planScopes(scene: Scene, diff: Diff): Scope[] {
  const rows = new Map(scene.objects.map(r => [r.id,r]))
  const result: Scope[] = []
  for (const e of [...diff.changed,...diff.deleted]) {
    if (e.fields.length && e.fields.every(f => f === 'text' || f === 'removedText')) continue
    const row = rows.get(e.id)
    if (row) result.push(...subjectScopes(scene,[row]))
    else if (e.type === 'Drawing') {
      for (const field of e.fields) if (DRAWING_REGISTERS.has(field)) result.push(object({ id: field, parent: 'drawing' }))
    }
    // Every other object a step writes is leased too (L4): no write goes unleased.
    else if (!FOLLOWERS.has(e.type)) result.push(object({ id: e.id, parent: 'drawing' }))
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
export function children(scene: Scene, container: string) {
  const owner = scene.objects.find(o => o.id === container)
  return scene.objects.filter(o => o.parent === container || owner?.members?.includes(o.id))
}

export function conflicts(scene: Scene, scope: Scope, held: string) {
  if (held === '*') return true
  const other = parseScope(held)
  if (!other) return false
  if (scope.type === 'object' && other.type === 'object') return scope.id === other.id
  if (scope.page === other.page) return true
  if (scope.type === 'page' && other.type === 'object') return children(scene,scope.page).some(o => o.id === other.id)
  if (other.type === 'page' && scope.type === 'object') return children(scene,other.page).some(o => o.id === scope.id)
  return false
}

type Refusal = Extract<LeaseOutcome, { granted: false }>

/** The error a refused step ends with: who holds the object, or that the other editors cannot be reached (L1). */
export function refusal(outcome: Refusal, scope: string) {
  const message = outcome.reason === 'unavailable' ? 'The other editors cannot be reached' : (outcome.holder?.name ?? 'Another editor') + ' is editing this object'
  return new KitRpcError(-32000, message, { reason:outcome.reason, holder:outcome.holder, scope })
}

/** Tells the person why a held step was not written (the SDK tells it for a lease it is asked for). */
function tellRefusal(host: Pick<HostConnection, 'notify' | 'init'>, t: Strings, outcome: Refusal) {
  if (outcome.reason === 'unavailable') host.notify({ level: 'warning', title: t('lease.unreachable') })
  else if (outcome.reason === 'held') {
    const holder = outcome.holder
    const title = holder ? t('lease.held', { name: holder.name }) : t('lease.heldSomeone')
    host.notify(holder && (holder.color || host.init.capabilities.includes('notice-color')) ? { level: 'info', title, color: colourOf(holder.principalId, holder.color) } : { level: 'info', title })
  }
}

/**
 * Before a step writes under a lease this session took earlier (L2): it must still be this
 * session's. Refused (someone else holds it now, or the host cannot be reached), the person is
 * told and the step ends with the refusal.
 */
export async function confirmHeld(leases: Pick<KitLeases, 'reconfirm'>, host: Pick<HostConnection, 'notify' | 'init'>, t: Strings, scope: string) {
  const still = await leases.reconfirm(scope)
  if (still.granted) return
  tellRefusal(host, t, still)
  throw refusal(still, scope)
}
