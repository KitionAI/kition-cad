// An agent's draft and a restored version in the CAD editor (Kit UI protocol sections 7d and 7m;
// kition-sdk data model 6.6, D1 to D9), through the development host with the KDM state and
// checkpoints kept (`?kdm-state=1&checkpoints=1`), on the sample drawing:
// a. the agent drafts a circle; the drawing does not show it; the person draws a line from the
//    command line meanwhile; the draft's comparison lists the circle and changes nothing; the person
//    accepts the draft: the status bar counts both, and the merge did what the comparison said;
// b. one Undo (the frame's Undo button) takes back the circle only, the person's line stays; Redo
//    brings the circle back;
// c. a draft whose merge the drawing's repair takes back entirely: the agent puts the person's
//    line (on layer 0) on layer Doors while the person deletes Doors; the comparison (which runs the repair)
//    lists nothing, the merge changes nothing (same KDM state version, the line stays on its layer)
//    and records no step: the person's next Undo takes back their own deletion;
// d. a draft that changes the layer of the circle the person moved to another layer meanwhile is
//    refused, naming the rule, and changes nothing; the person discards it;
// e. a labelled checkpoint of the saved drawing, a line drawn after it, the checkpoint restored
//    through the host: the drawing has the checkpoint's objects; one Undo brings the later line back.
// node tests/drafts.mjs [chromium|webkit]
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const PATH = 'Sample.dxf'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1600, height: 1000 } })
context.setDefaultTimeout(10000)
const page = await context.newPage()
// The editor's autosave off: this test saves with the Save button, which shows only while an edit waits.
await page.addInitScript(() => window.localStorage.setItem('kit.cad.autosave', 'off'))
const kit = page.frameLocator('#kit')
const input = kit.getByTestId('cad-command-line')
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const until = async (check, message) => {
  for (let n = 0; n < 200; n += 1) {
    if (await check().catch(() => false)) return
    await page.waitForTimeout(100)
  }
  assert.fail(typeof message === 'function' ? await message() : message)
}
/** Runs an engine command through the host's AI bridge (`draft`: in the agent's draft). */
const run = (command, params = {}, draft = false) =>
  page.evaluate(async ({ command, params, draft }) => (await window.devHost.connection().ai.run([{ command, params }], false, draft ? { draft: true } : undefined)).completed[0].result, { command, params, draft })
/** The drawing as the editor answers it (`ai/inspect`), or (`draft`) the agent's draft of it. */
const details = (draft = false) =>
  page.evaluate(async (draft) => {
    // The person's drawing as the host reads it (`origin: "system"`); the draft as the agent reads it.
    const answer = await window.devHost.connection().ai.inspect(draft ? { draft: true } : { origin: 'system' })
    return answer.details ?? answer
  }, draft)
/** Look up layer names in the same drawing or draft that supplied their IDs. */
const layers = async (draft = false) => page.evaluate(async draft =>
  (await window.devHost.connection().ai.inspect({ draft })).details.layers, draft)
const query = async (type, draft = false) => {
  const { entities } = await run('object.query', { kind: type }, draft)
  const names = new Map((await layers(draft)).map(layer => [layer.id, layer.name]))
  return entities.map(entity => {
    assert.match(entity.id, /^entity:/)
    assert.ok(names.has(entity.layer), `unknown layer ${entity.layer}`)
    return { ...entity, layer: names.get(entity.layer) }
  })
}
const objects = async (draft = false) => draft ? (await run('object.query', {}, true)).count : (await details()).entities
/** Whether the status bar counts `count` objects: what the person sees. */
const counted = async (count) => (await kit.getByTestId('cad-status').textContent()) === `${count} objects`
const layerNames = async () => (await details()).layers.map((layer) => layer.name)
/** The KDM state's version, as bytes. */
const version = () => page.evaluate(async () => [...new Uint8Array(await window.devHost.connection().kdmState.version())])
const empty = (summary) => ['created', 'changed', 'deleted', 'texts'].every((key) => (summary?.[key] ?? []).length === 0)
const compare = () => page.evaluate(() => window.devHost.connection().draft.compare({ maxSize: 256 }))
const merge = () => page.evaluate(() => window.devHost.connection().draft.merge({ kind: 'agent', principal: 'agent:test' }))
/** The person types `entries` into the command line, each followed by Enter, and waits for the command to end. */
const command = async (...entries) => {
  for (const text of entries) {
    await input.fill(text)
    await input.press('Enter')
    await page.waitForTimeout(150)
  }
  await until(async () => (await details()).running == null, 'the command ends')
}
/** The person draws a line from the command line; answers its handle. */
const drawLine = async (from, to) => {
  const before = new Set((await query('line')).map((line) => line.id))
  const count = await objects()
  await command('line', from, to, '')
  await until(async () => (await objects()) === count + 1, `the line from ${from} to ${to} is drawn`)
  const made = (await query('line')).find((line) => !before.has(line.id))
  assert.ok(made, 'the new line is listed')
  return made.id
}
const press = async (id) => {
  await until(() => kit.getByTestId(id).isEnabled(), `${id} is enabled`)
  await kit.getByTestId(id).click()
}
let failures = 0

try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?modes=classic&locale=en-US&kdm-state=1&checkpoints=1`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  await kit.getByTestId('cad-status').waitFor()
  await until(async () => (await objects()) > 0, 'the sample drawing is open')
  const start = await objects()
  await until(() => counted(start), 'the status bar counts the sample\'s objects')
  if ((await kit.getByTestId('cad-layers').count()) === 0) await kit.getByTestId('cad-layer-properties').click()
  await kit.getByTestId('cad-layers').waitFor()

  // a. The agent drafts a circle; the drawing does not show it.
  const isDrafted = (circle) => Math.abs(circle.center?.x - 420) < 1e-9 && Math.abs(circle.center?.y - 40) < 1e-9
  await run('circle.add', { center: { x: 420, y: 40 }, radius: 9 }, true)
  assert.equal(await objects(true), start + 1, 'the draft holds the circle')
  assert.ok((await query('circle', true)).some(isDrafted), 'the draft lists the circle')
  assert.equal(await objects(), start, 'the drawing does not, yet')
  // The person makes layer 0 current and draws a line on it meanwhile.
  await kit.getByTestId('cad-layer').selectOption('0')
  await until(async () => (await details()).currentLayer === '0', 'layer 0 is current')
  const line = await drawLine('10,250', '120,260')
  // The comparison lists the circle (one new entity) and changes nothing in the drawing.
  const compared = await compare()
  const createdEntities = compared.summary.created.filter((change) => change.type === 'Entity')
  assert.equal(createdEntities.length, 1, `the comparison lists one new entity: ${JSON.stringify(compared.summary)}`)
  assert.equal(await objects(), start + 1, 'comparing changes nothing')
  assert.ok(!(await query('circle')).some(isDrafted))
  // The person accepts the draft: both are in the drawing, and the merge did what the comparison said.
  const merged = await merge()
  assert.equal(merged.merged, true, 'the draft merged')
  assert.deepEqual(merged.summary, compared.summary, 'the merge changed what the comparison listed')
  await until(() => counted(start + 2), 'the status bar counts the draft\'s circle and the person\'s line')
  assert.ok((await query('circle')).some(isDrafted), 'the drawing holds the draft\'s circle')
  assert.ok((await query('line')).some((listed) => listed.id === line), 'and the person\'s line')
  console.log(`PASS ${which}: a draft merged with the person's line drawn meanwhile, as its comparison said`)

  // b. One Undo takes back the draft's circle only; Redo brings it back.
  await press('cad-undo')
  await until(() => counted(start + 1), 'Undo takes the circle back')
  assert.ok(!(await query('circle')).some(isDrafted), 'the draft\'s circle is gone')
  assert.ok((await query('line')).some((listed) => listed.id === line), 'the person\'s line stays')
  await press('cad-redo')
  await until(() => counted(start + 2), 'Redo brings the circle back')
  assert.ok((await query('circle')).some(isDrafted))
  console.log(`PASS ${which}: one Undo takes back the draft only, Redo brings it back`)

  // c. The person makes layer Doors and makes 0 current again; the agent's draft puts the person's
  // line (on layer 0) on Doors; the person deletes Doors meanwhile. The merge leaves the line on a
  // layer that is gone; the drawing's repair moves it to layer 0, where it was.
  const lineLayer = (await query('line')).find((listed) => listed.id === line).layer
  assert.equal(lineLayer, '0', 'the person\'s line is on layer 0')
  await kit.getByTestId('cad-new-layer').click()
  await kit.locator('#param-name').fill('Doors')
  await kit.getByTestId('command-dialog-run').click()
  await until(async () => (await details()).currentLayer === 'Doors', 'the new layer Doors is current')
  await kit.getByTestId('cad-layer').selectOption(lineLayer)
  await until(async () => (await details()).currentLayer === lineLayer, `${lineLayer} is current again`)
  await run('object.set', { ids: [line], layer: (await layers()).find(layer => layer.name === 'Doors').id }, true)
  assert.equal((await query('line', true)).find((listed) => listed.id === line)?.layer, 'Doors', 'the draft puts the line on Doors')
  await kit.getByTestId('cad-layer-Doors-delete').click()
  await until(async () => !(await layerNames()).includes('Doors'), 'the person deletes Doors')
  const at = await version()
  // The comparison runs the repair (the line goes back to its layer): it lists nothing.
  const noChange = await compare()
  assert.ok(empty(noChange.summary), `the comparison lists nothing: ${JSON.stringify(noChange.summary)}`)
  const mergedNothing = await merge()
  assert.equal(mergedNothing.merged, true, 'the draft merged')
  assert.ok(empty(mergedNothing.summary), `the merge changed nothing: ${JSON.stringify(mergedNothing.summary)}`)
  assert.deepEqual(await version(), at, 'the KDM state\'s version stays')
  assert.equal((await query('line')).find((listed) => listed.id === line)?.layer, lineLayer, 'the line stays on its layer')
  assert.ok(!(await layerNames()).includes('Doors'), 'Doors stays deleted')
  assert.equal(await objects(), start + 2)
  // No step was recorded: the person's next Undo takes back their own deletion of Doors.
  await press('cad-undo')
  await until(async () => (await layerNames()).includes('Doors'), 'the next Undo takes back the person\'s deletion of Doors')
  assert.equal(await objects(), start + 2, 'and nothing else')
  console.log(`PASS ${which}: a merge the repair takes back changes nothing and leaves no undo step`)

  // d. The agent's draft puts the sample's circle on Walls; the person puts every object on layer 0
  // meanwhile (the Properties panel, every object selected): the merge is refused.
  const circle = (await query('circle')).find((listed) => !isDrafted(listed))
  assert.ok(circle && circle.layer !== '0' && circle.layer !== 'Walls', `the sample has a circle on its own layer: ${JSON.stringify(circle)}`)
  await run('object.set', { ids: [circle.id], layer: (await layers()).find(layer => layer.name === 'Walls').id }, true)
  assert.equal((await query('circle', true)).find((listed) => listed.id === circle.id)?.layer, 'Walls', 'the draft puts the circle on Walls')
  await command('selectall')
  await until(async () => (await details()).selectedObjects.length === start + 2, 'every object is selected')
  await kit.getByTestId('cad-selection-layer').selectOption('0')
  await until(async () => (await details()).selectedObjects.every((object) => object.layer === '0'), 'the person puts every object on layer 0')
  const before = await version()
  const refused = await merge().then((answer) => `merged: ${JSON.stringify(answer)}`, (error) => String(error?.message ?? error))
  assert.match(refused, /rule D\d/, `the merge is refused, naming the rule: ${refused}`)
  assert.deepEqual(await version(), before, 'the refused merge changes nothing')
  assert.equal((await query('circle')).find((listed) => listed.id === circle.id)?.layer, '0', 'the circle stays on the person\'s layer')
  assert.equal(await objects(), start + 2)
  await page.evaluate(() => window.devHost.connection().draft.discard())
  console.log(`PASS ${which}: a draft colliding with the person's edit is refused and changes nothing`)

  // e. A labelled checkpoint of the saved drawing; a line after it; the checkpoint restored; Undo.
  await input.press('Escape')
  await input.press('Escape')
  await until(async () => (await details()).selectedObjects.length === 0, 'the selection is cleared')
  const fileVersion = () => page.evaluate((path) => window.devHost.files.get(path)?.version ?? 0, PATH)
  const saved = await fileVersion()
  await kit.getByTestId('cad-save').click()
  await until(async () => (await fileVersion()) > saved, 'saved through the host')
  await until(() => page.evaluate((path) => window.devHost.history.kdmState(path) != null, PATH), 'the KDM state is stored with the save')
  const checkpoint = await page.evaluate(() => window.devHost.recordCheckpoint({ origin: 'save', label: 'Before the last line' }))
  assert.ok(checkpoint?.id, 'a checkpoint is recorded')
  const listed = await page.evaluate((path) => window.devHost.history.checkpoints(path), PATH)
  assert.ok(listed.some((entry) => entry.id === checkpoint.id && entry.label === 'Before the last line'), `the checkpoint is listed with its label: ${JSON.stringify(listed)}`)
  const later = await drawLine('200,300', '260,320')
  await until(() => counted(start + 3), 'the status bar counts the later line')
  await page.evaluate((id) => window.devHost.restoreCheckpoint(id), checkpoint.id)
  await until(() => counted(start + 2), 'the restore gives back the checkpoint\'s objects')
  assert.ok(!(await query('line')).some((listed) => listed.id === later), 'the later line is gone')
  assert.ok((await query('circle')).some(isDrafted), 'the checkpoint holds the merged circle')
  await press('cad-undo')
  await until(() => counted(start + 3), 'one Undo brings the later line back')
  assert.ok((await query('line')).some((listed) => listed.id === later))
  console.log(`PASS ${which}: a restored checkpoint is one step of the person's Undo`)
  assert.deepEqual(errors, [], 'no page errors')
} catch (error) {
  failures += 1
  console.log(`FAIL ${which}: ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  if (errors.length) console.log(`page errors:\n${errors.slice(0, 8).join('\n')}`)
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
