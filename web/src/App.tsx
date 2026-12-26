import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  HAND_TOOL,
  KitEditorProvider,
  EditorFrame,
  ZOOM_TOOL,
  fileTab,
  createKitStrings,
  kitLeases,
  registerCommandIcons,
  toast,
  useEngineBackdrop,
  useEngineTools,
  useKitEditorState,
  useKitSession,
  useKitEditor,
  withObjectLease,
  type CommentAnchor,
  type CommentsOptions,
  type ExportOptions,
  type FileMenuRow,
  type FrameTab,
  type HostConnection,
  type KitViewState,
  type KitCanvasHandle,
  type Phrases,
  type RasterView,
} from '@kition/sdk/editor'
import { engineManifest, threadScope } from './engine'
import manifest from '../../kit.json'
import { CATALOGS } from './strings'
import { HOST_FILE_COMMANDS, MENU_TABS, SHARED_FILE_COMMANDS, describe, gripping, kindLabel } from './cad'
import { useCommentDraft, type CommentPlace } from './CommentPins'
import { HomeTab } from './ribbon/HomeTab'
import { CadCommandTab, CommentGroup } from './ribbon/CommandTab'
import { CatalogProvider, offeredToViewer, startsPrompt, useCatalog, useCatalogLoader, useStartCommand } from './commands'
import { LayersPanel, type PanelPart } from './LayersPanel'
import { HatchDialog, type HatchEdit } from './HatchDialog'
import { InsertDialog, type InsertChoice } from './InsertDialog'
import { DraftingSettings } from './DraftingSettings'
import { CommandLine } from './CommandLine'
import { useCadLeases } from './liveLeases'
import { CadCanvas } from './CadCanvas'
import { ConstraintLease, constraintLeaseScope, withConstraintLease } from './constraintLease'
import { CadCursor } from './cursor'
import { DraftingStatus, LayoutTabs } from './StatusBar'
import { useKeyboardHome } from './keyboardHome'
import { DRAWING_UTILITIES_ICON } from './commandIcons'
import { LOSS_NOTICE_MS, lossNotice } from './lossNotice'
import { drawingPathFor, otherFormat } from './saveAs'
import { useCadViewState } from './viewState'

/**
 * How a menu row runs inside the editor: a command that asks for its input in prompts starts them
 * on the command line, as the ribbon's buttons do (File › Drawing Utilities › Audit); the rest run.
 */
function StartBridge({ to }: { to: { current: ((id: string) => void) | null } }) {
  const catalog = useCatalog()
  const start = useStartCommand()
  const editor = useKitEditor()
  to.current = (id) => {
    if (startsPrompt(catalog.byId.get(id))) start(id)
    else void editor.run(id)
  }
  return null
}

/** File › Save as Kition Drawing, with a DXF open: writes the drawing as a `.kcad` beside it. */
const FILE_SAVE_AS_DRAWING = 'kit:file.saveAsDrawing'

/** The papers and plot style tables the export dialog suggests for a PDF (any the engine knows may be typed). */
const PAPERS = ['A4', 'A3', 'A2', 'A1', 'A0', 'Letter', 'Legal', 'ANSI B', 'ANSI C', 'ANSI D', 'ARCH D']
const PLOT_STYLE_TABLES = ['monochrome.ctb', 'grayscale.ctb', 'None']

/** The view tools are the host's; the engine's other tools run in the engine. */
const HOST_TOOLS = { hand: HAND_TOOL, zoom: ZOOM_TOOL }

export function App({ host, phrase }: { host: HostConnection; phrase: Phrases }) {
  const t = useMemo(() => createKitStrings(CATALOGS, host.init.locale), [host])
  const engine = useMemo(engineManifest, [])
  // An agent's constraint command takes the drawing's constraint lease too (`constraintLease.ts`).
  // A drawing changed outside Kition opens with its stored KDM state (Kit UI protocol UI-R1): the
  // engine records what the file changed as one `import` change onto the KDM state
  // (`open_with_kdm_state`), so the entities keep their object ids (tests/kdm-state.mjs).
  // The person's view (space and camera), kept by the host and written after each save too.
  const viewNow = useRef<() => KitViewState | undefined>(() => undefined)
  const session = useKitSession(host, engine, describe, {
    agentLeaseScope: (command, params) => constraintLeaseScope(command, params),
    viewState: () => viewNow.current(),
  })
  const drawingLeases = useCadLeases(session.doc, host, t)
  // The person's constraint commands take the drawing's constraint lease while it is co-edited.
  const leases = useMemo(() => kitLeases(host), [host])
  const running = useRef<string | null>(null)
  running.current = session.state?.running ?? null
  const constraintLease = useMemo(
    () => new ConstraintLease(leases, (holder) => toast('info', t('lease.constraints', { name: holder || t('lease.someone') })), () => running.current),
    [leases, t],
  )
  useEffect(() => () => constraintLease.release(), [constraintLease])
  useEffect(() => constraintLease.follow(), [constraintLease, session.state?.running])
  // A comment command on a thread holds `thread:<id>` with the comment permission, which a person
  // who may only comment has; a new thread takes no lease. Comments never take the drawing's leases.
  const leasedRun = useMemo(() => {
    const drawing = withConstraintLease(session.run, constraintLease)
    return async (command: string, params?: Record<string, unknown>, ...rest: unknown[]) => {
      const scope = threadScope(command, params)
      if (!scope || !host.init.capabilities.includes('lease')) return (drawing as (c: string, p?: Record<string, unknown>, ...r: unknown[]) => Promise<string | null>)(command, params, ...rest)
      let result: string | null = null
      await withObjectLease(host, scope, async () => { result = await (session.run as (c: string, p?: Record<string, unknown>, ...r: unknown[]) => Promise<string | null>)(command, params, ...rest) }, { permission: 'comment' })
      return result
    }
  }, [session.run, constraintLease, host]) as typeof session.run
  const editor = useKitEditorState({ ...session, run: leasedRun }, host, t, 'cad', phrase)
  const catalog = useCatalogLoader(editor)
  // A read-only drawing (a viewer's, UI-K7) is inspected and navigated: its ribbon, palette and
  // shortcuts offer only the commands that read or view it, and no drafting controls show.
  const readOnly = host.readOnly === true
  const shown = readOnly ? { ...editor, commands: editor.commands.filter((command) => offeredToViewer(command, catalog)) } : editor
  const { doc, change, state } = session
  // The crosshair, pick box and coordinate readout CAD draws from the engine's cursor overlays.
  const cursor = useMemo(() => new CadCursor(), [])
  const tools = useEngineTools(session.tool, doc != null, change, { initial: 'select', hostTools: HOST_TOOLS, drawOverlay: cursor.drawOverlay })
  const canvas = useRef<KitCanvasHandle>(null)
  // Model space is drawn on the host's canvas colour, not on paper (the engine's `setBackdrop`).
  useEngineBackdrop(doc, canvas)
  const viewMemory = useRef<RasterView | null>(null)
  const [zoom, setZoom] = useState(1)
  // The canvas has its first view: the kept view may be restored (viewState.ts). `viewMemory` is set
  // from the first placed view on; one reported before it is overwritten when the canvas is placed.
  const [laidOut, setLaidOut] = useState(false)
  useEffect(() => setLaidOut(false), [doc])
  const keptView = useCadViewState(host, doc, canvas, state?.space ?? null, laidOut)
  viewNow.current = keptView.now
  const [tab, setTab] = useState('home')
  const [panel, setPanel] = useState(true)
  // The part of the right panel asked for last: the ribbon's Layer Properties shows the layers, the
  // drawing menu's Properties the properties; neither hides the panel, its own button does.
  const [panelFocus, setPanelFocus] = useState<{ part: PanelPart; serial: number }>({ part: 'properties', serial: 0 })
  const showPanel = (part: PanelPart) => {
    setPanel(true)
    setPanelFocus((last) => ({ part, serial: last.serial + 1 }))
  }
  // The hatch dialog: Draw › Hatch… (then HATCH picks points), a double-click or Edit Hatch.
  const [hatch, setHatch] = useState<HatchEdit | null>(null)
  useEffect(() => { setHatch(null) }, [doc])
  const startHatch = (entries: string[]) => {
    const now = editor.session.doc ? describe(editor.session.doc.info) : null
    if (now && (now.running != null || gripping(now))) tools.keyDown({ key: 'Escape', shiftKey: false, altKey: false, metaKey: false, ctrlKey: false })
    void entries.reduce<Promise<unknown>>((done, entry) => done.then(() => editor.run('command.runLine', { text: entry })), Promise.resolve()).then(async () => {
      // HATCH starts where it was left: picking objects; points are picked here.
      const after = editor.session.doc ? describe(editor.session.doc.info) : null
      if (after?.drafting.commandLine.prompt.kind === 'select' && after.running === 'hatch.add') await editor.run('command.runLine', { text: 'k' })
      tools.refresh()
    })
  }
  // The insert dialog (Home › Insert, typed INSERT) and what it inserted last.
  const [inserting, setInserting] = useState(false)
  const [lastInsert, setLastInsert] = useState<InsertChoice | null>(null)
  // Drafting Settings (the status bar's gear, Tools › Drafting Settings...).
  const [settings, setSettings] = useState(false)
  const commandInput = useRef<HTMLInputElement>(null)
  // Write the entry before handing the keyboard over. Focus may restore the field's old
  // selection, so place the caret explicitly after the handoff, even if it already had focus.
  const typeFromCanvas = (input: HTMLInputElement, text: string) => {
    const dynamic = cursor.dynamic
    input.value = text
    input.focus({ preventScroll: true })
    dynamic.canvasTyping = true
    input.setSelectionRange(text.length, text.length)
    dynamic.fromCanvas = true
    input.dispatchEvent(new Event('input', { bubbles: true }))
  }
  const [history, setHistory] = useState<string[]>([])
  useEffect(() => setHistory([]), [doc])
  // The keyboard goes back to the drawing after a button is clicked or a dialog closes.
  useKeyboardHome()
  // F2 opens the command line's whole history, scrollable, and closes it.
  const [historyOpen, setHistoryOpen] = useState(false)

  // The File menu (KitCommon CM-S1): Export…, Print… and Properties… are the shared rows; the
  // drawing's own (page setup, plot styles, drawing utilities) come between them. New, Open, Save
  // and Close are the host's.
  // Save as Kition Drawing: the drawing as a .kcad beside the DXF it was opened from, written
  // through the host, which then opens it in this tab, where the person goes on. Saving keeps
  // writing the DXF; a .kcad is a new file of the same drawing (its own document from then on).
  const saveAsDrawing = useRef(async () => {})
  saveAsDrawing.current = async () => {
    if (!doc) return
    try {
      const bytes = await doc.invoke<Uint8Array>('kcadBytes')
      const { path, name } = host.init.document
      const written = await host.exportFile(drawingPathFor(path, name), bytes)
      toast('success', t('drawingWritten', { name: written.slice(written.lastIndexOf('/') + 1) }))
      void host.peer.request('host/open', { link: { path: `/${written}` }, placement: 'tab' }).catch(() => undefined)
    } catch (error) {
      toast('error', t('drawingWriteFailed'), error instanceof Error ? error.message : String(error))
    }
  }
  // How the drawing and its file differ, each told once (lossNotice.ts): at the open, what the file
  // holds and the drawing does not, which keeps it from being saved over; and with the first change,
  // before the save that follows it, what of the file that save goes without.
  const unread = state?.unread
  const notKept = state?.notKept
  const lossesTold = useRef<{ doc: unknown; groups: Set<string> }>({ doc: null, groups: new Set() })
  useEffect(() => {
    if (readOnly || !doc) return
    if (lossesTold.current.doc !== doc) lossesTold.current = { doc, groups: new Set() }
    const told = lossesTold.current.groups
    for (const [group, losses] of [['unread', unread], ['notKept', notKept]] as const) {
      const notice = told.has(group) ? null : lossNotice(t, group, losses ?? [])
      if (!notice) continue
      told.add(group)
      toast.warning(notice.title, {
        description: notice.message,
        duration: LOSS_NOTICE_MS,
        action: otherFormat(host.init.document.path) ? { label: t('saveAsDrawing'), onClick: () => void saveAsDrawing.current() } : undefined,
      })
    }
  }, [doc, unread, notKept, readOnly, host, t])
  const startRow = useRef<((id: string) => void) | null>(null)
  const runRow = useCallback((id: string) => (startRow.current ? startRow.current(id) : void editor.run(id)), [editor])
  // The File tab (KitCommon CM-S1): the drawing's own rows (page setup, plot styles, and Drawing
  // Utilities as its submenu) come between Print… and Properties…; New, Open, Save and Close are
  // the host's. A row with prompts starts them on the command line.
  const fileTabOf = useMemo(() => {
    const own: FileMenuRow[] = []
    const submenus = new Map<string, Array<{ label: string; command: string }>>()
    for (const command of shown.commands) {
      const menu = command.menu ?? []
      if (menu[0] !== 'File' || HOST_FILE_COMMANDS.includes(command.id) || SHARED_FILE_COMMANDS.includes(command.id)) continue
      const row = { label: phrase(command.title), command: command.id }
      if (menu.length > 2) {
        const rows = submenus.get(menu[1]) ?? []
        if (!rows.length) {
          submenus.set(menu[1], rows)
          own.push({ label: phrase(menu[1]), rows })
          // A submenu's icon is keyed by its path, which is its label in the person's language.
          if (menu[1] === 'Drawing Utilities') registerCommandIcons({ [`File/${phrase(menu[1])}`]: DRAWING_UTILITIES_ICON })
        }
        rows.push(row)
      } else own.push(row)
    }
    // A DXF open: File › Save as Kition Drawing… writes the drawing as the kit's own file.
    if (!readOnly && otherFormat(host.init.document.path)) own.push({ label: t('saveAsDrawing'), command: FILE_SAVE_AS_DRAWING })
    return fileTab(shown, { own, onCommand: runRow, onKitCommand: (command) => { if (command === FILE_SAVE_AS_DRAWING) void saveAsDrawing.current() } })
  }, [shown, phrase, runRow, readOnly, host, t])
  // Fit (the status bar, Cmd+0) and Zoom Extents fit the drawing's extents with the engine's ZOOM
  // Extents: a call with parameters reaches the engine.
  const fitExtents = useCallback(() => {
    void editor.run('view.zoomToFit', {}).then(() => tools.refresh())
  }, [editor, tools])
  // A viewer has no Home tab (drawing tools and settings) and no menu tab without a command it may run.
  const tabs: FrameTab[] = [
    ...(readOnly ? [] : [{ id: 'home', label: phrase('Home'), ribbon: state ? <HomeTab info={state} onFit={fitExtents} onLayers={() => showPanel('layers')} onInsert={() => setInserting(true)} onHatch={() => setHatch({ mode: 'new' })} /> : null }]),
    fileTabOf,
    ...MENU_TABS.filter((menu) => !readOnly || shown.commands.some((command) => command.menu?.[0] === menu)).map((menu) => ({ id: menu, label: phrase(menu), view: menu === 'View', ribbon: <CadCommandTab menu={menu} onHatch={() => setHatch({ mode: 'new' })} onDraftingSettings={() => setSettings(true)} extra={menu === 'View' ? <CommentGroup /> : null} /> })),
  ]
  // The export dialog (KitCommon CM-F8): its scope is a space of the drawing, Model or a layout
  // (`file.export`'s `layout`), the space shown first. The suggested name includes the chosen layout. A PDF's
  // page setup is its options: paper and plot style table typed (suggested), fit, orientation and
  // lineweights left unset follow the space's page setup (a layout 1:1, model space fitted).
  const spaces = state?.layouts.join('\n') ?? 'Model'
  const shownSpace = state?.space ?? 'Model'
  const exportOptions = useMemo<ExportOptions>(
    () => ({
      scopes: spaces.split('\n').map((space) => ({ id: space, label: space === 'Model' ? phrase('Model') : space, params: () => ({ layout: space }) })),
      defaultScope: shownSpace,
      fields: {
        layout: null,
        paper: { kind: 'text', label: phrase('Paper'), options: PAPERS },
        plotStyleTable: { kind: 'text', label: phrase('Plot style table'), options: PLOT_STYLE_TABLES },
      },
      baseName: (_value, scope) => {
        const documentName = host.init.document.name || host.init.document.path
        const name = (documentName.split('/').pop() ?? '').replace(/\.[^.]+$/, '') || 'Drawing'
        return scope && scope !== 'Model' ? `${name} ${scope}` : name
      },
    }),
    [host, phrase, shownSpace, spaces],
  )
  // Comments (KitCommon CM-C; comments-by-hand-1216): the frame's button and panel over the
  // engine's `comment.*`; the marks are the canvas's (CommentPins.tsx), and a press on a pin shows
  // its thread beside it. A new thread goes on what the person points at: the place the drawing's
  // menu opened at, a point clicked, or words of a text typed in place (the draft's `next`); else
  // the selected objects of the space shown (all of them); with nothing selected the field opens
  // without a place, its Send held, and the drawing asks for a click (CommentPins.tsx): a thread is
  // never put where the person did not point (no middle of the view; plan 5.2 D5, D10).
  // The anchor is answered at once: the field opens before an answer that waits.
  const spaceLabel = (space: string) => t('commentPoint', { space: space === 'Model' ? phrase('Model') : space })
  const pointAnchor = useCallback((at: readonly [number, number]): CommentAnchor | null => {
    const now = editor.session.doc ? describe(editor.session.doc.info) : null
    if (!now) return null
    const round = (value: number) => Math.round(value * 1000) / 1000
    return { page: now.space, point: { x: round(at[0]), y: round(at[1]) }, label: spaceLabel(now.space) }
  }, [editor, t, phrase])
  const quoteAnchor = useCallback((handle: string, kind: string, quote: string): CommentAnchor => (
    { ids: [handle], quote, label: t('commentObject', { type: kindLabel(kind === 'paragraphs' ? 'mText' : kind) }) }
  ), [t])
  const commentDraft = useCommentDraft(pointAnchor, quoteAnchor, t('commentPlace'))
  const draftNow = useRef(commentDraft)
  draftNow.current = commentDraft
  const commentVisit = useRef(0)
  const [destination, setDestination] = useState<{ visit: number; place: CommentPlace } | null>(null)
  useEffect(() => () => { commentVisit.current++ }, [doc])
  useEffect(() => {
    if (!destination || !state) return
    const { place, visit } = destination
    const view = canvas.current?.view()
    const units = state.units
    if (!place.at || visit !== commentVisit.current || place.space?.toLowerCase() !== state.space.toLowerCase()) return
    if (!view || !(view.zoom > 0) || !units || !(units.perPixel > 0)) return
    // Wait for the destination space's view and use the same drawing units as its pins.
    const x = units.origin[0] + place.at[0] / units.perPixel
    const y = units.origin[1] - place.at[1] / units.perPixel
    canvas.current?.panTo(x - view.width / (2 * view.zoom), y - view.height / (2 * view.zoom))
    setDestination(null)
  }, [destination, state])
  const commentOptions = useMemo<CommentsOptions>(
    () => ({
      markerVariant: () => 'pin',
      markers: 'kit',
      onActivate: async ({ id }) => {
        const visit = ++commentVisit.current
        const answer = await editor.query<{ threads?: CommentPlace[] }>('comment.list', {})
        const place = answer?.threads?.find((thread) => String(thread.id) === id)
        if (visit !== commentVisit.current || !place?.space || !place.at || !doc) return
        if (place.space.toLowerCase() !== describe(doc.info).space.toLowerCase()) {
          if (await editor.run('layout.set', { name: place.space }) === null || visit !== commentVisit.current) return
          tools.refresh()
        }
        setDestination({ visit, place })
      },
      selectionAnchor: () => {
        const draft = draftNow.current
        const next = draft.next.current
        draft.next.current = null
        if (next) return next
        const now = editor.session.doc ? describe(editor.session.doc.info) : null
        if (!now) return null
        const ids = now.selectedObjects.map((object) => object.id).slice(0, 100)
        if (ids.length) {
          draft.setAsking(false)
          return { ids, label: t('commentObject', { type: now.selectedObjects[0] ? kindLabel(now.selectedObjects[0].kind) : '' }) }
        }
        // Nothing selected: the field opens without a place and says so; a click on the drawing or
        // a selection gives it one (CommentPins.tsx), and until then it cannot be sent.
        draft.setAsking(true)
        return { label: t('commentPlaceField') }
      },
    }),
    [doc, editor, t, tools],
  )
  const activeTab = tabs.some((item) => item.id === tab) ? tab : readOnly ? (tabs.find((item) => item.id === 'View') ?? tabs[0]).id : 'home'

  return (
    <KitEditorProvider editor={shown} tools={tools}>
      <CatalogProvider catalog={catalog}>
      <StartBridge to={startRow} />
      <div className="cad-editor-root" onKeyDownCapture={(event) => {
        if (event.key === 'F2' && !readOnly && !event.metaKey && !event.ctrlKey && !event.altKey && commandInput.current) {
          event.preventDefault()
          event.stopPropagation()
          setHistoryOpen((open) => !open)
          return
        }
        if (event.nativeEvent.isComposing || event.metaKey || event.ctrlKey || event.altKey || !editor.enabled('command.runLine')) return
        if (!(event.target instanceof Element) || !event.target.matches('.kui-app, canvas, .kui-text-sink')) return
        // The dynamic input's keys on the canvas: its options list (Down Arrow opens it; the arrows,
        // Enter, Space and Escape work it), and Tab into its boxes (F12, dynamicInput.ts).
        const dynamic = cursor.dynamic
        if ((dynamic.menu || event.key === 'Tab' || event.key === 'ArrowDown') && !(event.key === 'Tab' && event.shiftKey)) {
          const taken = dynamic.key(event.key, false)
          if (taken !== false) {
            event.preventDefault()
            event.stopPropagation()
            if (typeof taken === 'string' && commandInput.current) {
              typeFromCanvas(commandInput.current, taken)
            }
            return
          }
        }
        // Space is Enter, as in CAD (it does not pan here: the middle button, the trackpad and the
        // Pan tool do): it ends the input of a running command, and between commands repeats the
        // last one. At a prompt that takes free text (the engine shows the text cursor) it is a
        // space typed on the command line, below.
        const freeText = tools.canvasTool.cursor === 'text' && commandInput.current != null
        if (event.key === ' ' && !event.shiftKey && !freeText) {
          event.preventDefault()
          event.stopPropagation()
          if (event.repeat) return
          const sent = tools.keyDown({ key: 'Enter', shiftKey: false, altKey: false, metaKey: false, ctrlKey: false })
          if (!sent) void editor.run('command.runLine', { text: '' }).then(() => tools.refresh())
          return
        }
        if (event.key.length !== 1 || (event.key === ' ' && !freeText) || !commandInput.current) return
        // Capture before the shared engine tool queues single-letter shortcuts during pointer work.
        // CAD collects a whole command in its input, even immediately after a canvas click.
        event.preventDefault()
        event.stopPropagation()
        // Focus can return to the canvas between keys. Continue a command started there,
        // but replace a draft left behind by someone editing the command line directly.
        const input = commandInput.current
        typeFromCanvas(input, (dynamic.canvasTyping ? input.value : '') + event.key)
      }}>
        <EditorFrame
          tabs={tabs}
          tab={activeTab}
          onTab={setTab}
          canvas={canvas}
          zoom={zoom}
          onFit={fitExtents}
          exportOptions={exportOptions}
          commentOptions={commentOptions}
          // Saves on its own a moment after an edit; a viewer's drawing never saves. A save the
          // engine is known to refuse, over a file the drawing does not hold all of, is not tried.
          autosave={readOnly ? false : { waiting: state?.saveRefused ?? false }}
          ownKeys={manifest.ui.keys}
          onKeyDown={(event) => {
            if (event.key !== 'Enter' || event.metaKey || event.ctrlKey || event.altKey || !editor.enabled('command.runLine')) return false
            if (!(event.target instanceof Element) || !event.target.matches('.kui-app, canvas, .kui-text-sink')) return false
            void editor.run('command.runLine', { text: '' }).then(() => tools.refresh())
            return true
          }}
          status={
            state ? (
              <>
                <LayoutTabs info={state} readOnly={readOnly} onSwitched={() => tools.refresh()} />
                {/* Written as the canvas draws the engine's answer (cursor.ts), not by React. */}
                <span className="cad-coordinates" data-testid="cad-coordinates" ref={(element) => { cursor.readout = element }} />
                <span data-testid="cad-status">{t('objects', { count: state.entities })}</span>
                <span>{t('layer', { name: state.currentLayer })}</span>
              </>
            ) : null
          }
          statusEnd={state ? <DraftingStatus info={state} readOnly={readOnly} onSettings={() => setSettings(true)} /> : null}
          panels={panel && state ? <LayersPanel info={state} focus={panelFocus} onClose={() => setPanel(false)} /> : null}
        >
          <CadCanvas canvas={canvas} viewMemory={viewMemory} info={state} cursor={cursor} history={history} input={commandInput} onZoom={(value) => { setZoom(value); if (viewMemory.current) setLaidOut(true); keptView.moved() }} onProperties={() => showPanel('properties')} onHatch={edit => edit.mode === 'edit' ? drawingLeases.open(edit.handles, () => setHatch(edit)) : setHatch(edit)} draft={commentDraft} />
          {hatch ? <HatchDialog edit={hatch} onClose={() => { setHatch(null); drawingLeases.close() }} start={startHatch} /> : null}
          {settings && state ? <DraftingSettings info={state} onClose={() => setSettings(false)} /> : null}
          {inserting ? <InsertDialog last={lastInsert} onClose={() => setInserting(false)} onChosen={setLastInsert} /> : null}
          {state ? (
            <CommandLine
              prompt={state.prompt}
              line={state.drafting.commandLine}
              running={state.running}
              input={commandInput}
              history={history}
              onCommand={(text) => setHistory((items) => [...items.filter((item) => item !== text), text].slice(-100))}
              expanded={historyOpen}
              onExpanded={setHistoryOpen}
              dynamic={cursor.dynamic}
              onInsert={() => setInserting(true)}
              hidden={readOnly}
            />
          ) : null}
        </EditorFrame>
      </div>
      </CatalogProvider>
    </KitEditorProvider>
  )
}
