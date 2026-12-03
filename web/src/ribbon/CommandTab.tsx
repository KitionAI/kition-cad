import { COMMAND_FALLBACK_ICON, CommandButton, RibbonButton, commandGroups, commandIcon, useKitEditor, useReadOnly, useUi, type IconComponent, type KitCommand } from '@kition/sdk/editor'
import { startsPrompt, useCatalog, useStartCommand } from '../commands'
import { FitGroup } from './FitGroup'

/** How many of a menu group's commands a compact group shows before More (two columns with it). */
const COMPACT_SHOWN = 5

/**
 * A ribbon button for a command that asks for its input in prompts: it starts them on the command
 * line, as CAD's buttons do, instead of running the command's JSON form or opening its parameters
 * dialog. Test id and UI id as the shared `CommandButton`'s.
 */
export function PromptButton({ command, icon, label, size = 'small', primary, lineLabel }: { command: string; icon?: IconComponent; label?: string; size?: 'large' | 'small' | 'icon'; primary?: boolean; lineLabel?: boolean }) {
  const editor = useKitEditor()
  const ui = useUi()
  const start = useStartCommand()
  const state = ui.state(`command:${command}`)
  if (state.hidden) return null
  const known = editor.byId.get(command)
  return (
    <RibbonButton
      icon={icon ?? (known ? commandIcon(known) : undefined)}
      label={label ?? editor.phrase(known?.title ?? command)}
      size={size}
      primary={primary}
      lineLabel={lineLabel}
      disabled={!editor.enabled(command) || !editor.enabled('command.runLine') || state.disabled}
      onClick={() => { if (!state.denied) start(command) }}
      onContextMenu={ui.offerHide ? (event) => { event.preventDefault(); ui.offerHide?.(`command:${command}`, event.clientX, event.clientY) } : undefined}
      data-testid={`${editor.testId}-cmd-${command}`}
      data-kit-ui-id={`command:${command}`}
    />
  )
}

/** One of a menu tab's commands: its prompts when it has them, else as the shared button runs it (a title ending in … asks its parameters first); Hatch… its dialog. */
function MenuCommand({ command, primary, onHatch, onDraftingSettings }: { command: KitCommand; primary: boolean; onHatch?: () => void; onDraftingSettings?: () => void }) {
  const catalog = useCatalog()
  const editor = useKitEditor()
  const readOnly = useReadOnly()
  const icon = commandIcon(command)
  // Tools › Drafting Settings... opens the editor's own dialog (DraftingSettings.tsx).
  const dialog = command.id === 'hatch.add' ? onHatch : command.id === 'drafting.settings' ? onDraftingSettings : undefined
  if (dialog) {
    return (
      <RibbonButton
        icon={icon}
        label={editor.phrase(command.title)}
        size="small"
        primary={primary}
        lineLabel={icon === COMMAND_FALLBACK_ICON}
        disabled={!editor.enabled(command.id) || !editor.enabled('command.runLine')}
        onClick={dialog}
        data-testid={`${editor.testId}-cmd-${command.id}`}
        data-kit-ui-id={`command:${command.id}`}
      />
    )
  }
  // A read-only drawing has no command line: what it offers (Copy) runs on the selection.
  if (!readOnly && startsPrompt(catalog.byId.get(command.id))) return <PromptButton command={command.id} icon={icon} primary={primary} lineLabel={icon === COMMAND_FALLBACK_ICON} />
  // A title ending in an ellipsis promises a dialog: its parameters are asked before it runs, even
  // where none is marked required (Insert › Block... ran bare and failed; regression
  // issue-dialog-commands-run-bare).
  return <CommandButton command={command.id} icon={icon} primary={primary} lineLabel={icon === COMMAND_FALLBACK_ICON} ask={/(\.\.\.|…)\s*$/.test(command.title)} />
}

/**
 * A ribbon tab of the engine's menu `menu`, grouped by its second menu segment as kit-editor's
 * `CommandTab` groups it, where a command that asks for its input in prompts starts them
 * ([`PromptButton`]). `primary` lists the commands Single line's row shows.
 */
export function CadCommandTab({ menu, exclude = [], primary = [], onHatch, onDraftingSettings }: { menu: string; exclude?: readonly string[]; primary?: readonly string[]; onHatch?: () => void; onDraftingSettings?: () => void }) {
  const { commands, phrase } = useKitEditor()
  const groups = commandGroups(commands.filter((command) => !exclude.includes(command.id)), [menu])
  return (
    <>
      {[...groups].map(([name, { path, items }], index) => {
        const button = (command: KitCommand) => <MenuCommand key={command.id} command={command} primary={primary.includes(command.id)} onHatch={onHatch} onDraftingSettings={onDraftingSettings} />
        // Short of room: the tab's first group shows its first commands with their labels and the
        // rest under More; the others become one labelled button each, from the last (FitGroup).
        const kept = items.length > COMPACT_SHOWN + 1 ? COMPACT_SHOWN : items.length
        return (
          <FitGroup key={name} id={`menu:${path}`} label={phrase(name)} icon={items[0] ? commandIcon(items[0]) : undefined} name={path.replace(/[^A-Za-z0-9]+/g, '-')} collapse={index > 0} shown={items.slice(0, kept).map(button)} more={items.slice(kept).map(button)}>
            <div className="kui-command-grid">{items.map(button)}</div>
          </FitGroup>
        )
      })}
    </>
  )
}
