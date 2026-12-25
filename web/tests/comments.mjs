// Comments on a drawing (feature cad.review.comments), through the development host:
// node tests/comments.mjs [chromium|webkit].
// The person selects a circle and starts a thread from the frame's comments panel; the thread is
// anchored to the circle (its pin at the circle's upper-right extents corner) and its pin follows
// the circle when it moves; a reply; Cmd/Ctrl+Z after the comment takes back the drawing change
// before it and never the comment; resolving takes the pin away. A person who may only comment
// (`?role=commenter`) starts a thread on the read-only drawing with nothing selected: the field
// says to click the drawing and its Send stays disabled until a click there gives the thread that
// point, written as them.
// Needs the engine built into public/ (pnpm run engine). Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } })
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${which} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const kit = page.frameLocator('#kit')
const ai = (steps) => page.evaluate(async (steps) => window.devHost.connection().ai.run(steps, false), steps)
const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
const threads = async () => (await ai([{ command: 'comment.list', params: {} }])).completed[0].result.threads
const panel = () => kit.getByTestId('cad-comments-panel')
const pin = (thread) => kit.locator(`.cad-comment-pin[data-thread="${thread}"]`)
/** Where a thread's pin points (its bottom-left corner), in page pixels; null without a pin. */
const pinAt = async (thread) => {
  if ((await pin(thread).count()) === 0) return null
  const box = await pin(thread).boundingBox()
  return box ? { x: box.x, y: box.y + box.height } : null
}
async function opened(query) {
  await page.goto(`${origin}/dev.html?locale=en-US&open=1${query}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  return until(async () => (await details()).entities > 0, 200)
}
async function openPanel() {
  if ((await panel().count()) === 0) await kit.getByTestId('cad-comments').click()
  return until(async () => (await panel().count()) === 1)
}
async function startThread(text) {
  const start = (await kit.getByTestId('cad-comments-panel-new').count()) ? kit.getByTestId('cad-comments-panel-new') : kit.getByTestId('cad-comments-panel-empty-new')
  await start.click()
  const input = kit.getByTestId('cad-comments-panel-composer-input')
  if (!(await until(async () => (await input.count()) === 1))) return false
  await input.fill(text)
  await kit.getByTestId('cad-comments-panel-composer-send').click()
  return true
}

try {
  step('the drawing opens', await opened(''))
  const mod = (await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'
  // The person draws a circle on the command line (their own undo step), then it is selected.
  const input = kit.getByTestId('cad-command-line')
  const typed = async (...entries) => {
    for (const text of entries) { await input.fill(text); await input.press('Enter'); await page.waitForTimeout(150) }
    await until(async () => (await details()).running == null)
  }
  const start = (await details()).entities
  await typed('circle', '60,250', '10')
  step('the person draws a circle', await until(async () => (await details()).entities === start + 1))
  const circle = await page.evaluate(async () => {
    const { ai } = window.devHost.connection()
    return (await ai.run([{ command: 'object.query', params: { kind: 'circle' } }], false, { origin: 'system' })).completed[0].result.entities.at(-1).id
  })
  await typed('zoom', 'e')
  // SELECT, the last object: the person's selection (an agent's selection is put back after its run).
  await typed('select', 'l', '')
  step('the circle is selected', await until(async () => JSON.stringify((await details()).selectedObjects?.map((o) => o.id) ?? []) === JSON.stringify([circle])), JSON.stringify((await details()).selectedObjects))
  const count = (await details()).entities
  step('the comments button is in the top bar', (await kit.getByTestId('cad-comments').count()) === 1)
  step('the comments panel opens', await openPanel())
  step('a new thread on the selection', await startThread('Is this hole needed?'))
  step('the engine holds the thread', await until(async () => (await threads()).length === 1))
  let [thread] = await threads()
  step('anchored to the circle in model space', thread.anchor.ids?.length === 1 && thread.space === 'layout:model' && JSON.stringify(thread.at) === JSON.stringify({ x: 70, y: 260 }), JSON.stringify(thread))
  step('the panel lists it', await until(async () => (await panel().textContent()).includes('Is this hole needed?')))
  step('its pin shows', await until(async () => (await pinAt(thread.id)) !== null))

  // The pin follows the circle, moved by the person.
  const before = await pinAt(thread.id)
  await input.press('Escape')
  await input.press('Escape')
  await until(async () => ((await details()).selectedObjects ?? []).length === 0)
  await typed('move', 'l', '', '0,0', '20,0')
  step('the pin follows the circle', await until(async () => {
    const after = await pinAt(thread.id)
    return after && before && after.x > before.x + 2 && Math.abs(after.y - before.y) <= 2
  }), JSON.stringify({ before, after: await pinAt(thread.id), at: (await threads())[0]?.at }))

  // A reply.
  await kit.getByTestId('cad-comments-panel-thread-body').first().click()
  const reply = kit.getByTestId('cad-comments-panel-thread-reply-input').first()
  step('the thread takes a reply', await until(async () => (await reply.count()) === 1))
  await reply.fill('Yes, for the bolt.')
  await kit.getByTestId('cad-comments-panel-thread-reply-send').first().click()
  step('the reply is in the thread', await until(async () => (await threads())[0]?.comments.length === 2))

  // Undo after the comments: the move goes back, the comments stay.
  await kit.locator('.kui-app').first().focus()
  await kit.locator('.kui-app').first().press(`${mod}+KeyZ`)
  step('Undo takes back the move', await until(async () => JSON.stringify((await threads())[0]?.at) === JSON.stringify({ x: 70, y: 260 })), JSON.stringify((await threads())[0]?.at))
  step('and leaves both comments', (await threads())[0]?.comments.length === 2)
  await kit.locator('.kui-app').first().press(`${mod}+KeyZ`)
  step('Undo again takes back the circle, not a comment', await until(async () => (await details()).entities === count - 1) && (await threads())[0]?.comments.length === 2, JSON.stringify(await threads()))
  step('the thread on the gone circle is orphaned', (await threads())[0]?.orphaned === true)
  await kit.locator('.kui-app').first().press(`${mod}+Shift+KeyZ`)
  step('Redo brings the circle back', await until(async () => (await details()).entities === count))

  // An annotation on an entity belongs to its space even while another layout is open.
  await kit.getByTestId('cad-layout-Layout1').click()
  step('another layout hides the model pin', await until(async () => (await details()).space === 'Layout1' && (await pinAt(thread.id)) === null))
  await panel().locator('[data-thread]').first().press('Enter')
  step('activating the thread returns to its anchor in model space', await until(async () => {
    const point = await pinAt(thread.id)
    const box = await kit.getByTestId('kit-canvas-surface').boundingBox()
    return (await details()).space === 'Model' && point && box && Math.abs(point.x - box.x - box.width / 2) < 3 && Math.abs(point.y - box.y - box.height / 2) < 3
  }))
  step('locating the anchor leaves the drawing intact', (await details()).entities === count)

  // Resolve: the pin goes.
  ;[thread] = await threads()
  await kit.getByTestId('cad-comments-panel-thread-body').first().click().catch(() => undefined)
  await kit.getByTestId('cad-comments-panel-thread-resolve').first().click()
  step('resolve marks the thread resolved', await until(async () => (await threads())[0]?.resolved === true))
  step('a resolved thread has no pin', await until(async () => (await pinAt(thread.id)) === null))

  // A person who may only comment: the drawing is read-only, a thread is theirs.
  step('opens as a commenter', await opened('&role=commenter'))
  const entities = (await details()).entities
  step('the commenter has the comments panel', await openPanel())
  // Nothing selected (plan 5.2 D5, D10): no thread where the person did not point. The field opens
  // saying to click the drawing, Send stays disabled until the click, the thread is at that point.
  await kit.getByTestId('cad-comments-panel-new').or(kit.getByTestId('cad-comments-panel-empty-new')).first().click()
  const field = kit.getByTestId('cad-comments-panel-composer-input')
  const sendButton = kit.getByTestId('cad-comments-panel-composer-send')
  step('the commenter starts a thread', await until(async () => (await field.count()) === 1))
  const newThread = async () => (await kit.getByTestId('cad-comments-panel-new-thread').textContent()) ?? ''
  step('it says to click the drawing', /Click the drawing/.test(await newThread()), await newThread())
  await field.fill('A commenter\'s question')
  step('Send stays disabled until a place is clicked', await sendButton.isDisabled())
  const surface = await kit.getByTestId('kit-canvas-surface').boundingBox()
  const spot = { x: Math.round(surface.x + surface.width * 0.3), y: Math.round(surface.y + surface.height * 0.4) }
  await page.mouse.click(spot.x, spot.y)
  step('a click on the drawing enables Send', await until(async () => !(await sendButton.isDisabled())))
  await sendButton.click()
  const theirs = async () => (await threads()).find((item) => item.comments[0]?.body === 'A commenter\'s question')
  step('written as the commenter, at a point of model space', await until(async () => {
    const made = await theirs()
    return made && made.comments[0].author === 'dev-commenter' && made.space === 'layout:model' && Number.isFinite(made.at?.x) && Number.isFinite(made.at?.y) && !made.anchor.ids?.length
  }), JSON.stringify(await threads()))
  step('at the point clicked', await until(async () => {
    const at = await pinAt((await theirs()).id)
    return at && Math.abs(at.x - spot.x) < 3 && Math.abs(at.y - spot.y) < 3
  }), JSON.stringify({ spot, pin: await pinAt((await theirs())?.id) }))
  step('the drawing itself stays as it was', (await details()).entities === entities)
  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  failures += 1
  console.log(`FAIL ${which} ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
