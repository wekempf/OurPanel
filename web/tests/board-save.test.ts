import { deepStrictEqual, strictEqual } from 'node:assert'
import { test } from 'node:test'
import { BoardSave } from '../assets/board-save.ts'
import { BoardChanged } from '../assets/board-storage.ts'
import { Drawing } from '../assets/drawing.ts'

test('rapid changes while saving coalesce into one successor at the committed revision', async () => {
  const drawing = new Drawing()
  const writes: number[][] = []
  let complete!: () => void
  const gate = new Promise<void>(resolve => { complete = resolve })
  const save = new BoardSave(drawing, 4, () => {}, async (sheet, revision) => {
    writes.push([revision, sheet.strokes.length])
    await gate
    return revision + 1
  })

  save.changed()
  for (let x = 0; x < 3; x++) {
    drawing.begin({ tool: 'eraser', size: 'Fine' }, { x, y: 0 })
    drawing.finish()
    save.changed()
  }
  const inFlight = writes.length
  complete()
  const safe = await save.flush()

  deepStrictEqual({ inFlight, writes, safe }, { inFlight: 1, writes: [[4, 0], [5, 3]], safe: true })
})

test('a failed save blocks navigation and new input cannot shorten the retry schedule', async t => {
  t.mock.timers.enable({ apis: ['setTimeout', 'Date'] })
  const attempts: number[] = []
  const save = new BoardSave(new Drawing(), 3, () => {}, async (_, revision) => {
    attempts.push(Date.now())
    if (attempts.length < 7) throw new DOMException('', 'AbortError')
    return revision + 1
  })

  save.changed()
  const first = await save.flush()
  for (const delay of [2000, 5000, 15000, 30000, 60000, 60000]) {
    save.changed()
    t.mock.timers.tick(delay)
    await save.flush()
  }

  deepStrictEqual({ first, attempts, dirty: save.dirty }, {
    first: false, attempts: [0, 2000, 7000, 22000, 52000, 112000, 172000], dirty: false,
  })
})

test('cancel after a checkpoint replaces the partial stroke with committed history', async t => {
  t.mock.timers.enable({ apis: ['setInterval'] })
  const drawing = new Drawing()
  const points: number[] = []
  const save = new BoardSave(drawing, 0, () => {}, async (sheet, revision, checkpoint) => {
    points.push(checkpoint ? sheet.active?.points.length ?? 0 : 0)
    return revision + 1
  })

  drawing.begin({ tool: 'eraser', size: 'Medium' }, { x: 1, y: 2 })
  save.started()
  t.mock.timers.tick(4999)
  drawing.extend({ x: 2, y: 3 })
  t.mock.timers.tick(1)
  drawing.cancel()
  save.ended(true)
  await save.flush()

  deepStrictEqual(points, [2, 0])
})

test('quota failure keeps work pending for explicit retry only', async t => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  let attempts = 0
  const save = new BoardSave(new Drawing(), 0, () => {}, async () => {
    if (++attempts === 1) throw new DOMException('', 'QuotaExceededError')
    return 1
  })

  save.changed()
  await save.flush()
  t.mock.timers.tick(60000)
  const automatic = attempts
  save.retry()
  const saved = await save.flush()

  deepStrictEqual([automatic, attempts, saved], [1, 2, true])
})

test('manual retry cannot overwrite a conflicting revision', async () => {
  let attempts = 0
  const save = new BoardSave(new Drawing(), 0, () => {}, async () => { attempts++; throw new BoardChanged() })

  save.changed()
  await save.flush()
  save.retry()

  strictEqual(attempts, 1)
})
