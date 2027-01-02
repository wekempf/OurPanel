import { colors, Drawing, onPaper, widths, type Brush, type Point, type Size, type Stroke } from './drawing.ts'

import { cancelConfirmation, confirmLoss } from './pages.ts'
import { openEditor } from './board-editor.ts'
import type { BoardSave } from './board-save.ts'

// Only the temporary preview shares a drawing across enhanced navigation.
const preview = new Drawing()

function midpoint(a: Point, b: Point) {
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }
}

function setBrush(ctx: CanvasRenderingContext2D, brush: Brush) {
  ctx.globalCompositeOperation = brush.tool === 'eraser' ? 'destination-out' : 'source-over'
  ctx.strokeStyle = brush.tool === 'pen' ? colors[brush.color] : 'black'
  ctx.lineWidth = widths[brush.tool][brush.size]
  ctx.lineCap = ctx.lineJoin = 'round'
}

// Join adjacent midpoints through the sampled point. Only the newest arc needs painting live.
function paint(ctx: CanvasRenderingContext2D, stroke: Stroke, phase: 'move' | 'finish' | 'replay') {
  const points = stroke.points
  const last = points.length - 1
  const start = phase === 'replay' ? 0 : phase === 'move' ? last - 1 : last
  const from = start ? midpoint(points[start - 1], points[start]) : points[0]
  ctx.beginPath()
  if (last === 0) {
    // A zero-length line does not reliably paint a round cap across browsers.
    ctx.arc(from.x, from.y, ctx.lineWidth / 2, 0, 2 * Math.PI)
    ctx.fillStyle = ctx.strokeStyle
    ctx.fill()
    return
  }
  ctx.moveTo(from.x, from.y)
  for (let i = start; i < last; i++) {
    const to = midpoint(points[i], points[i + 1])
    ctx.quadraticCurveTo(points[i].x, points[i].y, to.x, to.y)
  }
  if (phase !== 'move') ctx.lineTo(points[last].x, points[last].y)
  ctx.stroke()
}

export function mountWhiteboard(root: HTMLElement, signal: AbortSignal) {
  const paper = root.querySelector<HTMLElement>('.paper')!
  const canvas = paper.querySelector('canvas')!
  const ctx = canvas.getContext('2d')!
  const pen = root.querySelector<HTMLButtonElement>('[data-pen]')!
  const ink = root.querySelector<HTMLElement>('[data-ink]')!
  const nib = pen.querySelector('.nib')!
  const undo = root.querySelector<HTMLButtonElement>('[data-undo]')!
  const redo = root.querySelector<HTMLButtonElement>('[data-redo]')!
  const clear = root.querySelector<HTMLButtonElement>('[data-clear]')!
  signal.addEventListener('abort', () => cancelConfirmation(root), { once: true })
  const expand = root.querySelector<HTMLButtonElement>('[data-enlarge]')!
  const palette = root.querySelector<HTMLElement>('[data-colors]')!
  const sizes = root.querySelector<HTMLElement>('[data-widths]')!
  let color: keyof typeof colors = 'Black'
  let penSize: Size = 'Fine'
  let eraserSize: Size = 'Medium'
  let erasing = false
  const persistent = root.hasAttribute('data-panel-board')
  let drawing = persistent ? new Drawing() : preview
  let editor: BoardSave | undefined
  let pointer: number | undefined
  let scale = 1

  function tools() {
    root.style.setProperty('--paint', colors[color])
    pen.setAttribute('aria-pressed', String(erasing))
    pen.querySelector('[data-tool]')!.textContent = erasing ? 'Eraser' : 'Pen'
    nib.setAttribute('r', String({ Fine: 3, Medium: 5, Broad: 9 }[penSize]))
    for (const swatch of palette.querySelectorAll('button')) {
      swatch.setAttribute('aria-pressed', String(swatch.value === color))
    }
    sizes.setAttribute('aria-label', erasing ? 'Eraser width' : 'Line width')
    for (const size of sizes.querySelectorAll('button')) {
      size.setAttribute('aria-pressed', String(size.value === (erasing ? eraserSize : penSize)))
    }
  }

  for (const name of Object.keys(colors) as (keyof typeof colors)[]) {
    const swatch = document.createElement('button')
    swatch.value = swatch.title = name
    swatch.setAttribute('aria-label', name)
    swatch.style.setProperty('--swatch', colors[name])
    swatch.addEventListener('click', () => {
      color = name
      erasing = false
      tools()
    }, { signal })
    palette.append(swatch)
  }
  for (const name of Object.keys(widths.pen) as Size[]) {
    const size = document.createElement('button')
    size.value = size.title = name
    size.setAttribute('aria-label', name)
    size.style.setProperty('--diameter', `${widths.pen[name]}px`)
    size.addEventListener('click', () => {
      if (erasing) eraserSize = name
      else penSize = name
      tools()
    }, { signal })
    sizes.append(size)
  }
  pen.addEventListener('click', () => {
    erasing = !erasing
    tools()
  }, { signal })

  function showInk() {
    const fraction = drawing.remaining / drawing.capacity
    const empty = pointer === undefined ? !drawing.canStart : !drawing.remaining
    const percent = empty ? 0 : Math.ceil(fraction * 100)
    const message = empty ? 'Out of ink · Undo or clear' : `${percent}% ink${percent <= 10 ? ' · Low' : ''}`
    if (message !== ink.textContent) {
      ink.textContent = message
      root.style.setProperty('--fill', String(percent / 100))
      root.classList.toggle('low-ink', percent <= 10)
    }
  }
  function actions() {
    const locked = persistent && !editor
    undo.disabled = locked || !drawing.canUndo
    redo.disabled = locked || !drawing.canRedo
    clear.disabled = locked || (!drawing.canUndo && !drawing.canRedo)
    showInk()
  }
  function replay() {
    ctx.save()
    ctx.resetTransform()
    ctx.clearRect(0, 0, canvas.width, canvas.height)
    ctx.restore()
    for (const stroke of drawing.strokes) {
      setBrush(ctx, stroke.brush)
      paint(ctx, stroke, 'replay')
    }
    actions()
  }
  function finish() {
    if (pointer === undefined) return
    pointer = undefined
    drawing.finish()
    editor?.ended()
    replay()
  }
  function fitPaper() {
    const available = paper.getBoundingClientRect()
    if (!available.width || !available.height) return
    finish()
    const { width, height, scale: fittedScale } = drawing.fit(available.width, available.height)
    canvas.style.width = `${width}px`
    canvas.style.height = `${height}px`
    scale = fittedScale
    const longest = Math.max(width, height)
    const density = Math.min(2560, Math.max(1800, longest * devicePixelRatio)) / longest
    canvas.width = Math.round(width * density)
    canvas.height = Math.round(height * density)
    ctx.translate(canvas.width / 2, canvas.height / 2)
    ctx.scale(scale * canvas.width / width, scale * canvas.height / height)
    replay()
  }
  const observer = new ResizeObserver(fitPaper)
  observer.observe(paper)

  undo.addEventListener('click', () => { drawing.undo(); editor?.changed(); replay() }, { signal })
  redo.addEventListener('click', () => { drawing.redo(); editor?.changed(); replay() }, { signal })
  clear.addEventListener('click', async () => {
    if (!await confirmLoss(root, 'Clear board', 'Every stroke and the undo and redo history will be erased. This cannot be undone.')) return
    if (signal.aborted || clear.disabled) return
    pointer = undefined
    drawing.clear()
    editor?.ended()
    color = 'Black'
    penSize = 'Fine'
    eraserSize = 'Medium'
    erasing = false
    tools()
    fitPaper()
    const target = root.classList.contains('expanded') ? expand : pen
    target.focus({ preventScroll: true })
  }, { signal })

  function resize(expanded: boolean) {
    root.classList.toggle('expanded', expanded)
    if (expanded) root.querySelector('.board-bar')!.prepend(ink)
    else pen.after(ink)
    expand.setAttribute('aria-pressed', String(expanded))
    expand.setAttribute('aria-label', expanded ? 'Restore whiteboard' : 'Expand whiteboard')
  }
  expand.addEventListener('click', () => resize(!root.classList.contains('expanded')), { signal })
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && root.classList.contains('expanded')) resize(false)
  }, { signal })

  // A touch stroke can otherwise initiate a fling that consumes the next toolbar tap.
  canvas.addEventListener('touchstart', event => event.preventDefault(), { passive: false, signal })
  canvas.addEventListener('pointerdown', event => {
    if ((persistent && !editor) || !event.isPrimary || event.button !== 0 || !drawing.canStart) return
    const brush: Brush = erasing ? { tool: 'eraser', size: eraserSize } : { tool: 'pen', color, size: penSize }
    const point = onPaper(event, canvas.getBoundingClientRect(), scale)
    canvas.setPointerCapture(event.pointerId)
    drawing.begin(brush, point)
    editor?.started()
    pointer = event.pointerId
    setBrush(ctx, brush)
    paint(ctx, { brush, points: [point] }, 'finish')
    actions()
  }, { signal })
  function move(event: PointerEvent) {
    if (event.pointerId !== pointer || !drawing.remaining) return
    const bounds = canvas.getBoundingClientRect()
    const samples = event.getCoalescedEvents?.()
    for (const sample of samples?.length ? samples : [event]) {
      const stroke = drawing.extend(onPaper(sample, bounds, scale))
      if (stroke) paint(ctx, stroke, 'move')
    }
    showInk()
  }
  canvas.addEventListener('pointermove', move, { signal })
  canvas.addEventListener('pointerup', event => {
    if (event.pointerId !== pointer) return
    move(event)
    pointer = undefined
    paint(ctx, drawing.finish()!, 'finish')
    editor?.ended()
    actions()
  }, { signal })
  function cancel(event: PointerEvent) {
    if (event.pointerId !== pointer) return
    pointer = undefined
    drawing.cancel()
    editor?.ended(true)
    replay()
  }
  canvas.addEventListener('pointercancel', cancel, { signal })
  canvas.addEventListener('lostpointercapture', cancel, { signal })
  signal.addEventListener('abort', () => {
    observer.disconnect()
    finish()
  }, { once: true })
  tools()
  root.hidden = false
  if (persistent) {
    const controls = root.querySelector<HTMLElement>('.board-tools')!
    controls.inert = true
    openEditor(root, signal, (saved, writer) => {
      drawing = saved
      editor = writer
      controls.inert = !writer
      fitPaper()
    }, finish)
  }
}
