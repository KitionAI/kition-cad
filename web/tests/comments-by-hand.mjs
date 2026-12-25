// Comments by hand (comments-by-hand-1216, rules H1-H10): a person selects something in a drawing
// and comments on exactly that, with the real mouse and keyboard, through the development host.
// Commands only read the state back for a check (`comment.list`, the editor's state); nothing a
// person does is done by a command.
//
//   node tests/comments-by-hand.mjs <chromium|webkit> [--record <dir>]
//
// Without --record it is a test: every check must pass (exit status 1 otherwise). With --record it
// goes on after a failed check, takes a PNG of the 1440x900 page after each step into <dir> and
// writes <dir>/result.json. The drawing is the development host's sample (a circle at 235,130 of
// radius 30, the text "Living room" at 60,180), with its KDM state kept (`kdm-state=1`): a DXF holds
// no comments, the threads are kept beside it. Needs the engine built into public/ (pnpm run
// engine). Run it with no HTTP proxy set.
import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const at = process.argv.indexOf('--record')
const record = at > 0 ? resolve(process.argv[at + 1] ?? 'test-results/comments-by-hand') : null
if (record) mkdirSync(record, { recursive: true })
const commit = (() => {
  if (process.env.KIT_COMMIT) return process.env.KIT_COMMIT
  try {
    return execFileSync('git', ['rev-parse', 'HEAD'], { cwd: fileURLToPath(new URL('..', import.meta.url)), encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  } catch {
    return 'unknown'
  }
})()

const server = await createServer({ configFile: fileURLToPath(new URL('../vite.config.ts', import.meta.url)), server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
context.setDefaultTimeout(15000)
const page = await context.newPage()
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const kit = page.frameLocator('#kit')
const mod = (await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'
const NEW_COMMENT_KEY = `${mod}+Alt+KeyM`

/** A failed check: the step ends with this note (in a test, the run fails). */
class Check extends Error {
  constructor(note, status = 'fail') {
    super(note)
    this.status = status
  }
}
const check = (ok, note, status = 'fail') => {
  if (!ok) throw new Check(note, status)
}
const steps = []
let current = null
/** A check that cannot apply here: said, and noted in the step, not failed. */
function skip(name, reason) {
  console.log(`  SKIP ${which} ${current?.id ?? '-'} ${name} - ${reason}`)
  current?.skipped.push(`${name}: ${reason}`)
}
/** A picture of this moment of the step, `<id>-<what>.png`; `main`: the step's picture (its `shot`). */
async function snap(what, main = false) {
  if (!record || !current) return
  // What the step opened has finished appearing (a popover fades in).
  await page.waitForTimeout(450)
  const name = `${current.id}-${what}.png`
  await page.screenshot({ path: join(record, name) }).catch(() => undefined)
  if (main) current.shot = name
}
async function step(id, rule, title, run) {
  let status = 'pass'
  let note
  current = { id, shot: null, skipped: [] }
  try {
    await run()
  } catch (error) {
    status = error instanceof Check ? error.status : 'fail'
    note = error instanceof Check ? error.message : `error: ${String(error?.message ?? error).split('\n')[0]}`
  }
  // No step ends with an error shown to the person ("The command failed").
  const failedToast = kit.locator('.kui-toast[data-level="error"]')
  if (status === 'pass' && (await visible(failedToast))) {
    status = 'fail'
    note = `an error shows: ${(await failedToast.first().textContent())?.trim()}`
  }
  // An entry the kit lacks, found on the way (the step went on another way).
  if (current.missing) {
    note = note ? `${current.missing}; ${note}` : current.missing
    if (status === 'pass') status = 'missing'
  }
  if (status === 'pass' && current.skipped.length) note = `skipped: ${current.skipped.join('; ')}`
  let shot = current.shot
  if (record && !shot) {
    shot = `${id}.png`
    await page.waitForTimeout(450)
    await page.screenshot({ path: join(record, shot) }).catch(() => undefined)
  }
  current = null
  steps.push({ id, rule, title, status, ...(note ? { note } : {}), ...(record ? { shot } : {}) })
  console.log(`${status.toUpperCase()} ${which} ${id}${note ? ` - ${note}` : ''}`)
}

const until = async (test, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await test().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const visible = async (locator) => (await locator.count()) > 0 && (await locator.first().isVisible())
const boxOf = async (locator) => ((await visible(locator)) ? locator.first().boundingBox() : null)
const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
const threads = async () => (await page.evaluate(async () => window.devHost.connection().ai.run([{ command: 'comment.list', params: {} }], false))).completed[0]?.result?.threads ?? []
const threadOf = async (id) => (await threads()).find((t) => t.id === id) ?? null
const selectedKinds = async () => ((await details()).selectedObjects ?? []).map((object) => object.kind).sort()
const surface = kit.getByTestId('kit-canvas-surface')
/**
 * The drawing's view and the canvas's box once they agree. The box changes as soon as the page
 * lays out again (the comments panel opening or closing resizes the canvas), the engine's view one
 * `viewport.sync` later: a pair read in between maps a point to the wrong place. Read until two
 * reads a couple of frames apart are the same.
 */
const steadyView = async () => {
  let last = null
  for (let i = 0; i < 60; i += 1) {
    const now = { view: (await details()).view, box: await surface.boundingBox() }
    if (last && JSON.stringify(now) === JSON.stringify(last)) return now
    last = now
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
  }
  throw new Check(`the drawing's view does not settle: ${JSON.stringify(last)}`)
}
/** A point of the drawing (drawing units) in page pixels. */
const toScreen = async (x, y) => {
  const { view, box } = await steadyView()
  const perPixel = view.height / box.height
  return { x: box.x + box.width / 2 + (x - view.center[0]) / perPixel, y: box.y + box.height / 2 - (y - view.center[1]) / perPixel }
}
/** A box of the drawing (its lower-left and upper-right corners) in page pixels. */
const screenBox = async ([x0, y0], [x1, y1]) => {
  const a = await toScreen(x0, y1)
  const b = await toScreen(x1, y0)
  return { x: a.x, y: a.y, width: b.x - a.x, height: b.y - a.y }
}
/** The sample's circle: centre 235,130, radius 30; its extents' upper-right corner is where its pin goes. */
const CIRCLE = { center: [235, 130], radius: 30, corner: [265, 160] }
/** The circle's centre now, `[x, y]` (read for a check), or null when there is none. */
const circleCenter = async () => {
  const found = await page.evaluate(async () => (await window.devHost.connection().ai.run([{ command: 'object.query', params: { kind: 'circle' } }], false, { origin: 'system' })).completed[0]?.result?.entities ?? [])
  const center = found[0]?.geometry?.center
  return center ? [center.x, center.y] : null
}
const circleBox = () => screenBox([205, 100], [265, 160])
const near = (a, b, by = 3) => Math.abs(a - b) <= by
/** Whether a thread's `at` is the drawing point `[x, y]` (to a thousandth of a unit). */
const atPoint = (shown, [x, y]) => shown != null && near(shown.x, x, 1e-3) && near(shown.y, y, 1e-3)
const overlaps = (a, b) => a && b && a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
const inView = async (point) => {
  const area = await surface.boundingBox()
  return point && point.x > area.x && point.x < area.x + area.width && point.y > area.y && point.y < area.y + area.height
}
const panel = kit.getByTestId('cad-comments-panel')
const composer = kit.getByTestId('cad-comments-panel-composer-input')
const newThread = kit.getByTestId('cad-comments-panel-new-thread')
const marker = (thread) => kit.getByTestId(`cad-comment-marker-${thread}`)
const popover = (thread) => kit.getByTestId(`cad-comment-marker-${thread}-popover`)
const panelRow = (thread) => kit.locator(`[data-testid="cad-comments-panel-thread"][data-thread="${thread}"]`)
const pending = kit.getByTestId('cad-comment-pending')
const placeMode = kit.getByTestId('cad-comment-place')
const contextMenu = kit.getByTestId('cad-context-menu')
const contextComment = kit.getByTestId('cad-context-comment')
const commandLine = kit.getByTestId('cad-command-line')
/** Where a thread's pin points (its bottom-left corner), in page pixels; null without a pin. */
const pinAt = async (thread) => {
  const box = await boxOf(marker(thread))
  return box ? { x: box.x, y: box.y + box.height } : null
}
/**
 * Whether the thread has a pin: its own, or the one it shares with the other open threads at the
 * same place (an SDK that draws threads at one place as one pin with their number).
 */
const hasPin = async (thread) => {
  if (await visible(marker(thread))) return true
  const at = (await threadOf(thread))?.at
  for (const pin of await kit.locator('.cad-comment-pin').all()) {
    if (!(await pin.isVisible()) || !/^\d+$/.test(((await pin.textContent()) ?? '').trim())) continue
    const lead = await threadOf(await pin.getAttribute('data-thread'))
    if (lead && at && atPoint(lead.at, [at.x, at.y])) return true
  }
  return false
}
/** Whether the thread's pin is at the drawing point `[x, y]`. */
const pinOn = async (thread, [x, y]) => {
  const pin = await pinAt(thread)
  const spot = await toScreen(x, y)
  return pin != null && near(pin.x, spot.x, 4) && near(pin.y, spot.y, 4)
}
/** The label and the quote the new thread's field shows for its place. */
const fieldLabel = async () => {
  const label = newThread.locator('.kui-comment-anchor-label')
  return (await visible(label)) ? (await label.textContent())?.trim() : null
}
const fieldQuote = async () => {
  const quote = newThread.locator('.kui-comment-quote')
  return (await visible(quote)) ? (await quote.textContent())?.trim() : null
}
async function showPanel(shown) {
  if ((await visible(panel)) === shown) return
  const button = kit.getByTestId('cad-comments')
  if (!(await visible(button))) return
  await button.click()
  await until(async () => (await visible(panel)) === shown, 30)
}
/** Starts a thread from the panel's New. */
async function panelNew() {
  await showPanel(true)
  const start = (await kit.getByTestId('cad-comments-panel-new').count()) ? kit.getByTestId('cad-comments-panel-new') : kit.getByTestId('cad-comments-panel-empty-new')
  if (await visible(start)) await start.click()
}
/** Types a comment in the open field and sends it with Mod+Enter. */
async function send(text) {
  const focused = await composer.evaluate((node) => node === node.ownerDocument.activeElement).catch(() => false)
  if (!focused) await composer.click()
  await page.keyboard.type(text)
  await page.keyboard.press(`${mod}+Enter`)
}
/** Cancels an open comment field (Escape in it) and a place asked for. */
async function cancelField() {
  if (await visible(composer)) {
    const focused = await composer.evaluate((node) => node === node.ownerDocument.activeElement).catch(() => false)
    if (!focused) await composer.click()
    await page.keyboard.press('Escape')
  }
  if (await visible(placeMode)) await page.keyboard.press('Escape')
  await until(async () => !(await visible(composer)) && !(await visible(placeMode)), 20)
}
/** Opens the drawing's menu at a page point; answers its New Comment row, or null. */
async function contextRow(point) {
  await page.mouse.move(point.x, point.y)
  await page.mouse.down({ button: 'right' })
  await page.mouse.up({ button: 'right' })
  await contextMenu.first().waitFor({ timeout: 3000 }).catch(() => undefined)
  return (await visible(contextComment)) ? contextComment : null
}
async function closeMenu() {
  if (await visible(contextMenu)) await page.keyboard.press('Escape')
  await until(async () => !(await visible(contextMenu)), 10)
}
/** A point of the drawing where nothing is drawn (in the room, below the circle). */
const EMPTY = [185, 60]
/** Another such point, for the comment placed by a click (step 10). */
const EMPTY_CLICKED = [185, 30]
/** Escape twice on the drawing: no command, nothing selected. */
async function clearSelection() {
  const none = async () => ((await details()).selectedObjects ?? []).length === 0
  await focusDrawing()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  if (await until(none, 10)) return
  // A read-only drawing: a click where nothing is drawn selects nothing.
  const blank = await toScreen(...EMPTY)
  await page.mouse.click(blank.x, blank.y)
  await until(none, 20)
}
/** A point on the circle that is no grip (a right-click on a grip opens the grip's menu). */
const onCircle = () => toScreen(CIRCLE.center[0] + CIRCLE.radius * Math.SQRT1_2, CIRCLE.center[1] + CIRCLE.radius * Math.SQRT1_2)
/** Presses the circle's top: it alone is selected. */
async function pressCircle() {
  await clearSelection()
  const top = await toScreen(CIRCLE.center[0], CIRCLE.center[1] + CIRCLE.radius)
  if (!(await inView(top))) {
    // Out of view (an earlier step moved the view): a double middle click shows everything.
    const area = await surface.boundingBox()
    await page.mouse.click(area.x + area.width / 2, area.y + area.height / 2, { button: 'middle' })
    await page.mouse.click(area.x + area.width / 2, area.y + area.height / 2, { button: 'middle' })
    await page.waitForTimeout(500)
  }
  const spot = await toScreen(CIRCLE.center[0], CIRCLE.center[1] + CIRCLE.radius)
  await page.mouse.click(spot.x + 2, spot.y)
  check(await until(async () => (await selectedKinds()).join() === 'circle', 30), `pressing the circle does not select it (${(await selectedKinds()).join()})`)
  await page.waitForTimeout(200)
  return spot
}
/** Gives the keyboard to the drawing, as a click on the editor's empty top bar would. */
const focusDrawing = () => kit.locator('.kui-app').first().focus()
async function openDrawing(role) {
  const query = new URLSearchParams({ locale: 'en-US', open: '1', 'kdm-state': '1', ...(role ? { role } : {}) })
  if (page.url().startsWith(origin)) {
    await page.evaluate(async (search) => {
      history.replaceState(null, '', `${location.pathname}?${search}`)
      await window.devHost.reload()
    }, query.toString())
  } else {
    await page.goto(`${origin}/dev.html?${query}`)
  }
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  await until(async () => (await details()).entities > 0, 200)
  await surface.waitFor()
  // The person's kept view is put back after the first layout: wait until the view stays.
  let last = ''
  await until(async () => {
    await page.waitForTimeout(300)
    const now = JSON.stringify([(await details()).view, await surface.boundingBox()])
    const same = now === last
    last = now
    return same
  }, 30)
  await page.waitForTimeout(300)
}
/** Saves (Mod+S) and waits until the host holds it. */
async function save() {
  await focusDrawing()
  await page.keyboard.press(`${mod}+s`)
  await until(async () => page.evaluate(() => window.devHost.changes?.at?.(-1)?.dirty !== true), 50)
  await page.waitForTimeout(500)
}

let posted = null

try {
  await openDrawing(null)

  await step('1-select', ['H1'], 'Press the circle in the drawing', async () => {
    await pressCircle()
  })

  await step('2-start', ['H3', 'H4', 'H1'], "Right-click the selected circle and choose New Comment in the drawing's menu", async () => {
    const row = await contextRow(await onCircle())
    await snap('menu')
    let missing = null
    if (row) await row.click()
    else {
      missing = "the drawing's menu has no New Comment (the shortcut was used to go on)"
      await closeMenu()
      await focusDrawing()
      await page.keyboard.press(NEW_COMMENT_KEY)
      if (!(await until(async () => visible(composer), 20))) await panelNew()
    }
    // Without the menu's row the step is missing, whatever the rest shows.
    const rest = async () => {
    check(await until(async () => visible(composer), 30), 'no comment field opened')
    await snap('field', true)
    const label = await fieldLabel()
    check(/circle/i.test(label ?? ''), `the field does not name the circle (${JSON.stringify(label)})`)
    check(await until(async () => visible(pending), 20), 'the circle is not marked while the comment is written')
    const mark = await boxOf(pending)
    check(overlaps(mark, await circleBox()), `the mark is not on the circle: ${JSON.stringify({ mark, circle: await circleBox() })}`)
    }
    try {
      await rest()
    } catch (error) {
      if (missing && error instanceof Check) throw new Check(`${missing}; ${error.message}`, 'missing')
      throw error
    }
    if (missing) throw new Check(missing, 'missing')
  })

  await step('3-posted', ['H1', 'H5'], 'Type a sentence and send it, then close the panel', async () => {
    const before = new Set((await threads()).map((t) => t.id))
    if (!(await visible(composer))) {
      await pressCircle()
      await panelNew()
    }
    await send('Is this hole needed?')
    check(await until(async () => (await threads()).some((t) => !before.has(t.id))), 'the comment was not posted')
    posted = (await threads()).find((t) => !before.has(t.id))
    await showPanel(false)
    check(posted.anchor.ids?.length === 1 && posted.space === 'layout:model' && atPoint(posted.at, CIRCLE.corner), `the thread is not on the circle: ${JSON.stringify(posted)}`)
    check(await until(async () => pinOn(posted.id, CIRCLE.corner), 30), "no pin at the circle's upper-right corner")
    check(!(await visible(pending)), 'the place is still marked as pending after sending')
  })

  await step('4-mark-press', ['H6'], 'Press the pin', async () => {
    check(posted, 'no thread to press')
    await showPanel(false)
    check(await visible(marker(posted.id)), 'there is no pin to press', 'missing')
    await marker(posted.id).click()
    const beside = popover(posted.id)
    if (!(await until(async () => visible(beside), 20))) {
      const opened = await visible(panel)
      await snap('thread', true)
      throw new Check(opened ? 'the pin opens the panel, not the thread beside it' : 'pressing the pin shows nothing')
    }
    await snap('thread', true)
    const shown = await boxOf(beside)
    check(!overlaps(shown, await circleBox()), `the thread covers the circle it is about: ${JSON.stringify({ thread: shown, circle: await circleBox() })}`)
    check((await beside.textContent()).includes('Is this hole needed?'), 'the thread beside the pin has not its comment')
    // With the panel open, the thread pressed is the one selected there too.
    await page.keyboard.press('Escape')
    await until(async () => !(await visible(beside)), 20)
    await showPanel(true)
    await marker(posted.id).click()
    check(await until(async () => visible(beside), 20), 'with the panel open, pressing the pin shows no thread beside it')
    check(await until(async () => (await panelRow(posted.id).getAttribute('data-selected')) !== null, 20), 'with the panel open, the thread pressed is not selected there')
    await snap('with-panel')
    await page.keyboard.press('Escape')
    await until(async () => !(await visible(beside)), 20)
    await showPanel(false)
  })

  await step('5-panel-to-place', ['H7', 'H5'], 'Pan the drawing away from the circle and deselect, then select the thread in the panel with the mouse', async () => {
    check(posted, 'no thread to select')
    await showPanel(false)
    await clearSelection()
    // A trackpad's two-finger scroll pans the drawing until the circle's pin is out of view.
    const area = await surface.boundingBox()
    await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2)
    for (let i = 0; i < 30 && (await inView(await toScreen(...CIRCLE.corner))); i += 1) {
      await page.mouse.wheel(-120.5, -40.5)
      await page.waitForTimeout(60)
    }
    await page.waitForTimeout(400)
    check(!(await inView(await toScreen(...CIRCLE.corner))), 'the drawing could not be panned away from the circle')
    await snap('away')
    await showPanel(true)
    const row = panelRow(posted.id)
    check(await visible(row), 'the thread is not listed in the panel')
    await row.click()
    check(await until(async () => inView(await pinAt(posted.id)), 60), 'the pin is not in view after selecting the thread')
    await snap('back', true)
    check(await until(async () => (await marker(posted.id).first().getAttribute('data-selected')) !== null, 20), 'the pin is not drawn stronger')
  })

  await step('6-edit-follows', ['H8'], 'Move the circle by its centre grip, then delete it, then undo', async () => {
    check(posted, 'no thread to follow')
    await showPanel(false)
    await pressCircle()
    const from = await toScreen(...CIRCLE.center)
    const to = await toScreen(CIRCLE.center[0] + 40, CIRCLE.center[1])
    // The centre grip: a click makes it hot, the next click puts the circle there.
    await page.mouse.click(from.x, from.y)
    await page.waitForTimeout(300)
    await page.mouse.move(to.x, to.y, { steps: 6 })
    await page.mouse.click(to.x, to.y)
    // Where the click put it (a pixel's worth from 40 units on, as the browser rounds the click).
    let center = null
    check(await until(async () => {
      center = await circleCenter()
      return center && center[0] > CIRCLE.center[0] + 30
    }, 30), `the circle was not moved: ${JSON.stringify(center)}`)
    const corner = [center[0] + CIRCLE.radius, center[1] + CIRCLE.radius]
    check(await until(async () => atPoint((await threadOf(posted.id))?.at, corner), 30), `the thread does not follow the circle: ${JSON.stringify((await threadOf(posted.id))?.at)} != ${JSON.stringify(corner)}`)
    check(await until(async () => pinOn(posted.id, corner), 30), 'the pin does not follow the circle when it is moved')
    await snap('moved')
    // Deleted: the thread stays, marked as having lost its place.
    await focusDrawing()
    await page.keyboard.press('Escape')
    const moved = await toScreen(center[0], center[1] + CIRCLE.radius)
    await page.mouse.click(moved.x + 2, moved.y)
    check(await until(async () => (await selectedKinds()).join() === 'circle', 30), 'the moved circle could not be selected')
    await focusDrawing()
    await page.keyboard.press('Delete')
    check(await until(async () => (await threadOf(posted.id))?.orphaned === true), `with the circle deleted the thread is not orphaned: ${JSON.stringify(await threadOf(posted.id))}`)
    check(!(await visible(marker(posted.id))), 'a pin is still drawn for a deleted circle')
    await showPanel(true)
    check(await until(async () => visible(kit.locator(`[data-testid="cad-comments-panel-thread"][data-thread="${posted.id}"][data-orphaned]`)), 30), 'the panel does not show the thread as having lost its place')
    await snap('gone', true)
    await showPanel(false)
    await focusDrawing()
    await page.keyboard.press(`${mod}+z`)
    check(await until(async () => (await threadOf(posted.id))?.orphaned !== true), 'undo does not put the thread back on the circle')
    await page.keyboard.press(`${mod}+z`)
    check(await until(async () => atPoint((await threadOf(posted.id))?.at, CIRCLE.corner), 30), `undo does not move the circle back: ${JSON.stringify((await threadOf(posted.id))?.at)}`)
    check(await until(async () => pinOn(posted.id, CIRCLE.corner), 30), 'undo does not bring the pin back')
    await clearSelection()
  })

  // Saved now, for the next people to open.
  await save()
  const kept = (await threads()).map(({ id, anchor, resolved, orphaned, at }) => ({ id, anchor, resolved, orphaned: orphaned === true, at }))

  await step('7-commenter', ['H9', 'H3', 'H2'], "Reopen as a person who may only comment; press the circle, start a comment from the drawing's menu, send it", async () => {
    await openDrawing('commenter')
    const spot = await pressCircle()
    const row = await contextRow(spot)
    await snap('menu')
    if (row) await row.click()
    else {
      current.missing = "the drawing's menu has no New Comment for a person who may only comment (the panel's New was used to go on)"
      await closeMenu()
      await panelNew()
    }
    check(await until(async () => visible(composer), 30), 'no comment field opened')
    check(/circle/i.test((await fieldLabel()) ?? ''), `the field does not name the circle (${JSON.stringify(await fieldLabel())})`)
    check(await until(async () => visible(pending), 20), 'the circle is not marked while the comment is written')
    const before = (await threads()).length
    await send('A commenter asks for a larger hole.')
    check(await until(async () => (await threads()).length === before + 1), 'the comment was not posted')
    const mine = (await threads()).find((t) => t.comments[0]?.body === 'A commenter asks for a larger hole.')
    await showPanel(false)
    check(mine && mine.anchor.ids?.length === 1 && atPoint(mine.at, CIRCLE.corner), `the thread is not on the circle: ${JSON.stringify(mine)}`)
    check(mine.comments[0].author === 'dev-commenter', `the thread is not written as the commenter: ${mine.comments[0].author}`)
    check(await until(async () => hasPin(mine.id), 30), "the commenter's thread has no pin")
    await snap('posted', true)
    // With nothing selected, New Comment asks a commenter for a place too, and Escape cancels it.
    await clearSelection()
    await panelNew()
    check(await until(async () => visible(placeMode), 20), `New Comment with nothing selected does not ask a commenter for a place (selected: ${(await selectedKinds()).join() || 'nothing'}; field: ${JSON.stringify(await fieldLabel())})`)
    await page.keyboard.press('Escape')
    check(await until(async () => !(await visible(placeMode)) && !(await visible(composer)), 20), "Escape does not cancel a commenter's place")
    await showPanel(false)
  })

  await step('8-reopen', ['H5', 'H8'], 'Reopen the saved drawing as its editor', async () => {
    await openDrawing(null)
    const keptIds = new Set(kept.map((t) => t.id))
    const back = (await threads()).filter((t) => keptIds.has(t.id)).map(({ id, anchor, resolved, orphaned, at }) => ({ id, anchor, resolved, orphaned: orphaned === true, at }))
    check(JSON.stringify(back) === JSON.stringify(kept), `the threads differ after reopening: ${JSON.stringify(back)} != ${JSON.stringify(kept)}`)
    if (posted) check(await until(async () => pinOn(posted.id, CIRCLE.corner), 30), "the pin is not at the circle's corner after reopening")
    await snap('reopened', true)
  })

  await step('9-entries', ['H3', 'H1'], 'Start New Comment from the panel, the shortcut, the ribbon, the menus on objects and on empty space, two objects, and words of a text', async () => {
    const entries = []
    const opened = async () => until(async () => visible(composer), 20)
    // The panel's New.
    await showPanel(false)
    await pressCircle()
    await panelNew()
    entries.push(['the panel New', (await opened()) ? null : 'the panel has no New'])
    await cancelField()
    // The shortcut.
    await showPanel(false)
    await pressCircle()
    await focusDrawing()
    await page.keyboard.press(NEW_COMMENT_KEY)
    entries.push(['the shortcut', (await opened()) ? null : `${NEW_COMMENT_KEY} does not start a comment`])
    await cancelField()
    // The ribbon: View › Comments › New Comment.
    await showPanel(false)
    await pressCircle()
    await kit.getByTestId('ribbon-tab-View').click()
    await page.waitForTimeout(300)
    const ribbon = kit.getByTestId('cad-ribbon-comment-new')
    if (await visible(ribbon)) {
      await snap('ribbon')
      await ribbon.click()
      entries.push(['the ribbon', (await opened()) && /circle/i.test((await fieldLabel()) ?? '') ? null : 'the ribbon\'s New Comment does not start a comment on the circle'])
    } else entries.push(['the ribbon', 'the ribbon has no New Comment'])
    await cancelField()
    // The menu on the selected circle.
    await showPanel(false)
    await pressCircle()
    let row = await contextRow(await onCircle())
    await snap('menu', true)
    if (row) await row.click()
    entries.push(["the circle's menu", row && (await opened()) ? null : "the drawing's menu on the circle has no New Comment"])
    await closeMenu()
    await cancelField()
    // The menu on empty space, nothing selected: the point pressed.
    await showPanel(false)
    await clearSelection()
    const blank = await toScreen(...EMPTY)
    row = await contextRow(blank)
    await snap('menu-empty')
    let blankNote = row ? null : "the drawing's menu on empty space has no New Comment"
    if (row) {
      await row.click()
      if (!(await opened())) blankNote = 'the menu on empty space does not start a comment'
      else if (!(await until(async () => (await fieldLabel()) === 'A point in Model', 20))) blankNote = `the field does not say the comment is at a point of Model (${JSON.stringify(await fieldLabel())})`
      else {
        await send('Room for a cupboard here?')
        await until(async () => (await threads()).some((t) => t.comments[0]?.body === 'Room for a cupboard here?'), 30)
        const made = (await threads()).find((t) => t.comments[0]?.body === 'Room for a cupboard here?')
        const point = made?.anchor?.point
        const [px, py] = Array.isArray(point) ? point : [point?.x, point?.y]
        if (!made || !near(px, EMPTY[0], 2) || !near(py, EMPTY[1], 2)) blankNote = `the thread is not at the point pressed: ${JSON.stringify(made?.anchor)}`
      }
    }
    entries.push(['the menu on empty space', blankNote])
    await closeMenu()
    await cancelField()
    // Two objects selected: the thread is on both.
    await showPanel(false)
    await pressCircle()
    const word = await toScreen(66, 184)
    await page.mouse.click(word.x, word.y, { modifiers: ['Shift'] })
    let twoNote = null
    if (!(await until(async () => (await selectedKinds()).join() === 'circle,text', 20))) twoNote = `Shift+click does not add the text to the selection (${(await selectedKinds()).join()})`
    else {
      await focusDrawing()
      await page.keyboard.press(NEW_COMMENT_KEY)
      if (!(await opened())) twoNote = 'New Comment on two objects does not start a comment'
      else {
        await send('Both of these.')
        await until(async () => (await threads()).some((t) => t.comments[0]?.body === 'Both of these.'), 30)
        const made = (await threads()).find((t) => t.comments[0]?.body === 'Both of these.')
        if (made?.anchor?.ids?.length !== 2) twoNote = `the thread is not on both objects: ${JSON.stringify(made?.anchor)}`
      }
    }
    entries.push(['two objects', twoNote])
    await cancelField()
    // Words of a text: the in-place box, "room" selected, its comment button.
    await showPanel(false)
    await clearSelection()
    await page.mouse.dblclick(word.x, word.y)
    const box = kit.getByTestId('cad-in-place')
    let textNote = null
    if (!(await until(async () => visible(box), 20))) textNote = 'a double-click does not open the text in place'
    else {
      // The box opens with its text selected: the right arrow goes to its end, then four letters back.
      await page.keyboard.press('ArrowRight')
      for (let i = 0; i < 4; i += 1) await page.keyboard.press('Shift+ArrowLeft')
      const button = kit.getByTestId('cad-in-place-comment')
      if (!(await until(async () => visible(button), 10))) {
        await snap('text-words')
        textNote = "the text's box has no comment button for the words selected"
        await page.keyboard.press('Escape')
      } else {
        await snap('text-words')
        await button.click()
        if (!(await opened())) textNote = "the text's comment button does not start a comment"
        else {
          await snap('text-field')
          const quote = await fieldQuote()
          if (quote !== 'room') textNote = `the field does not quote the words selected (${JSON.stringify(quote)})`
          else {
            await send('Living room or lounge?')
            await until(async () => (await threads()).some((t) => t.comments[0]?.body === 'Living room or lounge?'), 30)
            const made = (await threads()).find((t) => t.comments[0]?.body === 'Living room or lounge?')
            if (made?.anchor?.ids?.length !== 1 || made.anchor.quote !== 'room') textNote = `the thread is not on the text with its quote: ${JSON.stringify(made?.anchor)}`
          }
        }
      }
    }
    entries.push(["words of a text (the selection's button)", textNote])
    await cancelField()
    await clearSelection()
    await showPanel(false)
    for (const [name, why] of entries) console.log(`  ${why ? 'FAIL' : 'PASS'} ${which} 9-entries ${name}${why ? ` - ${why}` : ''}`)
    const failed = entries.filter(([, why]) => why)
    check(!failed.length, failed.map(([, why]) => why).join('; '))
  })

  await step('10-nothing', ['H2', 'H4', 'H5', 'H7'], 'With nothing selected, New Comment, Escape; again, then click a place and send; resolve it', async () => {
    await showPanel(false)
    await clearSelection()
    const before = (await threads()).length
    await panelNew()
    const armed = await until(async () => visible(placeMode), 20)
    await snap('place')
    if (!armed) {
      if (await visible(composer)) {
        await send('Nothing was selected.')
        await until(async () => (await threads()).length > before, 20)
        const made = (await threads()).at(-1)
        throw new Check(`New Comment with nothing selected does not ask for a place: the thread went to ${JSON.stringify(made?.anchor ?? null)}`)
      }
      throw new Check('New Comment with nothing selected does nothing')
    }
    // The field opens at once without a place (plan 5.2 D5, D10): it says to click the drawing,
    // and nothing sends it until a place is chosen.
    check(await until(async () => visible(composer), 20), 'New Comment with nothing selected opens no field')
    check(await until(async () => (await fieldLabel()) === 'Click the drawing to place the comment', 20), `the field does not say to click the drawing (${JSON.stringify(await fieldLabel())})`)
    await composer.click()
    await page.keyboard.type('Nowhere yet.')
    check(await kit.getByTestId('cad-comments-panel-composer-send').isDisabled(), 'Send is enabled before a place is chosen')
    await page.keyboard.press(`${mod}+Enter`)
    await page.waitForTimeout(300)
    check((await threads()).length === before, 'a thread was sent before a place was chosen')
    await page.keyboard.press('Escape')
    check(await until(async () => !(await visible(placeMode)), 20), 'Escape does not cancel clicking a place')
    check(!(await visible(composer)), 'Escape leaves the comment field open')
    check((await threads()).length === before, 'Escape left a thread')
    // Again, and a click on the drawing places it there.
    await showPanel(false)
    await focusDrawing()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(placeMode), 20), 'New Comment does not ask for a place again')
    // The field opens with the panel, which narrows the canvas: the point is found after that.
    check(await until(async () => visible(composer), 20), 'New Comment with nothing selected opens no field again')
    const spot = await toScreen(...EMPTY_CLICKED)
    await page.mouse.click(spot.x, spot.y)
    check(await until(async () => (await fieldLabel()) === 'A point in Model', 30), `clicking the drawing does not put the comment there (${JSON.stringify(await fieldLabel())})`)
    check(!(await visible(placeMode)), 'the place is still asked for after the click')
    check(await until(async () => visible(pending), 20), 'the point is not marked while the comment is written')
    const mark = await boxOf(pending)
    check(mark && near(mark.x + mark.width / 2, spot.x, 4) && near(mark.y + mark.height / 2, spot.y, 4), `the mark is not at the point clicked: ${JSON.stringify({ mark, spot })}`)
    await snap('pending')
    await send('A door here?')
    check(await until(async () => (await threads()).length === before + 1), 'the comment was not posted')
    const pointed = (await threads()).at(-1)
    const point = pointed.anchor.point
    const [px, py] = Array.isArray(point) ? point : [point?.x, point?.y]
    check(!pointed.anchor.ids?.length && near(px, EMPTY_CLICKED[0], 2) && near(py, EMPTY_CLICKED[1], 2), `the thread is not at the point clicked: ${JSON.stringify(pointed.anchor)}`)
    check(await until(async () => pinOn(pointed.id, EMPTY_CLICKED), 30), 'no pin at the point clicked')
    await showPanel(false)
    await snap('posted', true)
    // Resolved: no pin, unless it is the thread selected in the panel.
    await showPanel(true)
    await panelRow(pointed.id).click()
    await panelRow(pointed.id).getByTestId('cad-comments-panel-thread-resolve').click()
    check(await until(async () => (await threadOf(pointed.id))?.resolved === true), 'the thread was not resolved')
    if (posted) await panelRow(posted.id).click()
    check(await until(async () => !(await visible(marker(pointed.id))), 20), 'a resolved thread keeps its pin')
    await panelRow(pointed.id).click()
    check(await until(async () => visible(marker(pointed.id)), 20), 'a resolved thread selected in the panel shows no pin')
    await snap('resolved-selected')
    await showPanel(false)
  })

  await step('11-keyboard', ['H10'], 'After sending, and after Escape in the field, the next key goes to the drawing', async () => {
    await showPanel(false)
    await pressCircle()
    await focusDrawing()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(composer), 20), 'no comment field opened')
    await send('Check the keyboard.')
    await page.waitForTimeout(400)
    const where = () =>
      kit.locator('body').evaluate(() => {
        const now = document.activeElement
        if (!now || now === document.body) return 'none'
        return now.closest('[data-testid="cad-comments-panel"]') ? 'panel' : (now.getAttribute('data-testid') ?? now.className ?? now.tagName)
      })
    // L typed reaches the drawing: the command line takes it.
    await page.keyboard.press('KeyL')
    if (!(await until(async () => (await commandLine.inputValue()) === 'l', 15))) throw new Check(`after sending, L does not reach the drawing (the keyboard is in ${await where()})`)
    await page.keyboard.press('Escape')
    await commandLine.fill('')
    await pressCircle()
    await focusDrawing()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(composer), 20), 'no comment field opened the second time')
    await page.keyboard.press('Escape')
    await page.waitForTimeout(300)
    check(!(await visible(composer)), 'Escape does not close the comment field')
    await page.keyboard.press('KeyL')
    if (!(await until(async () => (await commandLine.inputValue()) === 'l', 15))) throw new Check(`after Escape, L does not reach the drawing (the keyboard is in ${await where()})`)
    await page.keyboard.press('Escape')
    await commandLine.fill('')
  })

  await step('12-viewer', ['H9', 'H5', 'H6'], 'Reopen as a person who may only view: see the pins, open a thread, no New', async () => {
    await save()
    await openDrawing('viewer')
    const first = (await threads()).find((t) => !t.orphaned && !t.resolved && atPoint(t.at, CIRCLE.corner))
    check(first, 'no thread to open')
    check(await until(async () => visible(marker(first.id)), 30), 'a viewer sees no pins')
    await marker(first.id).click()
    check(await until(async () => (await visible(popover(first.id))) || (await visible(panel)), 20), 'pressing a pin shows no thread')
    await snap('thread', true)
    check(await visible(popover(first.id)), 'the pin opens the panel, not the thread beside it')
    await page.keyboard.press('Escape')
    await showPanel(true)
    check(!(await visible(kit.getByTestId('cad-comments-panel-new'))) && !(await visible(kit.getByTestId('cad-comments-panel-empty-new'))), 'a viewer has New in the panel')
    await showPanel(false)
    const spot = await pressCircle()
    const row = await contextRow(spot)
    check(!row, "a viewer's menu has New Comment")
    await closeMenu()
    await focusDrawing()
    await page.keyboard.press(NEW_COMMENT_KEY)
    await page.waitForTimeout(500)
    check(!(await visible(composer)) && !(await visible(placeMode)), 'the shortcut starts a comment for a viewer')
  })
} catch (error) {
  console.log(`FAIL ${which} setup - ${error?.stack ?? error}`)
  steps.push({ id: 'setup', rule: [], title: 'Open the sample drawing', status: 'fail', note: String(error?.message ?? error).split('\n')[0] })
} finally {
  await browser.close()
  await server.close()
}
if (record) writeFileSync(join(record, 'result.json'), `${JSON.stringify({ kit: 'cad', browser: which, commit, steps, ...(errors.length ? { errors } : {}) }, null, 2)}\n`)
if (errors.length) console.log(`FAIL ${which} page errors - ${errors.join('; ')}`)
const failed = steps.filter((s) => s.status !== 'pass')
console.log(`${which}: comments by hand ${failed.length || errors.length ? `${failed.length} steps not passing` : 'passed'}`)
process.exit(!record && (failed.length || errors.length) ? 1 : 0)
