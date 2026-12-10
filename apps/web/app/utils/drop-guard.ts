type DropEvent = Pick<DragEvent, 'type' | 'dataTransfer' | 'defaultPrevented' | 'preventDefault'>

/**
 * A file dragged over or dropped where no handler took it (the sidebar, the top bar, an empty
 * page): the browser would open it in place of the app. Taken here, with a "no drop" cursor.
 * Runs on `window` after every handler (bubbling): the editor's drop, the tree's row drag and
 * a board's card drag have taken theirs already (`defaultPrevented`), or carry no file.
 */
export function guardFileDrop(event: DropEvent): void {
  const types = event.dataTransfer?.types
  if (event.defaultPrevented || !types || !Array.from(types).includes('Files')) return
  event.preventDefault()
  if (event.type === 'dragover') event.dataTransfer!.dropEffect = 'none'
}
