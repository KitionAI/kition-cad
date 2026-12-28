import { useState } from 'react'
import { CopyIcon as Copy, PencilIcon as Pencil, PlusIcon as Plus, SettingsIcon as Settings, TrashIcon as Trash } from '@kition/tessera/icons/react'
import { Button, ContextMenu, IconButton, MenuButton, MenuItem, MenuSeparator, useKitEditor } from '@kition/base/editor'
import { RibbonSplitArrow, Tabs } from '@kition/tessera/ui'
import { DRAFTING, type CadInfo, type DraftingMode } from './cad'
import { focusDrawing } from './keyboardHome'

/**
 * The running object snap modes the Osnap button's menu sets (OSMODE's bits), in the order of the
 * drafting settings' list: the bit, and its label.
 */
export const OBJECT_SNAPS: Array<{ bit: number; label: string }> = [
  { bit: 1, label: 'Endpoint' },
  { bit: 2, label: 'Midpoint' },
  { bit: 4, label: 'Center' },
  { bit: 1024, label: 'Geometric Center' },
  { bit: 8, label: 'Node' },
  { bit: 16, label: 'Quadrant' },
  { bit: 32, label: 'Intersection' },
  { bit: 4096, label: 'Extension' },
  { bit: 64, label: 'Insertion' },
  { bit: 128, label: 'Perpendicular' },
  { bit: 256, label: 'Tangent' },
  { bit: 512, label: 'Nearest' },
  { bit: 2048, label: 'Apparent Intersection' },
  { bit: 8192, label: 'Parallel' },
]
/** Every running object snap mode's bits together. */
const ALL_SNAPS = OBJECT_SNAPS.reduce((bits, mode) => bits | mode.bit, 0)
/** The increment angles the Polar button's menu offers (POLARANG), in degrees. */
export const POLAR_ANGLES = [90, 45, 30, 22.5, 18, 15, 10, 5]

/** The modes a read-only drawing shows: how it is displayed, not the drafting aids. */
const VIEWING_MODES: readonly DraftingMode[] = ['grid', 'lwdisplay', 'transparency']

/** Which status bar mode has a menu of its settings beside it. */
const MENUS: Partial<Record<DraftingMode, 'osnap' | 'polar'>> = { osnap: 'osnap', polar: 'polar' }

/**
 * The status bar's right end: Zoom Extents, then the drafting modes in CAD's order (Lineweight and
 * Transparency show the objects' lineweights and transparency on the canvas). Each mode's tooltip
 * names it and its key (F3, F8…); Osnap and Polar have a small arrow beside them that opens their
 * settings: the running object snap modes (checked ones on; choosing one turns object snaps on),
 * and polar tracking's increment angle. They run between and inside commands alike. The gear at the
 * end opens Drafting Settings. A read-only drawing shows Zoom Extents and the display modes only.
 */
export function DraftingStatus({ info, readOnly = false, onSettings }: { info: CadInfo; readOnly?: boolean; onSettings: () => void }) {
  const { run, enabled, phrase, t, byId } = useKitEditor()
  const tip = (command: string, fallback: string) => {
    const known = byId.get(command)
    const name = phrase(known?.title ?? fallback)
    return known?.shortcut ? `${name} (${known.shortcut})` : name
  }
  const osmode = info.drafting.osmode ?? 0
  const polarAngle = info.drafting.polarAngle ?? 90
  const setSnaps = (bits: number) => void run('drafting.objectSnap', { osmode: bits })
  const setAngle = async (angle: number) => {
    await run('variable.set', { name: 'POLARANG', value: angle })
    if (!info.drafting.polar) await run('drafting.polar', { on: true })
  }
  return (
    <span className="cad-drafting">
      <Button variant="ghost" size="3xs" className="cad-mode" title={t('zoomExtents')} disabled={!enabled('view.zoomToFit')} onClick={() => void run('view.zoomToFit', {})} data-testid="cad-status-zoom-extents">
        {t('zoomExtents')}
      </Button>
      {DRAFTING.filter((mode) => !readOnly || VIEWING_MODES.includes(mode.id)).map((mode) => (
        <span key={mode.id} className="cad-mode-pair">
          <Button
            variant="ghost"
            size="3xs"
            className="cad-mode"
            pressed={info.drafting[mode.id]}
            title={tip(mode.command, mode.label)}
            disabled={!enabled(mode.command)}
            onClick={() => void run(mode.command, { on: !info.drafting[mode.id] })}
            data-testid={`cad-mode-${mode.id}`}
          >
            {phrase(mode.label)}
          </Button>
          {MENUS[mode.id] === 'osnap' ? (
            <MenuButton
              align="end"
              placement="auto"
              trigger={({ open, toggle }) => (
                <RibbonSplitArrow label={phrase('Object Snap Settings')} open={open} disabled={!enabled('drafting.objectSnap')} onClick={toggle} data-testid="cad-mode-osnap-menu" />
              )}
            >
              {OBJECT_SNAPS.map((mode) => (
                <MenuItem key={mode.bit} label={phrase(mode.label)} checked={(osmode & mode.bit) !== 0} onSelect={() => setSnaps(osmode ^ mode.bit)} testId={`cad-osnap-mode-${mode.bit}`} />
              ))}
              <MenuSeparator />
              <MenuItem label={phrase('Select All')} onSelect={() => setSnaps(ALL_SNAPS)} testId="cad-osnap-mode-all" />
              <MenuItem label={phrase('Clear All')} onSelect={() => setSnaps(0)} testId="cad-osnap-mode-none" />
            </MenuButton>
          ) : MENUS[mode.id] === 'polar' ? (
            <MenuButton
              align="end"
              placement="auto"
              trigger={({ open, toggle }) => (
                <RibbonSplitArrow label={phrase('Polar Angle Settings')} open={open} disabled={!enabled('variable.set')} onClick={toggle} data-testid="cad-mode-polar-menu" />
              )}
            >
              {POLAR_ANGLES.map((angle) => (
                <MenuItem key={angle} label={`${angle}°`} checked={Math.abs(polarAngle - angle) < 1e-6} onSelect={() => void setAngle(angle)} testId={`cad-polar-angle-${angle}`} />
              ))}
            </MenuButton>
          ) : null}
        </span>
      ))}
      {readOnly ? null : <IconButton size="3xs" iconSize={13} icon={Settings} label={phrase('Drafting Settings')} onClick={onSettings} data-testid="cad-status-settings" />}
    </span>
  )
}

/** The characters a layout name may not hold (the engine's `layout.rename` refuses them too). */
const BAD_LAYOUT_CHARS = /[<>\/\\":;?*|,=`]|[\u0000-\u001f\u007f]/

/**
 * The status bar's left end: Tessera's compact Tabs, the Model tab and a tab per layout, in the
 * drawing's tab order, each titled with its name, and "+" after them for a new layout
 * (layout.add, as the reference's "+": the new tab is not shown yet). Choosing a tab shows that
 * space (layout.set, which ends a command running in the space left; the open tab chosen again does
 * nothing). A right-click on a tab (or the Context Menu key) opens its menu: New Layout, and for a
 * layout Rename (in place), Copy (layout.duplicate) and Delete (layout.delete; the drawing keeps one
 * layout at least, as the engine says). A double-click on a layout's tab renames it too; a name
 * the engine would refuse (taken, Model, a character it does not take) keeps the field open with
 * the reason; Enter renames with layout.rename, Escape leaves it. The keyboard goes back to the
 * drawing after a rename, as after any control (keyboardHome.ts). A read-only drawing's tabs only
 * switch: no "+", menu or rename.
 */
export function LayoutTabs({ info, readOnly = false, onSwitched }: { info: CadInfo; readOnly?: boolean; onSwitched: () => void }) {
  const { run, enabled, phrase, t } = useKitEditor()
  const spaces = info.layouts.length ? info.layouts : ['Model']
  const [menu, setMenu] = useState<{ x: number; y: number; name: string } | null>(null)
  const [renaming, setRenaming] = useState<string | null>(null)
  const changed = () => onSwitched()
  const open = spaces.find((name) => name.toLowerCase() === info.space.toLowerCase()) ?? null
  const shown = (name: string) => (name === 'Model' ? phrase('Model') : name)
  const startRename = (name: string) => { if (!readOnly && name !== 'Model' && enabled('layout.rename')) setRenaming(name) }
  const problem = (from: string, text: string) => {
    const name = text.trim()
    if (!name || name === from) return null
    if (name.toLowerCase() === 'model') return t('layoutName.reserved')
    if (BAD_LAYOUT_CHARS.test(name)) return t('layoutName.chars')
    if (spaces.some((other) => other !== from && other.toLowerCase() === name.toLowerCase())) return t('layoutName.taken', { name })
    return null
  }
  const layout = menu && menu.name !== 'Model' ? menu.name : null
  return (
    <span className="cad-layout-bar">
      <Tabs
        size="3xs"
        label={phrase('Layout')}
        className="cad-layout-tabs"
        testId="cad-layout-tabs"
        items={spaces.map((name) => ({ key: name, label: shown(name), text: name, title: shown(name), testId: `cad-layout-${name}`, disabled: name !== open && !enabled('layout.set') }))}
        activeKey={open}
        onChange={(name) => void run('layout.set', { name }).then(onSwitched)}
        onReselect={() => undefined}
        onContextMenu={readOnly ? undefined : (name, event) => {
          const box = event.currentTarget.getBoundingClientRect()
          setMenu('clientX' in event ? { x: event.clientX, y: event.clientY, name } : { x: box.left, y: box.bottom, name })
        }}
        onRenameRequest={startRename}
        renaming={renaming}
        renameLabel={phrase('Rename Layout')}
        renameTestId="cad-layout-rename"
        renameMaxLength={255}
        renameCheck={problem}
        renameFocus="none"
        onRename={(from, to) => {
          setRenaming(null)
          focusDrawing()
          const name = to?.trim() ?? ''
          if (name && name !== from) void run('layout.rename', { from, to: name }).then(changed)
        }}
        extra={readOnly ? undefined : <IconButton size="3xs" iconSize={13} icon={Plus} label={phrase('New Layout')} disabled={!enabled('layout.add')} onClick={() => void run('layout.add', {}).then(changed)} data-testid="cad-layout-new" />}
      />
      <ContextMenu at={menu} onClose={() => setMenu(null)} label={phrase('Layout')} testId="cad-layout-menu">
        <MenuItem icon={Plus} label={phrase('New Layout')} disabled={!enabled('layout.add')} onSelect={() => void run('layout.add', {}).then(changed)} testId="cad-layout-menu-new" />
        {layout ? (
          <>
            <MenuSeparator />
            <MenuItem icon={Pencil} label={phrase('Rename Layout')} disabled={!enabled('layout.rename')} onSelect={() => startRename(layout)} testId="cad-layout-menu-rename" />
            <MenuItem icon={Copy} label={phrase('Copy Layout')} disabled={!enabled('layout.duplicate')} onSelect={() => void run('layout.duplicate', { from: layout }).then(changed)} testId="cad-layout-menu-copy" />
            <MenuItem icon={Trash} label={phrase('Delete Layout')} disabled={!enabled('layout.delete') || info.layouts.length <= 2} onSelect={() => void run('layout.delete', { name: layout }).then(changed)} testId="cad-layout-menu-delete" />
          </>
        ) : null}
      </ContextMenu>
    </span>
  )
}
