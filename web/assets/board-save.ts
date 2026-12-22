import { BoardChanged, InvalidBoard, saveBoard } from './board-storage.ts'
import type { Drawing } from './drawing.ts'

export type SaveFailure = 'retrying' | 'blocked' | 'conflict'
const delays = [2000, 5000, 15000, 30000, 60000]

function failure(reason: unknown): SaveFailure {
  if (reason instanceof BoardChanged) return 'conflict'
  if (reason instanceof InvalidBoard) return 'blocked'
  if (reason instanceof DOMException && ['AbortError', 'UnknownError', 'TimeoutError', 'InvalidStateError'].includes(reason.name)) return 'retrying'
  return 'blocked'
}

// Snapshot only when a write starts. Pending changes replace one another, never
// an in-flight write, and do not reset a failed write's retry deadline.
export class BoardSave {
  #drawing: Drawing
  #revision: number
  #notify: (error?: SaveFailure) => void
  #write: typeof saveBoard
  #pending = false
  #flight?: Promise<void>
  #failure?: SaveFailure
  #attempt = 0
  #retry?: ReturnType<typeof setTimeout>
  #checkpoint?: ReturnType<typeof setInterval>
  #checkpointed = false
  #closed = false

  constructor(drawing: Drawing, revision: number, notify: (error?: SaveFailure) => void, write = saveBoard) {
    this.#drawing = drawing
    this.#revision = revision
    this.#notify = notify
    this.#write = write
  }

  get dirty() { return this.#pending || !!this.#flight || !!this.#drawing.active }

  started() {
    clearInterval(this.#checkpoint)
    this.#checkpoint = setInterval(() => {
      if (!this.#drawing.active) return
      this.#checkpointed = true
      this.changed()
    }, 5000)
  }

  ended(cancelled = false) {
    clearInterval(this.#checkpoint)
    if (!cancelled || this.#checkpointed) this.changed()
    this.#checkpointed = false
  }

  changed() {
    this.#pending = true
    this.#start()
  }

  retry() {
    if (!this.#failure || this.#failure === 'conflict') return
    clearTimeout(this.#retry)
    this.#failure = undefined
    this.#start()
  }

  #start() {
    if (this.#flight || this.#failure || this.#closed || !this.#pending) return
    this.#flight = this.#drain().finally(() => {
      this.#flight = undefined
      this.#start()
    })
  }

  async #drain() {
    while (this.#pending && !this.#closed) {
      this.#pending = false
      try {
        this.#revision = await this.#write(this.#drawing, this.#revision, this.#checkpointed)
      } catch (reason) {
        this.#pending = true
        this.#failure = failure(reason)
        if (this.#closed) return
        if (this.#failure === 'retrying') {
          const delay = delays[Math.min(this.#attempt++, delays.length - 1)]
          this.#retry = setTimeout(() => this.retry(), delay)
        }
        this.#notify(this.#failure)
        return
      }
      this.#attempt = 0
      if (!this.#closed && !this.#pending) this.#notify()
    }
  }

  async flush() {
    while (this.#flight) await this.#flight
    return !this.dirty
  }

  close() {
    this.#closed = true
    clearTimeout(this.#retry)
    clearInterval(this.#checkpoint)
  }
}
