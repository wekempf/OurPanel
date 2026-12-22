import { BoardSave, type SaveFailure } from './board-save.ts'
import { InvalidBoard, loadBoard } from './board-storage.ts'
import type { Drawing } from './drawing.ts'

export function openEditor(root: HTMLElement, signal: AbortSignal,
  present: (drawing: Drawing, editor?: BoardSave) => void, finish: () => void) {
  const status = root.querySelector<HTMLElement>('.temporary')!
  const retry = document.createElement('button')
  retry.textContent = 'Retry'
  retry.type = 'button'
  status.className = 'board-status'
  status.setAttribute('role', 'status')
  function message(text: string, action?: () => void) {
    status.replaceChildren(text)
    if (action) {
      retry.onclick = action
      status.append(' ', retry)
    }
  }
  function report(error?: SaveFailure) {
    if (error === 'conflict') message('Another copy changed. Your marks are still here but cannot overwrite it.')
    else if (error) message(error === 'retrying' ? 'Not saved · Retrying' : 'Not saved · Check device storage', () => editor?.retry())
    else message('')
  }
  let editor: BoardSave | undefined
  let leaving = false
  let failed = false
  const stop = new AbortController()
  function close() {
    stop.abort()
    editor?.close()
  }
  signal.addEventListener('abort', close, { once: true })
  window.addEventListener('pagehide', close, { signal })
  window.addEventListener('pageshow', event => { if (event.persisted) location.reload() }, { signal })
  window.addEventListener('beforeunload', event => {
    if (!editor?.dirty) return
    event.preventDefault()
    event.returnValue = true
  }, { signal })
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) finish()
  }, { signal })
  document.addEventListener('click', event => {
    const link = event.target instanceof Element ? event.target.closest('a[href]') : null
    if (!(link instanceof HTMLAnchorElement) || !editor || event.defaultPrevented) return
    event.preventDefault()
    event.stopImmediatePropagation()
    if (leaving) return
    leaving = true
    finish()
    root.inert = true
    void editor.flush().then(saved => {
      if (stop.signal.aborted) return
      if (saved) location.assign(link.href)
      else {
        leaving = false
        root.inert = false
        status.scrollIntoView({ block: 'nearest' })
      }
    })
  }, { capture: true, signal })

  async function connect() {
    message('Opening board…')
    failed = false
    try {
      if (!navigator.locks) {
        message('This browser cannot safely edit the board.')
        return
      }
      const snapshot = await loadBoard()
      if (stop.signal.aborted) return
      present(snapshot.drawing)
      message('Read only · Waiting for the other tab to close')
      await navigator.locks.request('ourpanel.whiteboard', { signal: stop.signal }, async () => {
        // The previous editor may have committed while this tab was waiting.
        const current = await loadBoard()
        if (stop.signal.aborted) return
        editor = new BoardSave(current.drawing, current.revision, report)
        present(current.drawing, editor)
        message('')
        void navigator.storage?.persist?.().catch(() => false)
        await new Promise<void>(resolve => stop.signal.addEventListener('abort', () => resolve(), { once: true }))
      })
    } catch (reason) {
      if (stop.signal.aborted || failed) return
      failed = true
      message(reason instanceof InvalidBoard ? 'Cannot read this board. Saved data was left untouched.' : 'Cannot open device storage.', connect)
    }
  }
  void connect()
}
