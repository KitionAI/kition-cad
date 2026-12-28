// KitCommon 1.0 in the editor, on the sample drawing: kition-base's shared editor test (the export
// button, Mod+Shift+E and the export dialog, the File menu's order, the palette, Mod+F and the find
// bar, the status bar's zoom control), then what the shared parts do with this kit's commands:
// the find bar finds the drawing's text, File ▸ Properties… shows its facts, and Export writes a
// PDF of the space chosen. node tests/common.mjs [chromium|webkit]; prints PASS or FAIL per step,
// exits 1 on any FAIL.
import { readFileSync } from 'node:fs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { checkCommonEditor } from '@kition/base/dev-host/common-smoke'

const which = process.argv[2] ?? 'chromium'
const manifest = JSON.parse(readFileSync(new URL('../../kit.json', import.meta.url), 'utf8'))
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${which} ${name}${detail ? ` - ${detail}` : ''}`)
}
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  const kit = page.frameLocator('#kit')
  const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
  const until = async (check, tries = 100) => {
    for (let i = 0; i < tries; i += 1) {
      if (await check().catch(() => false)) return true
      await page.waitForTimeout(100)
    }
    return false
  }
  await page.goto(`${origin}/dev.html?modes=menus&locale=en-US`)
  await page.waitForFunction(() => window.devHost?.connection(), null, { timeout: 60_000 })
  step('the sample drawing opens', await until(async () => (await details()).entities === 7))
  await page.waitForTimeout(500)

  // 1. The shared editor test (KitCommon 1.0, section 9, item 3).
  const frame = await (await page.waitForSelector('#kit')).contentFrame()
  for (const result of await checkCommonEditor(frame, { exports: manifest.exports.length, find: true, zoom: true })) step(`common ${result.step}`, result.ok, result.detail)
  const mod = (await frame.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'

  // 2. Find (CM-S7): the bar runs `edit.find`; the text's object is found and selected.
  await kit.locator('.kui-app').first().focus()
  await kit.locator('.kui-app').first().press(`${mod}+KeyF`)
  const field = kit.getByTestId('cad-find-bar-input')
  step('Mod+F opens the find bar', await until(async () => (await field.count()) === 1))
  await field.fill('living')
  step('typing finds the drawing\'s text and selects its object', await until(async () => (await details()).selection === 1), JSON.stringify((await details()).selection))
  await kit.locator('[data-testid=cad-find-bar-close]').first().click()
  step('its close button closes the find bar', await until(async () => (await kit.locator('[data-testid=cad-find-bar]').count()) === 0))

  // 3. File ▸ Properties… (CM-S10): the facts `file.properties` answers.
  await kit.locator('[data-kit-ui-id="menu:File"]').first().click()
  await kit.locator('.kui-popover [role=menuitem]', { hasText: 'Properties…' }).first().click()
  const properties = kit.getByTestId('cad-properties')
  step('Properties… opens the properties dialog', await until(async () => (await properties.count()) === 1))
  step('it shows the drawing\'s facts', /Objects/.test(await properties.innerText()) && /\b7\b/.test(await properties.innerText()), (await properties.innerText()).slice(0, 200))
  await page.keyboard.press('Escape')
  step('Escape closes it', await until(async () => (await properties.count()) === 0))

  // 4. Export (CM-F7, CM-F12): the dialog's Export writes the PDF beside the drawing.
  const before = await page.evaluate(() => [...window.devHost.files.keys()])
  await kit.locator('.kui-app').first().press(`${mod}+Shift+KeyE`)
  const dialog = kit.getByTestId('cad-export-dialog')
  step('Mod+Shift+E opens the export dialog', await until(async () => (await dialog.count()) === 1))
  const plotScale = kit.getByTestId('cad-export-dialog-field-plotScale-input')
  await plotScale.fill('3')
  await plotScale.press('Tab')
  step('the PDF plot scale accepts an override', Number(await plotScale.inputValue()) === 3)
  await plotScale.fill('')
  await plotScale.press('Tab')
  step('clearing the override returns plot scale to the page setup', (await plotScale.inputValue()) === '')
  await kit.getByTestId('cad-export-dialog-export').click()
  step('Export closes the dialog', await until(async () => (await dialog.count()) === 0, 200))
  const written = await page.evaluate((known) => [...window.devHost.files.keys()].filter((name) => !known.includes(name)), before)
  step('and writes one file beside the drawing', written.length === 1 && /\.(pdf|svg|png)$/.test(written[0]), JSON.stringify(written))

  // The layout supplies a suggested stem. A typed stem survives a format change, and SVG
  // rejects PDF plot parameters, so a successful write also checks which fields were submitted.
  await kit.locator('.kui-app').first().press(`${mod}+Shift+KeyE`)
  await kit.getByTestId('cad-export-dialog-scope-Layout1').click()
  const fileName = kit.getByTestId('cad-export-dialog-file-name')
  step('the layout suggests its own file name', (await fileName.inputValue()) === 'Sample Layout1')
  await plotScale.fill('3')
  await plotScale.press('Tab')
  await fileName.fill('Floor plan.v2')
  await kit.getByTestId('cad-export-dialog-format-svg').click()
  step('SVG keeps the typed stem and hides the PDF plot scale', (await fileName.inputValue()) === 'Floor plan.v2' && (await plotScale.count()) === 0)
  const requestsBefore = await page.evaluate(() => window.devHost.exportNames.length)
  await kit.getByTestId('cad-export-dialog-export').click()
  step('the layout exports as SVG', await until(async () => (await dialog.count()) === 0, 200))
  const requests = await page.evaluate((start) => window.devHost.exportNames.slice(start), requestsBefore)
  step('the host receives the typed stem with the SVG extension', requests.length === 1 && requests[0] === 'Floor plan.v2.svg', JSON.stringify(requests))

  // 5. Keys that tests/focus.mjs held besides Focus itself (the mode is gone): a letter typed on
  //    the editor starts a command-line entry.
  await kit.locator('.kui-app').first().focus()
  await page.keyboard.press('l')
  const line = kit.getByTestId('cad-command-line')
  step('a letter typed on the editor goes to the command line', await until(async () => (await line.inputValue()) === 'l'), await line.inputValue())
  // The canvas can take the keyboard back while a command is still being typed.
  await kit.locator('.kui-app').first().focus()
  await page.keyboard.type('ine')
  step('canvas typing continues the same command after focus returns', (await line.inputValue()) === 'line', await line.inputValue())
  await line.press('Escape')
  await line.fill('line')
  await line.press('Enter')
  step('the line command starts', await until(async () => (await details()).running === 'line.add'))
  await kit.locator('.kui-app').first().press('Escape')
  step('Escape cancels the running command', await until(async () => (await details()).running == null))
  await line.fill('selectall')
  await line.press('Enter')
  step('all seven objects are selected', await until(async () => (await details()).selection === 7))
  await kit.locator('.kui-app').first().press('Escape')
  step('Escape clears the selection', await until(async () => (await details()).selection === 0))
  step('no page errors', errors.length === 0, errors.slice(0, 2).join(' | '))
} finally {
  await browser.close()
  await server.close()
}
if (failures) process.exit(1)
