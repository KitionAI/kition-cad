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
      if (msg?.method === 'kdmState/changed') window.changedCount++
      return post.call(this, msg, ...args)
    }
  })
  await page.goto('http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?live=1&presence=1&checkpoints=1&locale=en-US')
  await page.waitForFunction(() => document.querySelector('#status')?.textContent.includes(' open in '), null, { timeout: 60000 })
  const capabilities = await page.evaluate(() => window.devHost.connection().capabilities)
  for (const cap of ['live-editing', 'presence', 'lease']) assert(capabilities.includes(cap), 'editor announces ' + cap)

  const ids = await page.evaluate(async () => {
    const host = window.devHost
    const mod = await import('/engine/kition_cad_kit.js')
    await mod.default()
    const doc = mod.CadDocument.create('Plan.dxf', 0, 0)
    const run = (command, params) => JSON.parse(doc.execute(command, JSON.stringify(params))).id
    const label = run('text.add', { text: 'Room', at: [45,45], height: 5 })
    const circle = run('circle.add', { center: [80,80], radius: 10 })
    const member = run('circle.add', {center:[30,30],radius:2})
    run('arrange.group', {name:'Wiring',ids:[member,circle]})
    const bytes = doc.save('Plan.dxf').slice().buffer
    doc.free()
    await host.open('Plan.dxf', bytes)
    const connection = host.connection()
    await connection.save()
    const pair = host.history.kdmState('Plan.dxf')
    const peer = mod.CadDocument.openWithKdmState('Plan.dxf', new Uint8Array(), new Uint8Array(pair.snapshot), new Uint8Array(pair.blobs))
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
    return {label, circle, group:objects.find(o => o.kind === 'Group' && o.members.includes(objects.find(o => o.handle === member).id)).id, textId: objects.find(o => o.handle === label).id, circleId: objects.find(o => o.handle === circle).id}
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
    const out = async format => (await ai.run([{command:'file.export', params:{format}}], false)).completed[0].result.data
    return [await out('svg'), await out('pdf'), (await ai.preview(128)).png]
  })
  for (const scheme of ['light', 'dark']) {
    await page.evaluate(s => window.devHost.setScheme(s), scheme)
    await marks([],null)
    await kit.locator('[data-mark]').first().waitFor({state:'hidden'})
    await kit.locator('body').evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))
    const clean = await outputs()
    assert(clean.every(Boolean))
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
  const version = () => page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version())))
  const before = await version()
  // Agent commands name entities and groups by their tool IDs. Presence and leases use KDM state IDs.
  const label = `entity:${ids.label}`
  const circle = `entity:${ids.circle}`
  const wiring = await page.evaluate(async () =>
    (await window.devHost.connection().ai.inspect()).details.groups.find(group => group.name === 'Wiring').id)
  for (const [command, params, held] of [
    ['object.move', {ids:[label,circle], delta:{x:5,y:0}}, scope],
    ['object.set', {ids:[circle], radius:12}, scope],
    ['edit.delete', {ids:[circle]}, scope],
    ['arrange.ungroup', {ids:[wiring]}, scope],
    ['object.move', {ids:[circle],delta:{x:1,y:0}}, JSON.stringify({type:'page',page:ids.group})],
    ['arrange.bringToFront', {ids:[label]}, scope],
    ['object.move', {ids:[circle], delta:{x:5,y:0}}, JSON.stringify({type:'page', page:'model'})],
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
  await marks([ids.circleId], null)
  const ring = await kit.locator('[data-mark="selection"]').boundingBox()
  await page.mouse.click(ring.x + ring.width - 1,ring.y + ring.height/2)
  await page.waitForFunction(id => window.devHost.presences.at(-1)?.selection.includes(id), ids.circleId)
  await page.mouse.click(ring.x + ring.width / 2,ring.y + ring.height/2)
  const gripActive = () => page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.prompt.startsWith('STRETCH '))
  await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.prompt.startsWith('STRETCH '))
  await page.evaluate(id => window.remote('text.edit', {id:id,text:'Room!'}), ids.label)
  assert(await gripActive(), 'remote typing preserves the active grip')
  await page.keyboard.press('Escape')
  await page.waitForFunction(async () => !(await window.devHost.connection().ai.inspect({ origin: 'system' })).details.prompt.startsWith('STRETCH '))
  // The peer update crosses the frame boundary. The circle still matches the selector until
  // the editor replaces its outline with the label's, which is the one we double-click.
  const selection = kit.locator('[data-mark="selection"]')
  const circleOutline = await selection.elementHandle()
  await marks([ids.textId], null)
  await circleOutline.waitForElementState('hidden')
  await selection.waitFor({ state: 'visible' })
  const rect = await selection.boundingBox()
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
  await page.evaluate(id => window.remote('object.move', {ids:[id], delta:[2,0]}), ids.circle)
  assert.deepEqual(await field.evaluate(el => [el === document.activeElement, el.selectionStart, el.selectionEnd, el.value]), [true,2,2,'Room!'])
  assert.deepEqual(await viewport(), view)
  await page.evaluate(id => window.remote('text.edit', {id:id,text:'Room!?'}), ids.label)
  assert.equal(await field.inputValue(),'Room!', 'the composing field keeps its buffer')
  await field.evaluate(el => {
    const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set
    value.call(el, 'Ro甲om!')
    el.dispatchEvent(new Event('input',{bubbles:true}))
    el.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:'甲'}))
  })
  await field.evaluate(el => new Promise((resolve,reject) => {
    const until = performance.now()+5000
    const poll = () => el.value === 'Ro甲om!?' ? resolve() : performance.now() > until ? reject(new Error('merged field reads '+el.value)) : requestAnimationFrame(poll)
    poll()
  }))
  await page.evaluate(() => window.ack())
  await page.evaluate(id => window.remote('object.delete', {ids:[id]}), ids.label)
  await field.waitFor({state:'detached'})
  await page.waitForFunction(() => /delet|remov/i.test(document.querySelector('#status').textContent))
  assert(!(await page.evaluate(() => window.devHost.presences.at(-1)?.selection)).includes(ids.textId))
  await page.evaluate(() => window.devHost.connection().save())
  const saved = await version()
  await page.evaluate(() => window.devHost.reload())
  assert.deepEqual(await version(), saved)
  assert.equal(await page.evaluate(async () => (await window.devHost.connection().live.export()).changes.byteLength), 0)
  assert.equal(await kit.locator('body').evaluate(() => window.changedCount), 0)
  const viewer = await browser.newPage()
  await viewer.goto('http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?role=viewer&presence=1&kdm-state=1')
  await viewer.waitForFunction(() => window.devHost?.connection()?.capabilities.includes('history-authors'))
  await viewer.evaluate(async peer => {
    const connection = window.devHost.connection()
    const mod = await import('/engine/kition_cad_kit.js')
    await mod.default()
    const {changes} = await connection.kdmState.exportChanges(new ArrayBuffer(0))
    const drawing = mod.CadDocument.openWithKdmState('Sample.dxf', new Uint8Array(),new Uint8Array(changes), new Uint8Array())
    const object = JSON.parse(drawing.collaborationScene()).objects.find(o => o.extents)
    await connection.historyAuthors.show([{author:peer,objects:[object.id]}])
    drawing.free()
  },peer)
  const history = viewer.frameLocator('#kit').locator('[data-mark="history"]').first()
  await history.waitFor({state:'visible'})
  assert.equal(await history.evaluate(el => getComputedStyle(el).outlineColor), 'rgb(189, 71, 118)')
  await viewer.evaluate(() => window.devHost.connection().historyAuthors.clear())
  await history.waitFor({state:'detached'})
  console.log('PASS', which, 'live-cad')
} finally {
  await browser.close()
  await server.close()
}
