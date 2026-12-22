import { deepStrictEqual, strictEqual, throws } from 'node:assert'
import { test } from 'node:test'
import { byteLimit, decodeBoard, encodeBoard, InvalidBoard } from '../assets/board-storage.ts'
import { Drawing } from '../assets/drawing.ts'

test('missing storage starts with fresh paper at revision zero', () => {
  const { revision, drawing } = decodeBoard(undefined)

  deepStrictEqual([revision, drawing.paper, drawing.remaining], [0, undefined, 250_000])
})

test('a restored drawing retains the paper, brush order and ink but not the redo stack', () => {
  const drawing = new Drawing()
  drawing.fit(300, 600)
  drawing.begin({ tool: 'pen', size: 'Fine', color: 'Red' }, { x: -12, y: 0 })
  drawing.extend({ x: 48, y: 200 })
  drawing.finish()
  drawing.begin({ tool: 'eraser', size: 'Broad' }, { x: 4, y: 15 })
  drawing.finish()
  drawing.begin({ tool: 'pen', size: 'Medium', color: 'Green' }, { x: 17, y: 4 })
  drawing.finish()
  drawing.undo()

  const restored = decodeBoard(encodeBoard(drawing, 7))

  deepStrictEqual({ revision: restored.revision, paper: restored.drawing.paper, marks: restored.drawing.strokes,
    remaining: restored.drawing.remaining, redo: restored.drawing.canRedo, undo: restored.drawing.canUndo }, {
    revision: 7, paper: { width: 900, height: 1800 }, marks: drawing.strokes,
    remaining: 249965, redo: false, undo: true,
  })
})

test('a checkpoint freezes only samples already received and leaves the gesture active', () => {
  const drawing = new Drawing()
  drawing.fit(500, 500)
  drawing.begin({ tool: 'pen', color: 'Brown', size: 'Medium' }, { x: 8, y: 13 })

  const snapshot = encodeBoard(drawing, 1, true)
  drawing.extend({ x: 15, y: 21 })

  deepStrictEqual([decodeBoard(snapshot).drawing.strokes[0].points, drawing.active?.points.length], [[{ x: 8, y: 13 }], 2])
})

test('confirmed clear writes an empty sheet at a new revision', () => {
  const drawing = new Drawing()
  drawing.fit(500, 500)
  drawing.begin({ tool: 'eraser', size: 'Fine' }, { x: 0, y: 0 })
  drawing.finish()

  drawing.clear()

  strictEqual(encodeBoard(drawing, 2), '{"version":1,"revision":2,"paper":null,"strokes":[]}')
})

const eraser = { tool: 'eraser', size: 'Fine' }
const sheet = { version: 1, revision: 1, paper: [1800, 900], strokes: [[eraser, [[0, 0]]]] }
for (const [problem, value] of Object.entries({
  'unknown format': { version: 2 }, 'unsafe revision': { revision: 2 ** 53 },
  'unexpected fields': { name: 'extra' }, 'absent paper': { paper: null },
  'unscaled dimensions': { paper: [900, 900] }, 'negative height': { paper: [1800, -1] },
  'empty stroke': { strokes: [[eraser, []]] }, 'missing color': { strokes: [[{ tool: 'pen', size: 'Fine' }, [[0, 0]]]] },
  'inherited color': { strokes: [[{ tool: 'pen', size: 'Fine', color: 'toString' }, [[0, 0]]]] },
  'unknown width': { strokes: [[{ ...eraser, size: 'Thin' }, [[0, 0]]]] },
  'fractional point': { strokes: [[eraser, [[1, 1.5]]]] }, 'overlarge point': { strokes: [[eraser, [[32768, 1]]]] },
  'unpaired point': { strokes: [[eraser, [[10]]]] }, 'repeated sample': { strokes: [[eraser, [[1, 2], [1, 2]]]] },
})) {
  test(`rejects ${problem} rather than silently dropping drawing data`, () => {
    const text = JSON.stringify({ ...sheet, ...value })

    throws(() => decodeBoard(text), InvalidBoard)
  })
}

test('rejects excess data before parsing it', () => {
  const oversized = JSON.stringify(sheet).padEnd(byteLimit + 1)

  throws(() => decodeBoard(oversized), InvalidBoard)
})

test('too many individual dots cannot bypass the ink limit', () => {
  const text = JSON.stringify({ ...sheet, strokes: Array(14706).fill(sheet.strokes[0]) })

  throws(() => decodeBoard(text), InvalidBoard)
})
