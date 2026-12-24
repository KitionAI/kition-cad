import type { KitModuleManifest } from '@kition/sdk/editor'
import kit from '../../kit.json'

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
    // The engine names the files a drawing's text needs (engine contract E9c).
    packageFonts: new URL('./fonts/', document.baseURI).href,
    commentCommands: COMMENT_COMMANDS,
    sharedComments: true,
    // A DXF has no place for comments: the editor reads from kit.json `collaboration.comments.home`
    // that its comments part is their home.
    collaboration: kit.collaboration,
  }
  return manifest
}
