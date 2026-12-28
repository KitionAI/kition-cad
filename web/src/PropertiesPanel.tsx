import { useCallback, useEffect, useState } from 'react'
import { ChevronLeftIcon, ChevronRightIcon } from '@kition/tessera/icons/react'
import { Button, ColorPicker, Dialog, IconButton, Select, TextInput, Textarea, parseHex, rgbToHex, useKitEditor, useReadOnly, type RGB } from '@kition/base/editor'
import { NumberField } from '@kition/tessera/ui'
import { kindLabel, type CadInfo } from './cad'
import { optionKey, useDescribed, useRowWriter, type Described, type PropertyRow, type RowOption } from './properties'

/** The Properties panel's groups, in order. */
const GROUPS = ['General', 'Geometry', 'Text', 'Pattern', 'Misc']

/** A row's label as a test id part: `Center X` is `Center-X`. */
const dashed = (text: string) => text.replace(/\s+/g, '-')

/**
 * What a row shows: the text just written until the engine's answer replaces it (so the field does
 * not show the old value in between), else the engine's own text.
 */
function usePending(shown: string) {
  const [pending, setPending] = useState<string | null>(null)
  useEffect(() => setPending(null), [shown])
  return [pending ?? shown, setPending] as const
}

/**
 * Keys a row's field keeps from the page: Escape gives the shown value back here and must not also
 * cancel the command or clear the selection.
 */
const keepEscape = (event: React.KeyboardEvent) => { if (event.key === 'Escape') event.stopPropagation() }

/**
 * A number row: Tessera's NumberField showing the engine's own text (the value rounded as the
 * drawing's units show it). A typed value may be arithmetic, feet and inches or carry a unit: the
 * engine reads it (`parse`, asynchronous), so `2*3` Enter writes 6. Enter, Tab and leaving the
 * field write it, Escape gives the shown value back; a value that does not read, or not
 * above zero where it must be, is given back too. The written value shows until the engine's
 * answer replaces it. The row's own label names it (no lead); the arrows step by 1.
 */
function NumberRow({ row, disabled }: { row: PropertyRow; disabled: boolean }) {
  const { phrase } = useKitEditor()
  const { write, parse } = useRowWriter()
  const value = typeof row.value === 'number' && !row.varies ? row.value : null
  return (
    <NumberField
      size="2xs"
      width="100%"
      lead={false}
      label={phrase(row.label)}
      value={value}
      mixed={row.varies}
      mixedLabel={phrase('*Varies*')}
      // Every digit the engine reads is kept (the field's own rounding would follow its step).
      precision={15}
      format={(next) => (next === value ? row.display : String(next))}
      parse={async (text) => {
        const read = text.trim() ? await parse(text, row.unit) : null
        return read == null || (row.positive && read <= 0) ? null : read
      }}
      disabled={disabled}
      // Not the write's promise: the engine's description answers after it, and until then the
      // field keeps showing what was written (at most a second, then the engine's value wins).
      onChange={(next, final) => { if (final) void write(row, next) }}
      onKeyDown={keepEscape}
      testId={`cad-property-field-${dashed(row.key)}`}
      inputTestId={`cad-property-${dashed(row.key)}`}
    />
  )
}

/** A typed number as the dialogs read it: a plain finite number, none for an empty box. */
export const plainNumber = (text: string): number | null => {
  const value = text.trim() === '' ? NaN : Number(text)
  return Number.isFinite(value) ? value : null
}

/**
 * The number fields of a dialog that hold an entry that does not read while it is typed: OK is
 * disabled while there is one (`bad`); `mark(key, bad)` is a field's `onBad`.
 */
export function useBadEntries() {
  const [bad, setBad] = useState<ReadonlySet<string>>(() => new Set())
  const mark = useCallback((key: string, now: boolean) => setBad((was) => {
    if (was.has(key) === now) return was
    const next = new Set(was)
    if (now) next.add(key)
    else next.delete(key)
    return next
  }), [])
  return [bad.size > 0, mark] as const
}

/**
 * A number field of a dialog (Hatch, Insert, Drafting Settings): Tessera's NumberField, named by
 * the row's own label. `read` says what a typed text means (none: it does not read). While it is
 * typed the dialog hears each entry that reads at once (`onValue`, so OK and Enter take it) and
 * whether the one typed does not (`onBad`: OK is disabled and the field is marked). Leaving it with
 * such a text puts the last good value back. Enter runs the dialog's OK (`onEnter`).
 */
export function DialogNumber({ label, value, read, onValue, onBad, onEnter, disabled, testId }: { label: string; value: number | null; read: (text: string) => number | null; onValue: (value: number) => void; onBad: (bad: boolean) => void; onEnter: () => void; disabled?: boolean; testId: string }) {
  return (
    <NumberField
      size="xs"
      width="100%"
      lead={false}
      label={label}
      value={value}
      precision={15}
      parse={read}
      markInvalid
      disabled={disabled}
      onEntry={(entry) => {
        if (entry.value != null) onValue(entry.value)
        onBad(entry.value == null)
      }}
      onChange={(next, final) => { if (final) onValue(next) }}
      onKeyDown={(event) => { if (event.key === 'Enter' && !event.nativeEvent.isComposing) onEnter() }}
      testId={`${testId}-field`}
      inputTestId={testId}
    />
  )
}

/** A text row (contents, a dimension's text override): Enter or leaving it writes it; several lines take Ctrl+Enter. */
function TextRow({ row, disabled }: { row: PropertyRow; disabled: boolean }) {
  const { phrase } = useKitEditor()
  const { write } = useRowWriter()
  const value = typeof row.value === 'string' ? row.value : ''
  const [shown, setPending] = usePending(value)
  const commit = (text: string) => {
    if (text === shown || (row.varies && !text)) return
    setPending(text)
    void write(row, text)
  }
  const label = phrase(row.label)
  const placeholder = row.varies ? phrase('*Varies*') : undefined
  const testId = `cad-property-${dashed(row.key)}`
  if (!value.includes('\n')) {
    return <TextInput size="2xs" aria-label={label} placeholder={placeholder} disabled={disabled} value={shown} onCommit={commit} onKeyDown={keepEscape} data-testid={testId} />
  }
  return <ParagraphsRow label={label} placeholder={placeholder} disabled={disabled} value={shown} onCommit={commit} testId={testId} />
}

/** Several lines of text: Ctrl or Cmd+Enter and leaving it write it, Escape gives the text back. */
function ParagraphsRow({ label, placeholder, disabled, value, onCommit, testId }: { label: string; placeholder?: string; disabled: boolean; value: string; onCommit: (text: string) => void; testId: string }) {
  const [draft, setDraft] = useState(value)
  useEffect(() => setDraft(value), [value])
  return (
    <Textarea
      size="2xs"
      rows={3}
      aria-label={label}
      placeholder={placeholder}
      disabled={disabled}
      value={draft}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={() => onCommit(draft)}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return
        if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) { event.preventDefault(); onCommit(draft) }
        if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); setDraft(value) }
      }}
      data-testid={testId}
    />
  )
}

/** "Select Color…": the colour picker, giving a true colour as commands take it (`{ rgb: '#RRGGBB' }`). */
export function ColorDialog({ initial, onPick, onClose }: { initial: string | undefined; onPick: (color: { rgb: string }) => void; onClose: () => void }) {
  const { phrase } = useKitEditor()
  const [rgb, setRgb] = useState<RGB>(parseHex(initial ?? '') ?? [255, 255, 255])
  return (
    <Dialog
      title={phrase('Select Color')}
      onClose={onClose}
      testId="cad-color-dialog"
      actions={<>
        <Button variant="secondary" onClick={onClose}>{phrase('Cancel')}</Button>
        <Button variant="primary" onClick={() => { onPick({ rgb: rgbToHex(rgb).toUpperCase() }); onClose() }} data-testid="cad-color-dialog-ok">{phrase('OK')}</Button>
      </>}
    >
      <ColorPicker value={rgb} onChange={(next) => setRgb(next)} testId="cad-color-picker" />
      <div className="cad-color-value"><span className="cad-swatch" style={{ background: rgbToHex(rgb) }} />{rgb.join(', ')}</div>
    </Dialog>
  )
}

/** The value a "Select Color…" choice stands for in a colour `<select>`. */
export const PICK_COLOR = '\u0000pick'

/**
 * A choice row as a `<select>`: the choices the engine gives (a colour's swatch beside it); where
 * the objects disagree an empty choice shows "*Varies*". A library linetype not loaded yet loads
 * first; a colour row offers "Select Color…" for a true colour.
 */
function ChoiceRow({ row, disabled, testId, ariaLabel }: { row: PropertyRow; disabled: boolean; testId: string; ariaLabel: string }) {
  const { phrase, run } = useKitEditor()
  const { write } = useRowWriter()
  const [picking, setPicking] = useState(false)
  const options: RowOption[] = row.options ?? []
  const current = optionKey(row.value)
  const known = options.some((option) => optionKey(option.value) === current)
  const choose = async (key: string) => {
    if (key === PICK_COLOR) { setPicking(true); return }
    const option = options.find((item) => optionKey(item.value) === key)
    if (!option) return
    if (option.load) await run('property.linetype', { load: option.value })
    await write(row, option.value)
  }
  const loaded = options.filter((option) => !option.load)
  const library = options.filter((option) => option.load)
  return (
    <span className="cad-choice">
      {row.kind === 'color' && <span className="cad-swatch" style={{ background: row.rgb ?? 'transparent' }} data-testid={`${testId}-swatch`} />}
      <Select size="2xs" aria-label={ariaLabel} value={row.varies ? '' : current} disabled={disabled} onChange={(event) => void choose(event.target.value)} data-testid={testId}>
        {row.varies && <option value="" disabled>{row.key === 'layer' ? phrase('Multiple layers') : phrase('*Varies*')}</option>}
        {!row.varies && !known && <option value={current}>{row.display}</option>}
        {loaded.map((option) => <option key={optionKey(option.value)} value={optionKey(option.value)}>{phrase(option.label)}</option>)}
        {library.length ? <optgroup label={phrase('Load')}>{library.map((option) => <option key={optionKey(option.value)} value={optionKey(option.value)}>{option.label}</option>)}</optgroup> : null}
        {row.kind === 'color' && <option value={PICK_COLOR}>{phrase('Select Color...')}</option>}
      </Select>
      {picking && <ColorDialog initial={row.rgb} onPick={(color) => void write(row, color)} onClose={() => setPicking(false)} />}
    </span>
  )
}

/**
 * A polyline's current vertex (counted from 1) with buttons to the one before and after, as CAD's
 * panel steps through them; the Vertex X and Y rows below show and move that vertex.
 */
function VertexRow({ row, count, onVertex }: { row: PropertyRow; count: number; onVertex: (index: number) => void }) {
  const { phrase } = useKitEditor()
  const current = typeof row.value === 'number' ? row.value : 1
  const go = (next: number) => onVertex(Math.max(0, Math.min(count - 1, next - 1)))
  return (
    <span className="cad-vertex" role="group" aria-label={phrase(row.label)}>
      <IconButton size="2xs" iconSize={14} icon={ChevronLeftIcon} label={phrase('Previous vertex')} disabled={row.varies || current <= 1} onClick={() => go(current - 1)} data-testid="cad-property-vertex-previous" />
      <span className="cad-vertex-number" data-testid="cad-property-currentVertex">{row.varies ? phrase('*Varies*') : row.display}</span>
      <IconButton size="2xs" iconSize={14} icon={ChevronRightIcon} label={phrase('Next vertex')} disabled={row.varies || current >= count} onClick={() => go(current + 1)} data-testid="cad-property-vertex-next" />
    </span>
  )
}

/** A row's value as text, for a read-only drawing (a colour with its swatch). */
function PlainValue({ row }: { row: PropertyRow }) {
  const { phrase } = useKitEditor()
  const text = row.varies ? phrase(row.key === 'layer' ? 'Multiple layers' : '*Varies*') : row.kind === 'color' || row.kind === 'choice' ? phrase(row.display) : row.display
  return (
    <span className="cad-choice cad-property-value" data-testid={`cad-property-${dashed(row.key)}`}>
      {row.kind === 'color' && !row.varies ? <span className="cad-swatch" style={{ background: row.rgb ?? 'transparent' }} /> : null}
      {text}
    </span>
  )
}

function Row({ row, locked, vertices, onVertex }: { row: PropertyRow; locked: boolean; vertices: number; onVertex: (index: number) => void }) {
  const { phrase, enabled } = useKitEditor()
  const readOnly = useReadOnly()
  const disabled = locked || !row.editable || !row.write || !enabled(row.write.command)
  const label = phrase(row.label)
  const field = (() => {
    if (row.key === 'currentVertex') return <VertexRow row={row} count={vertices} onVertex={onVertex} />
    if (readOnly) return <PlainValue row={row} />
    switch (row.kind) {
      case 'number':
        return <NumberRow row={row} disabled={disabled} />
      case 'text':
        return <TextRow row={row} disabled={disabled} />
      default:
        // The layer keeps the test id and name it had before the panel described everything.
        return row.key === 'layer'
          ? <ChoiceRow row={row} disabled={disabled} testId="cad-selection-layer" ariaLabel={phrase('Object layer')} />
          : <ChoiceRow row={row} disabled={disabled} testId={`cad-property-${dashed(row.key)}`} ariaLabel={label} />
    }
  })()
  // The vertex buttons are not in a label (a click on its text would press the first of them).
  if (row.key === 'currentVertex' || readOnly) return <div className="cad-property" data-testid={`cad-property-row-${dashed(row.key)}`}><span title={label}>{label}</span>{field}</div>
  return <label className="cad-property" data-testid={`cad-property-row-${dashed(row.key)}`}><span title={label}>{label}</span>{field}</label>
}

/**
 * The Properties panel: every general property and each kind's own, rounded as the
 * drawing's units show them, "*Varies*" where several objects disagree; with nothing selected the
 * current properties new objects get, which may be changed here too. A read-only drawing shows
 * the selection's values as text, and nothing with nothing selected (there is nothing to draw).
 */
export function PropertiesPanel({ info, described, onVertex }: { info: CadInfo; described: Described | null; onVertex: (index: number) => void }) {
  const { t, phrase } = useKitEditor()
  const readOnly = useReadOnly()
  const objects = info.selectedObjects
  const type = objects.length && objects.every((object) => object.kind === objects[0].kind) ? kindLabel(objects[0].kind) : 'Multiple types'
  // The description follows the selection; until it has, nothing stale shows.
  const fresh = described && (described.current ? objects.length === 0 : described.count === objects.length)
  const rows = fresh && !(readOnly && described.current) ? described.rows : []
  const count = rows.find((row) => row.key === 'vertices')?.value
  const vertices = typeof count === 'number' ? count : 0
  return (
    <div className="cad-properties" data-testid="cad-selection-properties">
      <div className="cad-properties-title">
        <span>{info.selection ? t('selected', { count: info.selection }) : readOnly ? t('nothingSelected') : phrase('Current properties')}</span>
        {objects.length ? <span className="kui-muted" data-testid="cad-selection-type">{phrase(type)}</span> : null}
      </div>
      {GROUPS.map((group) => {
        const own = rows.filter((row) => row.group === group)
        if (!own.length) return null
        return (
          <section key={group} className="cad-property-group" data-testid={`cad-property-group-${group}`}>
            <div className="cad-property-group-title">{phrase(group)}</div>
            {own.map((row) => <Row key={row.key} row={row} locked={described?.locked ?? false} vertices={vertices} onVertex={onVertex} />)}
          </section>
        )
      })}
    </div>
  )
}
