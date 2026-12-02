import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await ({ chromium, webkit }[which]).launch()
try {
  const page = await browser.newPage({ viewport: { width: 1500, height: 940 } })
  const kit = page.frameLocator('#kit')
  await page.addInitScript(() => {
    window.changedCount = 0
    const post = MessagePort.prototype.postMessage
    MessagePort.prototype.postMessage = function (msg, ...args) {
      if (msg?.method === 'replica/changed') window.changedCount++
      return post.call(this, msg, ...args)
    }
  })
  await page.goto('http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?live=1&presence=1&checkpoints=1&locale=en-US')
  await page.waitForFunction(() => document.querySelector('#status')?.textContent.includes(' open in '), null, { timeout: 60000 })
  const capabilities = await page.evaluate(() => window.devHost.connection().capabilities)
  for (const cap of ['live-editing', 'presence', 'history-authors', 'lease']) assert(capabilities.includes(cap), 'editor announces ' + cap)

  const ids = await page.evaluate(async () => {
    const host = window.devHost
    const mod = await import('/engine/kition_cad_kit.js')
    await mod.default()
    const doc = mod.CadDocument.create('Plan.dxf', 0, 0)
    const run = (command, params) => JSON.parse(doc.execute(command, JSON.stringify(params))).handle
    const label = run('text.add', { text: 'Room', at: [45,45], height: 5 })
    const circle = run('circle.add', { center: [80,80], radius: 10 })
    const bytes = doc.save('Plan.dxf').slice().buffer
    doc.free()
    await host.open('Plan.dxf', bytes)
    const connection = host.connection()
    await connection.save()
    const pair = host.history.replica('Plan.dxf')
    const peer = mod.CadDocument.openWithReplica('Plan.dxf', new Uint8Array(), new Uint8Array(pair.snapshot), new Uint8Array(pair.blobs))
    peer.startLive(0n)
    let seq = 0
    window.remote = async (command, params) => {
      peer.execute(command, JSON.stringify(params))
      const changes = peer.exportLive()
      await connection.live.receive(++seq, changes.slice().buffer, new ArrayBuffer(0))
      peer.acceptLive(BigInt(seq), changes)
    }
    window.ack = async () => {
      const {changes} = await connection.live.export()
      if (!changes.byteLength) return
      peer.receiveLive(BigInt(++seq), new Uint8Array(changes))
      await connection.live.accept(seq, changes)
    }
    const {objects} = JSON.parse(peer.collaborationScene())
    return {label, circle, textId: objects.find(o => o.handle === label).id, circleId: objects.find(o => o.handle === circle).id}
  })
  const peer = { principal: 'mira', name: 'Mira', color: '#bd4776' }
  const scope = JSON.stringify({ type: 'object', page: 'model', id: ids.circleId })
  async function marks(selection, held, caret = false) {
    await page.evaluate(({ selection, held, caret, peer, ids }) => window.devHost.setPeers(
      [{...peer, selection, ...(caret && { caret: { object: ids.textId, field: 'text', offset: 2 } })}],
      held ? [{ scope: held, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }] : []
    ), { selection, held, caret, peer, ids })
  }
  const outputs = () => page.evaluate(async () => {
    const ai = window.devHost.connection().ai
    const out = async format => (await ai.run([{command:'file.export', params:{format}}], false)).completed[0].result.dataBase64
    return [await out('svg'), await out('pdf'), (await ai.preview(128)).png]
  })
  const clean = await outputs()
  assert(clean.every(Boolean))
  for (const scheme of ['light', 'dark']) {
    await page.evaluate(s => window.devHost.setScheme(s), scheme)
    for (const kind of ['selection','caret','lease']) {
      await marks(kind === 'selection' ? [ids.circleId] : [], kind === 'lease' && scope, kind === 'caret')
      const mark = kit.locator('[data-mark="' + kind + '"]').first()
      await mark.waitFor({ state: 'visible', timeout: 10000 })
      if (kind === 'caret') assert.equal(await mark.locator('.kui-collaborator-flag').textContent(), peer.name)
      const png = await mark.screenshot({path: 'test-results/live-cad/' + which + '-' + scheme + '-' + kind + '.png'})
      const coloured = await page.evaluate(async encoded => {
        const img = new Image()
        img.src = 'data:image/png;base64,' + encoded
        await img.decode()
        const canvas = document.createElement('canvas')
        canvas.width = img.width
        canvas.height = img.height
        const ctx = canvas.getContext('2d')
        ctx.drawImage(img, 0, 0)
        const data = ctx.getImageData(0, 0, img.width, img.height).data
        let pixels = 0
        for (let i = 0; i < data.length; i += 4) if (data[i] === 189 && data[i+1] === 71 && data[i+2] === 118) pixels++
        return pixels
      }, png.toString('base64'))
      assert(coloured >= 4, scheme + ' ' + kind + ' paints Mira’s colour')
    }
    assert.deepEqual(await outputs(), clean)
    await page.emulateMedia({media:'print'})
    assert(await kit.locator('[data-mark="lease"]').isHidden())
    await page.emulateMedia({media:'screen'})
  }
  const version = () => page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().replica.version())))
  const before = await version()
  for (const [command, params, held] of [
    ['object.move', {handles:[ids.label,ids.circle], to:[5,0]}, scope],
    ['object.delete', {handles:[ids.circle]}, scope],
    ['arrange.bringToFront', {handles:[ids.label]}, scope],
    ['object.move', {handles:[ids.circle], to:[5,0]}, JSON.stringify({type:'page', page:'model'})],
  ]) {
    await marks([], held)
    const refusal = await page.evaluate(async step => {
      try { await window.devHost.connection().ai.run([step], false) } catch (error) { return error.data }
    }, {command, params})
    assert.equal(refusal?.holder?.name, 'Mira', command)
    assert.equal(refusal.holder.color, peer.color)
    assert.deepEqual(await version(), before)
  }
  await page.waitForFunction(() => document.querySelector('#status')?.textContent.includes('Mira'))
  assert.equal(await page.locator('#status span').evaluate(el => el.style.color), 'rgb(189, 71, 118)')
  await marks([ids.textId], null)
  const rect = await kit.locator('[data-mark="selection"]').boundingBox()
  await page.mouse.dblclick(rect.x + rect.width * .16, rect.y + rect.height * .5)
  const field = kit.getByTestId('cad-in-place')
  await field.waitFor()
  await field.evaluate(el => {
    el.setSelectionRange(2,2)
    el.dispatchEvent(new CompositionEvent('compositionstart', {bubbles:true, data:''}))
    el.dispatchEvent(new CompositionEvent('compositionupdate', {bubbles:true, data:'zh'}))
  })
  const viewport = () => page.evaluate(() => window.devHost.presences.at(-1)?.viewport)
  const view = await viewport()
  assert(view?.zoom > 0)
  await page.evaluate(id => window.remote('object.move', {handles:[id], to:[2,0]}), ids.circle)
  assert.deepEqual(await field.evaluate(el => [el === document.activeElement, el.selectionStart, el.selectionEnd, el.value]), [true,2,2,'Room'])
  assert.deepEqual(await viewport(), view)
  await page.evaluate(id => window.remote('object.delete', {handles:[id]}), ids.label)
  await field.waitFor({state:'detached'})
  await page.waitForFunction(() => /delet|remov/i.test(document.querySelector('#status').textContent))
  assert(!(await page.evaluate(() => window.devHost.presences.at(-1)?.selection)).includes(ids.textId))
  await page.evaluate(() => window.devHost.connection().save())
  const saved = await version()
  await page.evaluate(() => window.devHost.reload())
  assert.deepEqual(await version(), saved)
  assert.equal(await page.evaluate(async () => (await window.devHost.connection().live.export()).changes.byteLength), 0)
  assert.equal(await kit.locator('body').evaluate(() => window.changedCount), 0)
  console.log('PASS', which, 'live-cad')
} finally {
  await browser.close()
  await server.close()
}
