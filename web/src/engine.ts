import type { KitModuleManifest } from '@kition/sdk/editor'
import kit from '../../kit.json'

/** The font files under `fonts/`, in the order the engine gets them. */
const LAZY_FONTS = ['droid-sans-fallback/DroidSansFallbackFull.ttf', 'nanum-gothic/NanumGothic-Regular.ttf']

/** The commands that write only comment threads (kit.json `collaboration.comments.commands`): a commenter runs them. */
export const COMMENT_COMMANDS = ['comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'] as const

/** Comment commands that may name a thread: they hold it, `thread:<id>` (taken with the `comment` permission); a new thread takes none. */
const THREAD_COMMANDS = new Set<string>(['comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'])

/**
 * The lease a comment command takes, or null (a new thread, a command that is no comment's, or one
 * comment named by its `comment:…` id, which its author alone changes). The shared comment
 * commands name a thread by its `thread:…` id, which is the lease's scope.
 */
export function threadScope(command: string, params: Record<string, unknown> | undefined): string | null {
  return THREAD_COMMANDS.has(command) && typeof params?.id === 'string' && params.id.startsWith('thread:') ? params.id : null
}

/** The engine, from this package's own folder. */
export function engineManifest(): KitModuleManifest {
  // The comment commands are kition-sdk's shared ones (kit.json `collaboration.comments.shared`):
  // the editor names a comment by its own `comment:…` id (`sharedComments`).
  const manifest = {
    kitId: 'kit.cad',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_cad_kit',
    documentClass: 'CadDocument',
    commentCommands: COMMENT_COMMANDS,
    sharedComments: true,
    // Chinese and Korean faces (and signs such as ² and ×), given to the engine once a drawing has
    // a character it cannot draw: a web build has no installed fonts (scripts/build-engine.sh).
    lazyFonts: LAZY_FONTS.map((file) => new URL(`./fonts/${file}`, document.baseURI).href),
    // A DXF has no place for comments: the editor reads from kit.json `collaboration.comments.home`
    // that its comments part is their home.
    collaboration: kit.collaboration,
  }
  return manifest
}
