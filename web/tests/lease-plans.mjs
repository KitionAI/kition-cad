// Leases while the drawing is co-edited (`src/liveLeases.ts`, feature cad.collab.live): every
// object a step's trial run writes is leased, the root's registers and objects no scene row names
// included, while text typed and what follows a leased object take none (L4); a lease held since a
// press, a command's first step or a dialog's opening is confirmed before the step that writes, and
// a refusal says why: someone else holds it now, or the other editors cannot be reached (L1, L2).
// Runs in Node (type stripping).
import assert from 'node:assert/strict'
import { confirmHeld, planScopes } from '../src/leaseRules.ts'

const scene = {
  objects: [
    { id: 'e1', parent: 'model', handle: '2A' },
    { id: 'l1', parent: 'layers', name: 'walls' },
    { id: 'b1', parent: 'blocks', name: 'door', container: true },
    { id: 'e2', parent: 'b1', handle: '3B' },
  ],
  selection: [],
  running: null,
  grip: false,
}
const keys = (scopes) => [...new Set(scopes.map((scope) => JSON.stringify(scope)))].sort()
const diff = (changed = [], deleted = [], created = [], moved = []) => ({ changed, deleted, created, moved })

// An entity moved: its object.
assert.deepEqual(keys(planScopes(scene, diff([{ id: 'e1', type: 'Entity', fields: ['kind'] }]))), [JSON.stringify({ type: 'object', page: 'model', id: 'e1' })])
// Text typed merges: no lease.
assert.deepEqual(planScopes(scene, diff([{ id: 'e1', type: 'Entity', fields: ['text'] }])), [])
// A header variable and the parametric settings: the root's registers.
assert.deepEqual(keys(planScopes(scene, diff([{ id: 'drawing', type: 'Drawing', fields: ['header', 'parametric', 'model', 'recordIdsUsed'] }]))), [
  JSON.stringify({ type: 'object', page: 'drawing', id: 'header' }),
  JSON.stringify({ type: 'object', page: 'drawing', id: 'parametric' }),
])
// New entities only list themselves in their space: no lease, so two people draw at once.
assert.deepEqual(planScopes(scene, diff([{ id: 'drawing', type: 'Drawing', fields: ['model'] }], [], [{ id: 'e9', type: 'Entity', fields: [] }])), [])
// An object no scene row names is leased all the same (never written unleased).
assert.deepEqual(keys(planScopes(scene, diff([{ id: 'x1', type: 'Mystery', fields: ['data'] }]))), [JSON.stringify({ type: 'object', page: 'drawing', id: 'x1' })])
// A constraint or a table cell follows the objects it belongs to.
assert.deepEqual(planScopes(scene, diff([], [{ id: 'c1', type: 'Constraint', fields: [] }])), [])
// A block redefined: the block, the block as a page and its entities.
assert.deepEqual(keys(planScopes(scene, diff([{ id: 'b1', type: 'Block', fields: ['data'] }]))), keys([
  { type: 'object', page: 'blocks', id: 'b1' }, { type: 'page', page: 'b1' },
]))

// A held lease still this session's: the step goes on, nobody is told.
const t = (key, values) => `${key}${values ? ` ${JSON.stringify(values)}` : ''}`
const host = () => ({ notices: [], init: { capabilities: [] }, notify(notice) { this.notices.push(notice) } })
{
  const h = host()
  await confirmHeld({ reconfirm: async () => ({ granted: true, lease: null }) }, h, t, 'scope')
  assert.deepEqual(h.notices, [])
}
// Someone else holds it now: refused, the holder named.
{
  const h = host()
  await assert.rejects(confirmHeld({ reconfirm: async () => ({ granted: false, reason: 'held', holder: { principalId: 'ada', name: 'Ada', self: false } }) }, h, t, 'scope'), /Ada is editing this object/)
  assert.equal(h.notices.length, 1)
  assert.equal(h.notices[0].title, 'lease.held {"name":"Ada"}')
}
// The lease expired and the host cannot be reached: refused, and the person is told so.
{
  const h = host()
  await assert.rejects(confirmHeld({ reconfirm: async () => ({ granted: false, reason: 'unavailable', holder: null }) }, h, t, 'scope'), /other editors cannot be reached/)
  assert.deepEqual(h.notices, [{ level: 'warning', title: 'lease.unreachable' }])
}
console.log('lease-plans: every write leased, held leases confirmed, refusals say why')
