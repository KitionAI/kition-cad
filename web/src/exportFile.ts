/**
 * File › Export...: the engine draws the file (`file.export` without `path`, answered as base64
 * `data`) and the host writes it as a new file beside the drawing (`host.exportFile`). The editor
 * runs in the host's page, where it cannot write files itself; only the host's answer says the file
 * was written, and the path it answers is the one the host chose (it never replaces a file).
 */
import { toast, type Strings } from '@kition/sdk/editor'

/** What the export needs of the host connection. */
export type ExportHost = {
  init: { document: { path: string; name: string } }
  exportFile: (path: string, bytes: Uint8Array) => Promise<string>
}

/** What `file.export` answers without `path`. */
type ExportAnswer = { format?: unknown; data?: unknown; path?: unknown }

/** The new file's workspace path: in the drawing's folder, named after the drawing. */
export function exportPath(documentPath: string, documentName: string, extension: string): string {
  const folder = documentPath.includes('/') ? documentPath.slice(0, documentPath.lastIndexOf('/') + 1) : ''
  const own = documentName || documentPath.slice(documentPath.lastIndexOf('/') + 1)
  const stem = own.replace(/\.[^.]+$/, '').replace(/[\\/:*?"<>|]/g, '_').trim() || 'Drawing'
  return `${folder}${stem}.${extension}`
}

/** The file's bytes from the engine's base64. */
function decodeBase64(text: string): Uint8Array {
  const binary = atob(text)
  const bytes = new Uint8Array(binary.length)
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index)
  return bytes
}

/**
 * The parameters the parameters dialog gives `file.export`, without the unticked boxes: the dialog
 * sends `false` for every box left alone, which would turn off a PDF's fit and lineweights and be
 * refused for SVG and PNG (they apply to PDF only); left out, the page setup's own values apply.
 */
function exportParams(params: Record<string, unknown> | undefined): Record<string, unknown> | undefined {
  return params && Object.fromEntries(Object.entries(params).filter(([, value]) => value !== false))
}

/**
 * Wraps the session's `run`: a `file.export` the person runs writes the answered file through the
 * host and shows "Exported {name}" or "Export failed: {reason}"; every other command runs as it is.
 */
export function withExport<A extends unknown[]>(
  run: (command: string, params?: Record<string, unknown>, ...rest: A) => Promise<string | null>,
  host: ExportHost,
  t: Strings,
): (command: string, params?: Record<string, unknown>, ...rest: A) => Promise<string | null> {
  return async (command, params, ...rest) => {
    if (command !== 'file.export') return run(command, params, ...rest)
    try {
      const text = await run(command, exportParams(params), ...rest)
      const answer = (text ? JSON.parse(text) : null) as ExportAnswer | null
      if (!answer || typeof answer.path === 'string') return text
      if (typeof answer.data !== 'string' || typeof answer.format !== 'string') throw new Error('the engine answered no file')
      const { path, name } = host.init.document
      const written = await host.exportFile(exportPath(path, name, answer.format), decodeBase64(answer.data))
      toast('success', t('exported', { name: written.slice(written.lastIndexOf('/') + 1) }))
      return text
    } catch (error) {
      toast('error', t('exportFailed', { reason: error instanceof Error ? error.message : String(error) }))
      return null
    }
  }
}
