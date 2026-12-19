// Kition CAD's own file, `.kcad` (feature cad.file.native): with a DXF open, File › Save as Kition
// Drawing… writes the drawing as a `.kcad` beside it (a ZIP whose stored first entry is its
// mimetype, then meta.json naming the document and content.json) and asks the host to open it in
// the tab; the `.kcad` opens as the same drawing under the same document id, saves again to it, and
// File offers Save as Kition Drawing only while a file of another format is open.
// node tests/native-file.mjs [chromium|webkit]
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } })
// Save As must see a pending edit, even when opening the menu takes longer than autosave.
// The editor reads this switch once at load. Restore it before opening the native file.
await page.addInitScript(() => {
  if (window === window.top) window.localStorage.setItem('kit.cad.autosave', 'off')
})
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${which} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 80) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const kit = page.frameLocator('#kit')
const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
const fileRows = async () => {
  await kit.getByTestId('cad-menu-File').click()
  const menu = kit.locator('[role="menu"]').first()
  await menu.locator('[role="menuitem"]').first().waitFor()
  return menu
}

try {
  await page.goto(`${origin}/dev.html?locale=en-US&modes=menus,classic&open=1`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })
  await until(async () => (await details()).entities === 7)
  const original = await page.evaluate(() => Array.from(new Uint8Array(window.devHost.files.get('Sample.dxf').bytes)))
  await page.evaluate(() => window.devHost.connection().ai.run([{ command: 'circle.add', params: { center: { x: 60, y: 250 }, radius: 10 } }], false))
  await until(async () => (await details()).entities === 8)

  // A DXF open: File offers Save as Kition Drawing…, with its icon.
  let menu = await fileRows()
  const row = menu.locator('[role="menuitem"]', { hasText: 'Save as Kition Drawing…' })
  step('File › Save as Kition Drawing… with a DXF open', (await row.count()) === 1 && (await row.evaluate((element) => element.querySelector('svg') != null)))
  await row.click()
  step('it writes Sample.kcad beside the DXF', await until(() => page.evaluate(() => window.devHost.files.has('Sample.kcad'))))
  const parts = await page.evaluate(() => {
    const bytes = new Uint8Array(window.devHost.files.get('Sample.kcad').bytes)
    const text = new TextDecoder('latin1').decode(bytes)
    return { zip: text.startsWith('PK\u0003\u0004'), mimetype: text.slice(30, 38), mime: text.slice(38, 38 + 30), meta: text.includes('meta.json'), content: text.includes('content.json') }
  })
  step('a ZIP whose stored first entry is its mimetype, with meta.json and content.json', parts.zip && parts.mimetype === 'mimetype' && parts.mime === 'application/vnd.kition.cad+zip' && parts.meta && parts.content, JSON.stringify(parts))
  step('and the host is asked to open it in the tab', await until(() => page.evaluate(() => window.devHost.opens.some((open) => open.method === 'host/open' && open.params.link?.path === '/Sample.kcad' && open.params.placement === 'tab'))))
  step('the DXF is left as it was', await page.evaluate(() => window.devHost.files.get('Sample.dxf').version === 1))

  // The .kcad opens as the same drawing, its own document; it offers no Save as Kition Drawing.
  // meta.json's docId: the ZIP's local entries in order, meta.json inflated.
  const docIdOf = (path) => page.evaluate(async (path) => {
    const bytes = new Uint8Array(window.devHost.files.get(path).bytes)
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
    for (let at = 0; at + 30 <= bytes.length && view.getUint32(at, true) === 0x04034b50;) {
      const method = view.getUint16(at + 8, true)
      const size = view.getUint32(at + 18, true)
      const nameLength = view.getUint16(at + 26, true)
      const extra = view.getUint16(at + 28, true)
      const name = new TextDecoder().decode(bytes.subarray(at + 30, at + 30 + nameLength))
      const data = bytes.subarray(at + 30 + nameLength + extra, at + 30 + nameLength + extra + size)
      if (name === 'meta.json') {
        const raw = method === 8 ? new Uint8Array(await new Response(new Blob([data]).stream().pipeThrough(new DecompressionStream('deflate-raw'))).arrayBuffer()) : data
        return JSON.parse(new TextDecoder().decode(raw)).docId ?? null
      }
      at += 30 + nameLength + extra + size
    }
    return null
  }, path)
  await page.evaluate(async () => {
    window.localStorage.removeItem('kit.cad.autosave')
    const file = window.devHost.files.get('Sample.kcad')
    await window.devHost.open('Sample.kcad', file.bytes)
  })
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes('Sample.kcad'), null, { timeout: 60000 })
  step('the .kcad opens as the same drawing', await until(async () => (await details()).entities === 8), String((await details()).entities))
  const id = await page.evaluate(async () => window.devHost.connection().kdmState?.info?.().then((info) => info?.docId).catch(() => null) ?? null)
  menu = await fileRows()
  step('a .kcad open offers no Save as Kition Drawing', (await menu.locator('[role="menuitem"]', { hasText: 'Save as Kition Drawing' }).count()) === 0)
  await page.keyboard.press('Escape')

  // An edit saves to the .kcad, under the same document id.
  const before = await docIdOf('Sample.kcad')
  const version = () => page.evaluate(() => window.devHost.files.get('Sample.kcad').version)
  const was = await version()
  await page.evaluate(() => window.devHost.connection().ai.run([{ command: 'circle.add', params: { center: { x: 90, y: 250 }, radius: 5 } }], false))
  step('an edit saves to the .kcad', await until(async () => (await version()) > was, 100))
  step('under the same document id', before != null && (await docIdOf('Sample.kcad')) === before, `${before} → ${await docIdOf('Sample.kcad')}${id ? ` (kdmState ${id})` : ''}`)
  step('the original DXF bytes remain unchanged after saving the native file', await page.evaluate(original => {
    const file = window.devHost.files.get('Sample.dxf')
    const bytes = new Uint8Array(file.bytes)
    return file.version === 1 && bytes.length === original.length && bytes.every((byte, i) => byte === original[i])
  }, original))
  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  failures += 1
  console.log(`FAIL ${which} ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
