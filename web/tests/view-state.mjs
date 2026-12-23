// The person's view of a drawing (feature cad.editor.view-state, K7), through the development
// host: node tests/view-state.mjs [chromium|webkit]. The space shown and the camera are kept by the
// host once the view rests, never in the file; opened again, the view comes back. Needs the engine
// built into public/ (pnpm engine).
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } })
page.setDefaultTimeout(15000)
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
let failures = 0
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
const ready = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
const view = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details.view
const kept = () => page.evaluate(() => window.devHost.history.viewState('Sample.dxf')?.state ?? null)
const near = (a, b, by) => Math.abs(a - b) <= by
try {
  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?locale=en-US&view-state=1`)
  await ready()
  await until(async () => (await kept()) !== null)
  const fileBefore = await page.evaluate(() => window.devHost.files.get('Sample.dxf').version)
  // Zoom in with the wheel over the drawing and wait for the view to rest.
  const box = await kit.getByTestId('cad-canvas-region').boundingBox()
  await page.mouse.move(box.x + box.width * 0.4, box.y + box.height * 0.4)
  await page.mouse.wheel(0, -300)
  await page.waitForTimeout(300)
  const left = await view()
  step('the host keeps the space and the camera once the view rests', await until(async () => {
    const state = await kept()
    return state?.v === 1 && state.page === 'Model' && state.camera?.zoom > 0.6
  }, 60), JSON.stringify(await kept()))
  const zoomKept = (await kept())?.camera?.zoom ?? 0
  step('the file is not changed by the view', (await page.evaluate(() => window.devHost.files.get('Sample.dxf').version)) === fileBefore)
  await page.evaluate(() => window.devHost.reload())
  await ready()
  step('opened again with the view they left', await until(async () => {
    const now = await view()
    return near(now.height, left.height, left.height * 0.01) && near(now.center[0], left.center[0], left.height * 0.01) && near(now.center[1], left.center[1], left.height * 0.01)
  }, 100), JSON.stringify({ now: await view(), was: left }))
  // On a busy machine the canvas can draw before it learns its size: the view is restored after the
  // canvas is placed, not before, where fitting the drawing would overwrite it.
  await page.addInitScript(() => {
    const Real = window.ResizeObserver
    window.ResizeObserver = class extends Real {
      constructor(callback) {
        let waiting = true
        super((entries, observer) => {
          if (!waiting || !entries.some((entry) => entry.target.tagName === 'CANVAS')) return callback(entries, observer)
          setTimeout(() => {
            waiting = false
            callback(entries, observer)
            window.sizedLate = true
          }, 600)
        })
      }
    }
  })
  await page.evaluate(() => window.devHost.reload())
  await ready()
  step('the canvas learned its size late', await until(() => kit.locator('body').evaluate(() => window.sizedLate === true)))
  await page.waitForTimeout(1500)
  step('opened again so, with the view they left', await until(async () => near((await view()).height, left.height, left.height * 0.01), 30), JSON.stringify({ now: await view(), was: left }))
  step('and the host still keeps it', near((await kept())?.camera?.zoom ?? 0, zoomKept, zoomKept * 0.01), JSON.stringify(await kept()))
  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  failures += 1
  console.log(`FAIL ${which} ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
