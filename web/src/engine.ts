import type { KitModuleManifest } from '@kition/sdk/editor'

/** The commands that write only comment threads (kit.json `collaboration.comments.commands`): a commenter runs them. */
export const COMMENT_COMMANDS = ['comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'] as const

/** Comment commands on a thread: they hold `thread:<id>` (taken with the `comment` permission); a new thread takes none. */
const THREAD_COMMANDS = new Set<string>(['comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'])

/** The lease a comment command takes, or null (a new thread, a command that is no comment's). */
export function threadScope(command: string, params: Record<string, unknown> | undefined): string | null {
  return THREAD_COMMANDS.has(command) && typeof params?.id === 'string' ? `thread:${params.id}` : null
}

/** The engine, from this package's own folder. */
export function engineManifest(): KitModuleManifest {
  return {
    kitId: 'kit.cad',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_cad_kit',
    documentClass: 'CadDocument',
    commentCommands: COMMENT_COMMANDS,
  }
}
