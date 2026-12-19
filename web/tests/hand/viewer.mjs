// A customer's read-only drawing, through the development host's Kit UI connection.
import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const [which = 'chromium', only] = process.argv.slice(2)
const server = await createServer({ configFile: new URL('../../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await ({ chromium, webkit }[which]).launch()
try {
  const page = await browser.newPage({ viewport: { width: 1600, height: 1000 } })
  page.setDefaultTimeout(10000)
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.addInitScript(() => {
    window.writes = []
    window.copies = []
    const post = MessagePort.prototype.postMessage
    MessagePort.prototype.postMessage = function (msg, ...args) {
      if (['host/write', 'host/kdmStateWrite', 'files/create', 'files/write', 'host/notify'].includes(msg?.method) ||
          (msg?.method === 'document/changed' && msg.params.dirty)) window.writes.push(msg.method)
      return post.call(this, msg, ...args)
    }
    // CAD copies entities to the engine clipboard. Observe the real command's receipt.
    const send = Worker.prototype.postMessage
    Worker.prototype.postMessage = function (msg, ...args) {
      if (msg?.request?.command === 'edit.copy') {
        const receive = ({ data }) => {
          if (data.id !== msg.id) return
          this.removeEventListener('message', receive)
          window.copies.push(JSON.parse(data.value.result).copied)
        }
        this.addEventListener('message', receive)
      }
      return send.call(this, msg, ...args)
    }
  })
  const kit = page.frameLocator('#kit')
  const id = name => kit.getByTestId('cad-' + name)
  const surface = kit.getByTestId('kit-canvas-surface')
  const inspect = () => page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))
  const run = (command, params = {}) => page.evaluate(async step =>
    (await window.devHost.connection().ai.run([step], false, { origin: 'system' })).completed[0].result, { command, params })
  const drawing = () => run('object.query', { layout: 'Model' })
  const press = key => kit.locator('.kui-app').press(key)
  const absent = async locator => assert.equal(await locator.count(), 0, String(locator))
  const until = async (check, message) => {
    for (let i = 0; i < 100; i++) {
      if (await check()) return
      await page.waitForTimeout(50)
    }
    assert.fail(message)
  }
  const clickAt = async (x, y, options) => {
    const { view } = (await inspect()).details
    const box = await surface.boundingBox()
    const scale = box.height / view.height
    await page.mouse.click(box.x + box.width / 2 + (x - view.center[0]) * scale,
      box.y + box.height / 2 - (y - view.center[1]) * scale, options)
  }
  const menu = id('context-menu')
  const rightClick = async (modifiers = []) => {
    await surface.click({ position: { x: 40, y: 40 }, button: 'right', modifiers })
    await menu.waitFor()
  }
  let mod
  const scenarios = {
    async controls() {
      await id('layout-Layout1').click()
      await until(async () => (await inspect()).details.space === 'Layout1', 'layout navigation')
      await id('layout-Layout1').dblclick()
      await id('layout-Layout1').click({ button: 'right' })
      for (const name of ['layout-menu', 'layout-new', 'layout-rename', 'new-layer', 'layer-Walls-on', 'mode-osnap', 'mode-snap', 'mode-ortho', 'mode-polar', 'mode-otrack', 'mode-dynamicInput', 'status-settings']) await absent(id(name))
      assert.equal(await id('command-line').isVisible(), false)
      assert.equal(await id('history-toggle').isVisible(), false)
      await absent(kit.locator('[data-testid=cad-layers] input, [data-testid=cad-layers] select, [data-testid=cad-layers] textarea'))
      await absent(kit.locator('[data-kit-ui-id^="command:viewport."], [data-kit-ui-id="tab:home"], [data-testid^="cad-tool-"]'))
      await id('layout-Model').click()
      for (const key of ['grid', 'lwdisplay', 'transparency']) {
        const before = (await inspect()).details.drafting[key]
        await id('mode-' + key).click()
        await until(async () => (await inspect()).details.drafting[key] !== before, 'display ' + key)
      }
      await press('F2')
      assert.equal(await id('command-line').isVisible(), false)
      await press(mod + '+Shift+P')
      await id('palette-field').fill('Drafting Settings')
      await id('palette-empty').waitFor()
      await id('palette-field').fill('Zoom In')
      await id('palette-rows').locator('[data-command="view.zoomIn"]').waitFor()
      await page.keyboard.press('Escape')
    },
    async gestures() {
      await page.evaluate(() => window.devHost.configure({ hide: ['tab:*'] }))
      await rightClick()
      await absent(menu.getByRole('menuitem', { name: 'Copy', exact: true }))
      await id('context-edit.selectAll').click()
      await until(async () => (await inspect()).details.selection === 7, 'Select All')
      await rightClick(['Shift'])
      const labels = await menu.getByRole('menuitem').allTextContents()
      assert(labels.some(text => text.includes('Copy')))
      assert(labels.every(text => /^(Copy|Select All|Deselect All|Select Similar|Properties|Pan|Zoom|Distance)/.test(text.trim())), labels)
      await menu.getByRole('menuitem', { name: /^Copy\b/ }).click()
      await press(mod + '+c')
      const frame = await (await page.locator('#kit').elementHandle()).contentFrame()
      await frame.waitForFunction(() => window.copies.length === 2)
      assert.deepEqual(await frame.evaluate(() => window.copies), [7, 7])
      await clickAt(265, 130) // Right quadrant of the sample circle.
      await until(async () => (await inspect()).details.selectedObjects[0]?.radius === 30, 'click to inspect')
      assert.match(await id('property-row-radius').innerText(), /30/)
      await absent(id('property-row-radius').locator('input,select,button'))
      await clickAt(63, 181, { clickCount: 2 }) // Living room label
      await until(async () => (await inspect()).details.selectedObjects[0]?.kind === 'text', 'double-click on text')
      await absent(kit.locator('.cad-in-place, [contenteditable=true], .kui-dialog-backdrop'))
      const before = (await inspect()).details.view
      const box = await surface.boundingBox()
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
      await page.mouse.down()
      await page.mouse.move(box.x + box.width / 2 + 60, box.y + box.height / 2 + 40, { steps: 8 })
      await page.mouse.up()
      await until(async () => (await inspect()).details.view.center[0] !== before.center[0], 'drag pans')
      await page.mouse.wheel(0, -100)
      await until(async () => (await inspect()).details.view.height < before.height, 'wheel zooms')
      await press(mod + '+a')
      await until(async () => (await inspect()).details.selection === 7, 'keyboard Select All')
      for (const key of [mod + '+x', mod + '+v', 'Delete', 'Backspace', 'F8', 'F12', 'Enter', mod + '+s']) await press(key)
      const data = await surface.evaluateHandle(() => {
        const data = new DataTransfer()
        data.setData('text/plain', 'line 0,0 5,5')
        data.items.add(new File(['drawing'], 'Other.dxf'))
        return data
      })
      for (const type of ['cut', 'paste']) await surface.dispatchEvent(type, { clipboardData: data })
      await surface.dispatchEvent('drop', { dataTransfer: data })
      const after = (await inspect()).details
      assert.equal(after.selection, 7)
      assert.equal(after.running, null)
      assert.equal(after.drafting.commandLine.prompt.grip ?? null, null)
      await absent(kit.locator('.cad-in-place, [contenteditable=true], .kui-dialog-backdrop'))
      assert.deepEqual(await frame.evaluate(() => window.copies), [7, 7], 'cut did not copy')
    },
    async commands() {
      const catalogue = await page.evaluate(() => window.devHost.connection().ai.commands(''))
      assert(catalogue.some(cmd => cmd.id === 'line.add'), 'full engine catalogue')
      assert(catalogue.filter(cmd => cmd.mutates).every(cmd => cmd.enabled === false))
      const properties = await page.evaluate(async () =>
        (await window.devHost.connection().ai.run([{ command: 'file.properties', params: {} }], false)).completed[0].result)
      assert.equal(typeof properties.settings.pointSize, 'number')
      const { entities } = await drawing()
      assert(entities.some(entity => entity.geometry.value === 'Living room'))
      assert.equal((await run('measure.distance', { p1: [0, 0], p2: [3, 4] })).distance, 5)
      const refusals = await page.evaluate(async () => {
        const conn = window.devHost.connection()
        const steps = [{ command: 'line.add', params: { p1: [0, 0], p2: [3, 4] } }]
        const calls = [
          () => conn.ai.run(steps, true), () => conn.ai.run(steps, false, { draft: true }),
          () => conn.ai.run([{ command: 'command.runLine', params: { text: 'line' } }], false),
          () => conn.ai.run([{ command: 'edit.undoStep', params: {} }], false),
          () => conn.ai.run([{ command: 'file.properties', params: { set: { title: 'changed' } } }], false),
          () => conn.ai.run([{ command: 'file.properties', params: { set: { pointSize: 2 } } }], false),
          () => conn.model.batch({ ops: [{ op: 'delete', target: '104' }] }), () => conn.save(),
        ]
        return Promise.all(calls.map(async call => {
          try { await call(); return 'allowed' } catch (e) { return e.data?.reason ?? e.data?.code }
        }))
      })
      assert.deepEqual(refusals, Array(refusals.length).fill('read-only'))
    },
  }
  if (only) assert(Object.hasOwn(scenarios, only), 'unknown viewer scenario ' + only)
  for (const [name, scenario] of Object.entries(scenarios)) {
    if (only && only !== name) continue
    await page.goto('http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?role=viewer&kdm-state=1&modes=classic&locale=en-US')
    await page.waitForFunction(() => document.querySelector('#status')?.textContent.includes(' open in '), null, { timeout: 60000 })
    await surface.waitFor()
    await id('status-zoom-extents').waitFor()
    const frame = await (await page.locator('#kit').elementHandle()).contentFrame()
    mod = await frame.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform) ? 'Meta' : 'Control')
    await absent(kit.locator('[role=dialog], .kui-toast, [role=alert]'))
    const initial = await inspect()
    assert.equal(initial.dirty, false)
    const content = await drawing()
    await scenario()
    assert.deepEqual(await drawing(), content)
    const final = await inspect()
    assert.equal(final.revision, initial.revision)
    assert.equal(final.dirty, false)
    assert.deepEqual(await frame.evaluate(() => window.writes), [], 'open and interactions sent no writes, dirty state or notices to the host')
    console.log('PASS', which, 'viewer', name)
  }
  assert.deepEqual(errors, [])
} finally {
  await browser.close()
  await server.close()
}
