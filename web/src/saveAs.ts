/**
 * File › Save as Kition Drawing: a drawing opened from a DXF (an exchange file) is written as the
 * kit's own `.kcad` beside it, and the host opens that in the tab, where the person goes on.
 */

/** Whether the file open is not a Kition drawing (`.kcad`): a DXF, or a file of another program. */
export function otherFormat(path: string) {
  return !!path && !path.toLowerCase().endsWith('.kcad')
}

/** Where Save as Kition Drawing writes: beside the file, its name with `.kcad`. */
export function drawingPathFor(path: string, name: string) {
  const folder = path.includes('/') ? path.slice(0, path.lastIndexOf('/') + 1) : ''
  const base = (name || path.slice(path.lastIndexOf('/') + 1)).replace(/\.[^./]+$/, '') || 'Drawing'
  return `${folder}${base}.kcad`
}
