import type { KitModuleManifest } from '@kition/base/editor'
import kit from '../../kit.json'

/** The commands that write only comment threads (kit.json `collaboration.comments.commands`): a commenter runs them. */
export const COMMENT_COMMANDS = ['comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'] as const

/** Comment commands on a thread or a comment of one: they hold the thread, `thread:<id>` (taken with the `comment` permission); a new thread takes none. */
const THREAD_COMMANDS = new Set<string>(['comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'])

type ListedThreads = { threads?: { id: string; comments?: { id: string }[] }[] }

/**
 * The lease a comment command takes, its thread's id (`thread:…`, as `comment.list` gives it): the
 * thread it names, or the one that holds the comment it names (`comment:…`), looked up in `list`.
 * Null for a new thread and a command that is no comment's; a comment no thread holds is refused,
 * for nothing of it can be held.
 */
export async function threadScope(command: string, params: Record<string, unknown> | undefined, list: () => Promise<ListedThreads | null>): Promise<string | null> {
  const id = params?.id
  if (!THREAD_COMMANDS.has(command) || typeof id !== 'string') return null
  if (id.startsWith('thread:')) return id
  const thread = (await list())?.threads?.find((thread) => thread.comments?.some((comment) => comment.id === id))
  if (!thread) throw new Error(`not-found: there is no comment ${id}`)
  return thread.id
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
    // Its fonts are files the kit brings (`resources.lock.json`), read once a drawing's text needs one.
    commentCommands: COMMENT_COMMANDS,
    sharedComments: true,
    // A DXF has no place for comments: the editor reads from kit.json `collaboration.comments.home`
    // that its comments part is their home.
    collaboration: kit.collaboration,
  }
  return manifest
}
