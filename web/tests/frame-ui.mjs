// The editor's frame, menus and canvas chrome as the frame redesign asks (C-UI1..8), through the
// development host at 1280 px: the top bar's save state, Ask Agent and More, without Export, Undo
// or Redo; every command of every menu tab (Menus) and ribbon tab (Classic) draws an icon, no two of
// a tab the same; Undo and Redo drawn once; the File menu's rows and its Drawing Utilities submenu
// with their icons in every language; the drawing's and the layout tabs' right-click menus with
// icons; no English left in the Chinese menus; a layer's linetype shown whole; Classic keeping its
// ribbon on every tab; the drawing taking the keyboard without a focus ring; an edit that saves itself.
// node tests/frame-ui.mjs [chromium|webkit]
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
const until = async (check, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const kit = page.frameLocator('#kit')
const editorFrame = () => page.frames().find((frame) => frame !== page.mainFrame())
const MENU_TABS = ['home', 'Edit', 'Insert', 'Format', 'Tools', 'Draw', 'Dimension', 'Modify', 'View']
/** Words a Chinese menu may keep: format and unit names. */
const NAMES = /^(PDF|SVG|PNG|DXF|DWG|UCS|ISO|ANSI|Standard)$/
/** The drawn icon of a button or menu row: its first svg's markup. */
const iconOf = (locator) => locator.evaluate((element) => element.querySelector('svg')?.innerHTML ?? '')
/** The command buttons of the open ribbon (Classic) or menu tab's panel (Menus): label and icon. */
const commandButtons = (scope) => scope.locator('button[data-kit-ui-id^="command:"], button[data-kit-ui-id^="tool:"], button[data-testid^="kui-ribbon-collapsed-"]').evaluateAll((buttons) => buttons.filter((button) => button.offsetParent != null).map((button) => ({
  id: button.getAttribute('data-kit-ui-id') ?? button.getAttribute('data-testid'),
  label: (button.getAttribute('aria-label') || button.textContent || '').trim(),
  // A turned icon (a vertical dimension) differs by its style.
  icon: button.querySelector('svg') ? `${button.querySelector('svg').getAttribute('style') ?? ''}${button.querySelector('svg').innerHTML}` : '',
})))
const closeMenus = async () => {
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await page.waitForTimeout(150)
}
const open = async (locale, modes) => {
  await page.goto(`${origin}/dev.html?locale=${locale}&modes=${modes}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await kit.getByTestId('cad-canvas-region').waitFor()
  await page.waitForTimeout(800)
}
/** The rows of a right-click menu with no icon. */
const bareRows = (menu) => menu.locator('[role^="menuitem"]').evaluateAll((rows) => rows.filter((row) => !row.querySelector('svg')).map((row) => row.textContent.trim()))

try {
  await open('zh-CN', 'menus,classic')

  // C-UI8: the top bar's right side is the save state, Ask Agent and More; no Export, Undo or Redo.
  const top = kit.getByTestId('cad-top-bar')
  step('the top bar says Saved', (await kit.getByTestId('cad-save-state').getAttribute('data-state')) === 'saved')
  step('the top bar has Ask Agent and More', (await kit.getByTestId('cad-ask-agent').count()) === 1 && (await kit.getByTestId('cad-more').count()) === 1)
  step('no Export, Undo or Redo in the top bar', (await top.locator('[data-testid="cad-export"], [data-testid="cad-undo"], [data-testid="cad-redo"]').count()) === 0)

  // C-UI1, C-UI2: every command of a menu tab's panel has an icon, no two the same; Edit shows
  // Undo and Redo once each; no English in the Chinese panels.
  const bare = []
  const shared = []
  const english = []
  for (const menu of MENU_TABS) {
    await kit.getByTestId(`ribbon-tab-${menu}`).click()
    const panel = kit.locator('.kui-popover').last()
    await panel.locator('button').first().waitFor()
    const seen = new Map()
    for (const { id, label, icon } of await commandButtons(panel)) {
      if (!icon) bare.push(`${menu}: ${label}`)
      else if (seen.has(icon)) shared.push(`${menu}: ${seen.get(icon)} = ${label}`)
      else seen.set(icon, label)
      for (const word of label.match(/[A-Za-z]{2,}/g) ?? []) if (!NAMES.test(word)) english.push(`${menu}: ${label}`)
      if (id === 'command:dimension.textCenter') step('Dimension › Center Text is 居中', label === '居中', label)
    }
    if (menu === 'Edit') {
      const undo = await panel.locator('[data-kit-ui-id="command:edit.undo"], [data-kit-ui-id="command:edit.undoStep"], [data-kit-ui-id="action:undo"]').count()
      const redo = await panel.locator('[data-kit-ui-id="command:edit.redo"], [data-kit-ui-id="command:edit.redoStep"], [data-kit-ui-id="action:redo"]').count()
      step('Edit draws Undo and Redo once in Menus', undo === 1 && redo === 1, `${undo} undo, ${redo} redo`)
    }
    if (menu === 'Modify') {
      const labels = (await commandButtons(panel)).map((button) => button.label)
      step('Modify names its edits (编辑属性…, 编辑多段线, 编辑样条曲线)', ['编辑属性…', '编辑多段线', '编辑样条曲线'].every((label) => labels.includes(label)), labels.join(', '))
    }
    await closeMenus()
  }
  step('every command of a menu tab has an icon', bare.length === 0, bare.join(', '))
  step('no two commands of a menu tab share an icon', shared.length === 0, shared.join(', '))
  step('no English in the Chinese menu tabs', english.length === 0, english.slice(0, 10).join(', '))

  // C-UI2: File's rows each have an icon; its submenus differ; Drawing Utilities draws its wrench.
  await kit.getByTestId('cad-menu-File').click()
  const fileMenu = kit.locator('[role="menu"]').first()
  await fileMenu.locator('[role="menuitem"]').first().waitFor()
  const fileBare = []
  const submenus = []
  for (const row of await fileMenu.locator('[role="menuitem"]').all()) {
    const icon = await iconOf(row)
    if (!icon) fileBare.push((await row.innerText()).split('\n')[0])
    if ((await row.getAttribute('aria-haspopup')) === 'menu') submenus.push({ name: (await row.innerText()).split('\n')[0], icon })
  }
  step('every File row has an icon', fileBare.length === 0, fileBare.join(', '))
  step('File\'s submenus have different icons', submenus.length >= 2 && new Set(submenus.map((item) => item.icon)).size === submenus.length, submenus.map((item) => item.name).join(', '))
  const utilitiesZh = submenus.find((item) => item.name === '图形实用工具')?.icon ?? ''
  await closeMenus()

  // C-UI2: the drawing's right-click menu and a layout tab's menu draw an icon on every row.
  const region = await kit.getByTestId('cad-canvas-region').boundingBox()
  await page.mouse.click(region.x + 20, region.y + 20, { button: 'right' })
  const drawingMenu = kit.getByTestId('cad-context-menu')
  await drawingMenu.waitFor()
  const drawingBare = await bareRows(drawingMenu)
  step('every row of the drawing menu has an icon', drawingBare.length === 0, drawingBare.join(', '))
  await closeMenus()
  await kit.getByTestId('cad-layout-Layout1').click({ button: 'right' })
  const layoutMenu = kit.getByTestId('cad-layout-menu')
  await layoutMenu.waitFor()
  const layoutBare = await bareRows(layoutMenu)
  step('every row of a layout tab\'s menu has an icon', layoutBare.length === 0, layoutBare.join(', '))
  await closeMenus()

  // C-UI5: a layer's linetype shows its whole name.
  const clipped = () => kit.locator('[data-testid^="cad-layer-"][data-testid$="-linetype"]').evaluateAll((selects) => selects.filter((select) => select.offsetParent != null).flatMap((select) => {
    const probe = document.createElement('span')
    probe.style.cssText = `font: ${getComputedStyle(select).font}; position: absolute; visibility: hidden; white-space: nowrap`
    probe.textContent = select.selectedOptions[0]?.textContent ?? ''
    document.body.append(probe)
    const text = probe.getBoundingClientRect().width
    probe.remove()
    const style = getComputedStyle(select)
    const room = select.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)
    return text > room + 0.5 ? [`${select.getAttribute('data-testid')} ${Math.round(text)} > ${Math.round(room)}`] : []
  }))
  const shown = await kit.locator('[data-testid^="cad-layer-"][data-testid$="-linetype"]').count()
  step('a layer\'s linetype shows whole', shown > 0 && (await clipped()).length === 0, (await clipped()).join(', '))

  // C-UI4: an edit saves itself; the top bar says Saved again and offers no Save button.
  const version = () => page.evaluate(() => window.devHost.files.get('Sample.dxf')?.version ?? 0)
  const before = await version()
  await page.evaluate(() => window.devHost.connection().ai.run([{ command: 'circle.add', params: { center: { x: 60, y: 250 }, radius: 10 } }], false))
  step('an edit saves without Save', await until(async () => (await version()) > before, 100), `version ${before} → ${await version()}`)
  step('and the top bar says Saved', await until(async () => (await kit.getByTestId('cad-save-state').getAttribute('data-state')) === 'saved', 60))
  step('no Save button left', (await kit.getByTestId('cad-save').count()) === 0)

  // C-UI7: a key pressed on the page gives the drawing the keyboard, without a focus ring.
  await editorFrame().evaluate(() => document.activeElement instanceof HTMLElement && document.activeElement.blur())
  await page.keyboard.press('Escape')
  await page.waitForTimeout(200)
  const focus = await editorFrame().evaluate(() => ({ app: document.activeElement?.classList.contains('kui-app') ?? false, outline: getComputedStyle(document.activeElement).outlineStyle }))
  step('the drawing takes the keyboard without a ring', focus.app && focus.outline === 'none', JSON.stringify(focus))

  // C-UI2: in English, Drawing Utilities draws the same icon as in Chinese.
  await open('en-US', 'menus,classic')
  await kit.getByTestId('cad-menu-File').click()
  const utilities = kit.locator('[role="menu"]').first().locator('[aria-haspopup="menu"]', { hasText: 'Drawing Utilities' })
  await utilities.waitFor()
  step('Drawing Utilities draws one icon in every language', utilitiesZh !== '' && (await iconOf(utilities)) === utilitiesZh)
  await closeMenus()
  step('a layer\'s linetype shows whole in English', (await clipped()).length === 0, (await clipped()).join(', '))

  // C-UI1, C-UI6: Classic keeps its ribbon on every tab at 1280 px; Undo and Redo are drawn once,
  // in the history group at the ribbon's start.
  await open('zh-CN', 'classic,menus')
  const stepped = []
  const twice = []
  const classicShared = []
  for (const menu of MENU_TABS) {
    await kit.getByTestId(`ribbon-tab-${menu}`).click()
    await page.waitForTimeout(400)
    if ((await kit.locator('.kui-app').first().getAttribute('data-mode')) !== 'classic') stepped.push(menu)
    const undo = await kit.locator('.kui-ribbon-body [data-kit-ui-id="command:edit.undo"], .kui-ribbon-body [data-kit-ui-id="command:edit.undoStep"], .kui-ribbon-body [data-testid="cad-undo"]').count()
    if (undo !== 1) twice.push(`${menu}: ${undo}`)
    const seen = new Map()
    for (const { label, icon } of await commandButtons(kit.locator('.kui-ribbon-body'))) {
      if (seen.has(icon)) classicShared.push(`${menu}: ${seen.get(icon)} = ${label}`)
      else seen.set(icon, label)
    }
  }
  step('Classic keeps every tab\'s ribbon at 1280 px', stepped.length === 0, stepped.join(', '))
  step('Classic draws Undo once on every tab', twice.length === 0, twice.join(', '))
  step('no two commands of a Classic tab share an icon', classicShared.length === 0, classicShared.join(', '))
  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  failures += 1
  console.log(`FAIL ${which} ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
