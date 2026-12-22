import { colors, Drawing, inkLimit, strokeCost, type Brush, type Point } from './drawing.ts'

export const byteLimit = 4 * 1024 * 1024
export class InvalidBoard extends Error {}
export class BoardChanged extends Error {}

function valid(condition: unknown): asserts condition {
  if (!condition) throw new InvalidBoard('Invalid whiteboard data')
}
function brush(value: unknown): Brush {
  valid(value && typeof value === 'object' && 'size' in value && 'tool' in value)
  const { size, tool } = value
  valid(size === 'Fine' || size === 'Medium' || size === 'Broad')
  if (tool === 'eraser') {
    valid(Object.keys(value).length === 2)
    return { tool, size }
  }
  valid(tool === 'pen' && Object.keys(value).length === 3 && 'color' in value)
  valid(typeof value.color === 'string' && Object.hasOwn(colors, value.color))
  return { tool, size, color: value.color as keyof typeof colors }
}
function coordinate(n: unknown): asserts n is number {
  // Pointer capture can carry a stroke outside the visible paper.
  valid(typeof n === 'number' && Number.isInteger(n) && Math.abs(n) <= 32767)
}
function dimensions(width: number, height: number) {
  valid(Number.isFinite(width) && Number.isFinite(height) && width > 0 && height > 0)
  valid(Math.abs(Math.max(width, height) - 1800) < 1e-8)
}
function revisionNumber(n: unknown): asserts n is number {
  valid(typeof n === 'number' && Number.isSafeInteger(n) && n > 0)
}

export function encodeBoard(drawing: Drawing, revision: number, checkpoint = false): string {
  revisionNumber(revision)
  const strokes = [...drawing.strokes]
  if (checkpoint && drawing.active) strokes.push(drawing.active)
  const sheet = drawing.paper
  if (sheet) dimensions(sheet.width, sheet.height)
  valid(sheet || !strokes.length)
  let remaining = inkLimit
  const marks = strokes.map(stroke => {
    remaining -= strokeCost + stroke.points.length
    valid(stroke.points.length && remaining >= 0)
    const points = stroke.points.map(({ x, y }) => {
      coordinate(x)
      coordinate(y)
      return [x, y]
    })
    return [brush(stroke.brush), points]
  })
  const text = JSON.stringify({ version: 1, revision, paper: sheet ? [sheet.width, sheet.height] : null, strokes: marks })
  // The encoder emits only ASCII names, punctuation and numbers.
  valid(text.length <= byteLimit)
  return text
}

export function decodeBoard(text: unknown): { drawing: Drawing; revision: number } {
  const drawing = new Drawing()
  if (text === undefined) return { drawing, revision: 0 }
  valid(typeof text === 'string' && text.length <= byteLimit && /^[\x20-\x7e]+$/.test(text))
  let data
  try { data = JSON.parse(text) } catch { throw new InvalidBoard('Unreadable whiteboard data') }
  valid(data && typeof data === 'object' && Object.keys(data).length === 4 && data.version === 1)
  const { revision, paper, strokes } = data
  revisionNumber(revision)
  valid(Array.isArray(strokes) && strokes.length <= Math.floor(inkLimit / (strokeCost + 1)))
  if (paper !== null) {
    valid(Array.isArray(paper) && paper.length === 2)
    dimensions(paper[0], paper[1])
    drawing.fit(paper[0], paper[1])
  } else valid(strokes.length === 0)
  for (const mark of strokes) {
    valid(Array.isArray(mark) && mark.length === 2)
    const tool = brush(mark[0])
    const samples = mark[1]
    valid(Array.isArray(samples) && samples.length > 0 && samples.length + strokeCost <= drawing.remaining)
    for (const [index, pair] of samples.entries()) {
      valid(Array.isArray(pair) && pair.length === 2)
      coordinate(pair[0])
      coordinate(pair[1])
      const point: Point = { x: pair[0], y: pair[1] }
      valid(index === 0 ? drawing.begin(tool, point) : drawing.extend(point))
    }
    drawing.finish()
  }
  return { drawing, revision }
}

const storeName = 'boards'

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open('ourpanel.whiteboard', 1)
    let blocked = false
    request.onblocked = () => {
      blocked = true
      reject(new DOMException('Storage is blocked', 'AbortError'))
    }
    request.onerror = () => reject(request.error)
    request.onupgradeneeded = () => request.result.createObjectStore(storeName)
    request.onsuccess = () => {
      const db = request.result
      db.onversionchange = () => db.close()
      if (blocked) db.close()
      else resolve(db)
    }
  })
}

async function boardTransaction(change?: { expected: number; text: string }): Promise<{ revision: number; text: unknown }> {
  const db = await open()
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(storeName, change ? 'readwrite' : 'readonly')
      const store = tx.objectStore(storeName)
      // The revision is the only key. Compare it without decoding a large
      // drawing on every stroke; replace the record in this transaction.
      const keys = store.getAllKeys(undefined, 2)
      let revision = 0
      let read: IDBRequest | undefined
      let failure: unknown
      tx.oncomplete = () => resolve({ revision, text: read?.result })
      tx.onabort = () => reject(failure ?? tx.error ?? new DOMException('Save aborted', 'AbortError'))
      keys.onsuccess = () => {
        try {
          valid(keys.result.length <= 1)
          if (keys.result.length) {
            const first = keys.result[0]
            revisionNumber(first)
            revision = first
          }
          if (!change) {
            if (revision) read = store.get(revision)
            return
          }
          if (revision !== change.expected) throw new BoardChanged()
          if (revision) store.delete(revision)
          store.add(change.text, revision + 1)
        } catch (reason) {
          failure = reason
          tx.abort()
        }
      }
    })
  } finally { db.close() }
}

export async function loadBoard() {
  const record = await boardTransaction()
  const board = decodeBoard(record.text)
  valid(board.revision === record.revision)
  return board
}

export async function saveBoard(drawing: Drawing, expected: number, checkpoint = false) {
  const revision = expected + 1
  const text = encodeBoard(drawing, revision, checkpoint)
  await boardTransaction({ expected, text })
  return revision
}
