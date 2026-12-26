// What the editor says of a file it does not save whole (`src/lossNotice.ts`, feature
// cad.file.dxf): what the engine names of the file becomes sentences of the editor's own in both
// languages, with what to do; a kind it has no sentence for is said in the engine's words, and
// nothing is said of a file that is all there. A save waits only where the engine would refuse it. Runs in Node (type stripping).
import assert from 'node:assert/strict'
import { describe } from '../src/cad.ts'
import { NOT_KEPT_KINDS, UNREAD_KINDS, lossNotice } from '../src/lossNotice.ts'
import { CATALOGS } from '../src/strings.ts'

const strings = (locale) => (key, values = {}) => (CATALOGS[locale][key] ?? key).replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? `{${name}}`))
const loss = (kind, name = 'Acme', count = 3) => ({ kind, name, count, text: `the engine's words for ${kind}` })

assert.equal(lossNotice(strings('en-US'), 'unread', []), null)
assert.equal(lossNotice(strings('en-US'), 'notKept', []), null)

for (const locale of Object.keys(CATALOGS)) {
  const t = strings(locale)
  for (const [group, kinds] of [['unread', UNREAD_KINDS], ['notKept', NOT_KEPT_KINDS]]) {
    for (const kind of kinds) {
      const { title, message } = lossNotice(t, group, [loss(kind)])
      assert.equal(title, CATALOGS[locale][`${group}.title`], `${locale} ${group}`)
      assert.ok(!message.includes(`${group}.`) && !message.includes('{') && !message.includes("engine's"), `${locale} ${group}.${kind}: ${message}`)
      assert.ok(message.endsWith(CATALOGS[locale][`${group}.whatNow`]), `${locale} ${group}.${kind}: ${message}`)
    }
  }
}

// What the file has is named, each thing once.
const all = lossNotice(strings('en-US'), 'notKept', [loss('release', 'R2018', 0), loss('xdata', 'ROOM_SCHEDULE', 1)])
assert.ok(all.message.includes('not R2018.') && all.message.includes('ROOM_SCHEDULE'), all.message)
// A kind newer than the editor.
assert.ok(lossNotice(strings('en-US'), 'unread', [loss('newer')]).message.startsWith("the engine's words for newer. "))

// Saving on its own waits for the engine's refusal, not for what the file has: a comment alone is saved.
const unread = [loss('codePage')]
assert.equal(describe({ inspected: { unread } }).saveRefused, false)
assert.equal(describe({ inspected: { unread, saveRefused: true } }).saveRefused, true)

console.log('PASS loss notices')
