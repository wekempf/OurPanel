import { deepStrictEqual, strictEqual } from 'node:assert'
import { test } from 'node:test'
import { Drawing, onPaper } from '../assets/drawing.ts'

test('resizing and moving the paper keeps strokes at the same logical coordinates', () => {
  const portrait = { left: 20, top: 100, width: 800, height: 1200 }
  const smaller = { left: 400, top: 50, width: 400, height: 600 }

  const before = onPaper({ x: 220, y: 1000 }, portrait, 2 / 3)
  const after = onPaper({ x: 500, y: 500 }, smaller, 1 / 3)

  deepStrictEqual({ before, after }, { before: { x: -300, y: 450 }, after: { x: -300, y: 450 } })
})

test('before the first stroke the paper fills the latest viewport', () => {
  const drawing = new Drawing()
  drawing.fit(900, 1800)

  const paper = drawing.fit(1800, 900)

  deepStrictEqual(paper, { width: 1800, height: 900, scale: 1 })
})

test('a single mark locks the whole sheet, including blank margins, across rotation', () => {
  const drawing = new Drawing()
  drawing.fit(1800, 900)
  drawing.begin({ tool: 'pen', color: 'Blue', size: 'Fine' }, { x: 0, y: 0 })
  drawing.finish()

  const paper = drawing.fit(900, 1800)

  deepStrictEqual(paper, { width: 900, height: 450, scale: 0.5 })
})

test('undoing every stroke keeps the original sheet for redo', () => {
  const drawing = new Drawing()
  drawing.fit(900, 1800)
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  drawing.begin({ tool: 'pen', color: 'Blue', size: 'Fine' }, { x, y })
  drawing.finish()

  drawing.undo()
  const paper = drawing.fit(1800, 450)

  deepStrictEqual(paper, { width: 225, height: 450, scale: 0.25 })
})

test('confirmed clear frees the paper to fill a different viewport', () => {
  const drawing = new Drawing()
  drawing.fit(900, 1800)
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  drawing.begin({ tool: 'pen', color: 'Blue', size: 'Fine' }, { x, y })
  drawing.finish()
  drawing.fit(1800, 450)

  drawing.clear()
  const paper = drawing.fit(1800, 450)

  deepStrictEqual(paper, { width: 1800, height: 450, scale: 1 })
})

test('an empty drawing has a full reservoir and no history to traverse', () => {
  const drawing = new Drawing()

  drawing.undo()

  deepStrictEqual(
    { remaining: drawing.remaining, undo: drawing.canUndo, redo: drawing.canRedo },
    { remaining: drawing.capacity, undo: false, redo: false },
  )
})

test('a single tap retains its point and pen settings', () => {
  const drawing = new Drawing()
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  const brush = { tool: 'pen', color: 'Blue', size: 'Broad' } as const

  drawing.begin(brush, { x, y })
  drawing.finish()

  deepStrictEqual(drawing.strokes, [{ brush, points: [{ x, y }] }])
})

test('duplicate samples consume no extra ink', () => {
  const drawing = new Drawing()
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  drawing.begin({ tool: 'pen', color: 'Black', size: 'Fine' }, { x, y })
  const before = drawing.remaining

  drawing.extend({ x, y })

  strictEqual(drawing.remaining, before)
})

test('undo removes a whole eraser stroke and refunds its ink', () => {
  const drawing = new Drawing()
  const brush = { tool: 'pen', color: 'Green', size: 'Medium' } as const
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  drawing.begin(brush, { x, y })
  drawing.finish()
  const before = drawing.remaining
  drawing.begin({ tool: 'eraser', size: 'Broad' }, { x, y })
  drawing.extend({ x: x + 1, y })
  drawing.finish()

  drawing.undo()

  deepStrictEqual(
    { strokes: drawing.strokes, remaining: drawing.remaining },
    { strokes: [{ brush, points: [{ x, y }] }], remaining: before },
  )
})

test('redo restores the eraser after the original pen stroke in order', () => {
  const drawing = new Drawing()
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  const pen = { tool: 'pen', color: 'Red', size: 'Fine' } as const
  const eraser = { tool: 'eraser', size: 'Medium' } as const
  drawing.begin(pen, { x, y })
  drawing.finish()
  drawing.begin(eraser, { x, y })
  drawing.finish()
  drawing.undo()
  drawing.undo()

  drawing.redo()
  drawing.redo()

  deepStrictEqual(drawing.strokes.map(stroke => stroke.brush), [pen, eraser])
})

test('a cancelled gesture refunds the ink and keeps redo available', () => {
  const drawing = new Drawing()
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  drawing.begin({ tool: 'pen', color: 'Orange', size: 'Fine' }, { x, y })
  drawing.finish()
  drawing.undo()
  drawing.begin({ tool: 'eraser', size: 'Medium' }, { x, y })
  drawing.extend({ x, y: y + 1 })

  drawing.cancel()

  deepStrictEqual(
    { remaining: drawing.remaining, redo: drawing.canRedo, strokes: drawing.strokes },
    { remaining: drawing.capacity, redo: true, strokes: [] },
  )
})

test('a committed stroke replaces the redo branch', () => {
  const drawing = new Drawing()
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  drawing.begin({ tool: 'pen', color: 'Purple', size: 'Medium' }, { x, y })
  drawing.finish()
  drawing.undo()

  drawing.begin({ tool: 'pen', color: 'Brown', size: 'Broad' }, { x, y })
  drawing.finish()

  strictEqual(drawing.canRedo, false)
})

test('running out of ink keeps every accepted point and rejects further marks', () => {
  const drawing = new Drawing(18)
  const brush = { tool: 'pen', color: 'Yellow', size: 'Broad' } as const
  drawing.begin(brush, { x: 0, y: 0 })
  drawing.extend({ x: 1, y: 1 })

  drawing.extend({ x: 2, y: 2 })
  drawing.finish()
  const accepted = drawing.begin(brush, { x: 3, y: 3 })

  deepStrictEqual(
    { accepted, remaining: drawing.remaining, points: drawing.strokes[0]?.points },
    { accepted: false, remaining: 0, points: [{ x: 0, y: 0 }, { x: 1, y: 1 }] },
  )
})

test('clear refills the reservoir and forgets both drawing and redo history', () => {
  const drawing = new Drawing()
  const [x, y] = crypto.getRandomValues(new Uint8Array(2))
  drawing.begin({ tool: 'pen', color: 'Black', size: 'Fine' }, { x, y })
  drawing.finish()
  drawing.begin({ tool: 'eraser', size: 'Medium' }, { x, y })
  drawing.finish()
  drawing.undo()

  drawing.clear()

  deepStrictEqual(
    { strokes: drawing.strokes, redo: drawing.canRedo, remaining: drawing.remaining },
    { strokes: [], redo: false, remaining: drawing.capacity },
  )
})
