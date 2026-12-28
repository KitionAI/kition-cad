import { useEffect, useRef, useState } from 'react'
import { CheckIcon as Check, EyeIcon as Eye, EyeOffIcon as EyeOff, LockIcon as Lock, LockOpenIcon as LockOpen, PlusIcon as Plus, SnowflakeIcon as Snowflake, SunIcon as Sun, TrashIcon as Trash, XIcon as Close } from '@kition/tessera/icons/react'
import { IconButton, Select, useKitEditor, useReadOnly } from '@kition/base/editor'
import { ListBox, Panel, PanelSection, type ListRow } from '@kition/tessera/ui'
import type { CadInfo } from './cad'
import { focusDrawing } from './keyboardHome'
import { ColorDialog, PICK_COLOR, PropertiesPanel } from './PropertiesPanel'
import { optionKey, useDescribed, type Described, type LayerDetails } from './properties'

/** Which part of the right panel was asked for last (the ribbon's Layer Properties, the menu's Properties). */
export type PanelPart = 'properties' | 'layers'

/** A layer's colour: its swatch opens the standard colours and "Select Color…". */
function LayerColor({ layer, described, disabled }: { layer: LayerDetails; described: Described | null; disabled: boolean }) {
  const { run, phrase } = useKitEditor()
  const [picking, setPicking] = useState(false)
  const colors = described?.colors ?? []
  const current = optionKey(layer.color)
  const known = colors.some((color) => optionKey(color.value) === current)
  return (
    <span className="cad-choice cad-layer-color">
      <span className="cad-swatch" style={{ background: layer.rgb }} />
      <Select
        size="2xs"
        aria-label={`${phrase('Color')} ${layer.name}`}
        title={phrase(layer.colorLabel)}
        value={current}
        disabled={disabled}
        onChange={(event) => {
          if (event.target.value === PICK_COLOR) setPicking(true)
          else {
            const color = colors.find((item) => optionKey(item.value) === event.target.value)
            if (color) void run('layer.set', { name: layer.name, color: color.value })
          }
        }}
        data-testid={`cad-layer-${layer.name}-color`}
      >
        {!known && <option value={current}>{layer.colorLabel}</option>}
        {colors.map((color) => <option key={optionKey(color.value)} value={optionKey(color.value)}>{phrase(color.label)}</option>)}
        <option value={PICK_COLOR}>{phrase('Select Color...')}</option>
      </Select>
      {picking && <ColorDialog initial={layer.rgb} onPick={(color) => void run('layer.set', { name: layer.name, color })} onClose={() => setPicking(false)} />}
    </span>
  )
}

/** A layer's colour, linetype and lineweight: the row's detail, under its line. */
function LayerDetailsLine({ layer, details, described }: { layer: CadInfo['layers'][number]; details: LayerDetails; described: Described | null }) {
  const { run, enabled, phrase } = useKitEditor()
  const canSet = enabled('layer.set')
  const lineweight = optionKey(details.lineweight)
  const linetypes = described?.linetypes.filter((item) => !['bylayer', 'byblock'].includes(item.toLowerCase())) ?? []
  return (
    <div className="cad-layer-details">
      <LayerColor layer={details} described={described} disabled={!canSet} />
      <Select size="2xs" aria-label={`${phrase('Linetype')} ${layer.name}`} value={details.linetype} disabled={!canSet} onChange={(event) => {
        const value = event.target.value
        const load = described?.library.includes(value) ?? false
        void (load ? run('property.linetype', { load: value }) : Promise.resolve(null)).then(() => run('layer.set', { name: layer.name, linetype: value }))
      }} data-testid={`cad-layer-${layer.name}-linetype`}>
        {!linetypes.includes(details.linetype) && <option value={details.linetype}>{details.linetype}</option>}
        {linetypes.map((item) => <option key={item} value={item}>{item}</option>)}
        {described?.library.length ? <optgroup label={phrase('Load')}>{described.library.map((item) => <option key={item} value={item}>{item}</option>)}</optgroup> : null}
      </Select>
      <Select size="2xs" aria-label={`${phrase('Lineweight')} ${layer.name}`} value={lineweight} disabled={!canSet} onChange={(event) => {
        const option = described?.lineweights.find((item) => optionKey(item.value) === event.target.value)
        if (option) void run('layer.set', { name: layer.name, lineweight: option.value })
      }} data-testid={`cad-layer-${layer.name}-lineweight`}>
        {(described?.lineweights ?? []).filter((item) => !['byLayer', 'byBlock'].includes(String((item.value as { kind?: unknown } | null)?.kind))).map((item) => <option key={optionKey(item.value)} value={optionKey(item.value)}>{phrase(item.label)}</option>)}
      </Select>
    </div>
  )
}

/**
 * The drawing's layers as Tessera's ListBox, one row a layer: Make current, the name (a double-click
 * on it renames the layer in place), on, freeze, lock and delete on its line; colour, linetype and
 * lineweight under it, and why a layer cannot be deleted. A double-click elsewhere on the row (or
 * Enter on it) makes it current, which the row marks (aria-current). The list selects nothing; the
 * arrows move between rows. After a rename, a press on a row, or the row with the keyboard gone,
 * the keyboard is the drawing's again (keyboardHome.ts). A read-only drawing's list shows each
 * layer's name and its colour, linetype and lineweight as text, and changes nothing.
 */
function LayerList({ info, described }: { info: CadInfo; described: Described | null }) {
  const { run, enabled, t, phrase } = useKitEditor()
  const readOnly = useReadOnly()
  const [renaming, setRenaming] = useState<string | null>(null)
  // Why a layer stays (Delete on a layer that cannot go), shown under it for a while.
  const [message, setMessage] = useState<{ name: string; text: string } | null>(null)
  useEffect(() => { if (!message) return; const timer = window.setTimeout(() => setMessage(null), 6000); return () => window.clearTimeout(timer) }, [message])
  const canSet = enabled('layer.set')
  const detailsOf = (name: string) => described?.layers.find((item) => item.name === name)
  const makeCurrent = (name: string) => { if (!readOnly && !detailsOf(name)?.current && enabled('layer.setCurrent')) void run('layer.setCurrent', { name }) }
  const remove = (name: string) => {
    const blocked = detailsOf(name)?.deleteBlocked
    if (blocked) { setMessage({ name, text: t(`layerKept.${blocked}`, { name }) }); return }
    void run('layer.delete', { name })
  }
  const rows: ListRow[] = info.layers.map((layer) => {
    const details = detailsOf(layer.name)
    const current = details?.current ?? false
    const said = message?.name === layer.name ? message.text : null
    if (readOnly) {
      return {
        key: layer.name,
        text: layer.name,
        current,
        className: 'cad-layer',
        testId: `cad-layer-${layer.name}`,
        label: <span className="cad-layer-name" data-testid={`cad-layer-${layer.name}-name`}>{layer.name}</span>,
        detail: details ? (
          <div className="cad-layer-details" data-testid={`cad-layer-${layer.name}-details`}>
            <span className="cad-swatch" style={{ background: details.rgb }} />
            {[phrase(details.colorLabel), details.linetype, phrase(described?.lineweights.find((item) => optionKey(item.value) === optionKey(details.lineweight))?.label ?? String(details.lineweight))].join(' · ')}
          </div>
        ) : undefined,
      }
    }
    return {
      key: layer.name,
      text: layer.name,
      current,
      className: 'cad-layer',
      testId: `cad-layer-${layer.name}`,
      // The check shows on the current layer's row only (app.css); every row's button makes its layer current.
      lead: <IconButton className="cad-layer-current" size="3xs" iconSize={13} icon={Check} label={t('makeCurrent')} aria-label={`${t('makeCurrent')} ${layer.name}`} disabled={!enabled('layer.setCurrent')} onClick={() => makeCurrent(layer.name)} data-testid={`cad-layer-${layer.name}-current`} />,
      label: (
        <>
          {/* The name is the row's own control: its double-click renames, not makes current. */}
          <span className="cad-layer-name" data-list-control="" title={t('renameHint')} onDoubleClick={() => { if (canSet && layer.name !== '0') setRenaming(layer.name) }} data-testid={`cad-layer-${layer.name}-name`}>
            {layer.name}
          </span>
          <span className="cad-layer-fill" title={t('makeCurrent')} data-testid={`cad-layer-${layer.name}-row`} />
        </>
      ),
      trailing: (
        <>
          <IconButton icon={layer.on ? Eye : EyeOff} label={t('on')} pressed={!layer.on} disabled={!canSet} onClick={() => void run('layer.set', { name: layer.name, on: !layer.on })} data-testid={`cad-layer-${layer.name}-on`} />
          <IconButton icon={layer.frozen ? Snowflake : Sun} label={t('freeze')} pressed={layer.frozen} disabled={!canSet || current} onClick={() => void run('layer.set', { name: layer.name, frozen: !layer.frozen })} />
          <IconButton icon={layer.locked ? Lock : LockOpen} label={t('lock')} pressed={layer.locked} disabled={!canSet} onClick={() => void run('layer.set', { name: layer.name, locked: !layer.locked })} data-testid={`cad-layer-${layer.name}-lock`} />
          <IconButton icon={Trash} label={t('deleteLayer')} disabled={!enabled('layer.delete')} onClick={() => remove(layer.name)} data-testid={`cad-layer-${layer.name}-delete`} />
        </>
      ),
      detail: details || said ? (
        <>
          {details ? <LayerDetailsLine layer={layer} details={details} described={described} /> : null}
          {said ? <div className="cad-layer-message" role="status" data-testid={`cad-layer-${layer.name}-message`}>{said}</div> : null}
        </>
      ) : undefined,
    }
  })
  return (
    <ListBox
      label={t('layers')}
      selection="none"
      rows={rows}
      onActivate={makeCurrent}
      renaming={renaming}
      renameLabel={t('renameLayer')}
      renameTestId={renaming ? `cad-layer-${renaming}-rename` : undefined}
      onRename={(name, text) => {
        setRenaming(null)
        focusDrawing()
        const next = text?.trim() ?? ''
        if (next && next !== name) void run('layer.set', { name, newName: next })
      }}
      // The row with the keyboard went (its layer deleted or renamed, by an agent say): the drawing
      // takes the keyboard, not the page.
      onFocusLost={focusDrawing}
      className="cad-layer-list"
      testId="cad-layer-list"
    />
  )
}

/**
 * The right panel (Tessera's Panel): Properties above, the drawing's layers below (a PanelSection),
 * each in its own part with its own scrolling, so the layer list stays where it is whatever is
 * selected. The ribbon's Layer Properties shows the panel and its layers, the drawing
 * menu's Properties its properties; the panel's own button closes it.
 */
export function LayersPanel({ info, focus, onClose }: { info: CadInfo; focus: { part: PanelPart; serial: number }; onClose: () => void }) {
  const { ask, enabled, t } = useKitEditor()
  const readOnly = useReadOnly()
  // The polyline vertex the Properties panel shows (from 0); a new selection starts at the first.
  const [vertex, setVertex] = useState(0)
  const selected = info.selectedObjects.map((object) => object.id).join(',')
  useEffect(() => setVertex(0), [selected])
  const described = useDescribed(info, vertex)
  const properties = useRef<HTMLDivElement>(null)
  const layers = useRef<HTMLDivElement>(null)
  // Both parts always show: the one asked for gets the keyboard's attention (its first field).
  useEffect(() => {
    if (!focus.serial) return
    const part = focus.part === 'layers' ? layers.current : properties.current
    part?.setAttribute('data-flash', String(focus.serial))
  }, [focus])
  return (
    <Panel
      side="right"
      className="cad-side"
      title={t('properties')}
      actions={<IconButton icon={Close} label={t('closePanel')} onClick={onClose} data-testid="cad-panel-close" />}
      bodyProps={{ className: 'cad-side-body' }}
      testId="cad-layers"
      data-part={focus.part}
    >
      <div className="cad-side-part cad-side-properties" ref={properties} data-testid="cad-panel-properties">
        <PropertiesPanel info={info} described={described} onVertex={setVertex} />
      </div>
      <div className="cad-side-part cad-side-layers" ref={layers} data-testid="cad-panel-layers">
        <PanelSection
          title={t('layers')}
          actions={readOnly ? undefined : <IconButton icon={Plus} label={t('newLayer')} disabled={!enabled('layer.add')} onClick={() => ask('layer.add', { current: true })} data-testid="cad-new-layer" />}
          testId="cad-layers-section"
        >
          <LayerList info={info} described={described} />
        </PanelSection>
      </div>
    </Panel>
  )
}
