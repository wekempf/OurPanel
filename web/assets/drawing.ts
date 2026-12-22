export const colors = {
  Black: '#171819', Red: '#ce3641', Orange: '#eb741e', Yellow: '#f4be23',
  Green: '#218055', Blue: '#2469cb', Purple: '#8147ae', Brown: '#855334',
} as const
export const widths = {
  pen: { Fine: 4, Medium: 10, Broad: 22 },
  eraser: { Fine: 24, Medium: 48, Broad: 96 },
} as const
export type Size = keyof typeof widths.pen
export type Brush = { tool: 'pen', color: keyof typeof colors, size: Size } | { tool: 'eraser', size: Size }
export type Point = Readonly<{ x: number, y: number }>
export type Stroke = { brush: Brush, points: readonly Point[] }

// The origin stays at the paper's center. Both axes share one scale, even on rotation.
export function onPaper(point: Point, bounds: Pick<DOMRect, 'left' | 'top' | 'width' | 'height'>, scale: number): Point {
  return {
    x: Math.round((point.x - bounds.left - bounds.width / 2) / scale),
    y: Math.round((point.y - bounds.top - bounds.height / 2) / scale),
  }
}

// Charge for each stroke as well as its points, so dots cannot bypass the memory bound.
export const strokeCost = 16
export const inkLimit = 250_000
export type Paper = Readonly<{ width: number, height: number }>

export class Drawing {
  readonly capacity: number
  #used = 0
  #paper?: Paper
  #done: Stroke[] = []
  #undone: Stroke[] = []
  #active?: { brush: Brush, points: Point[] }

  constructor(capacity = inkLimit) {
    this.capacity = capacity
  }

  get strokes(): readonly Stroke[] { return this.#done }
  get paper() { return this.#paper }
  get active(): Stroke | undefined { return this.#active }

  get canUndo() { return !this.#active && this.#done.length > 0 }
  get canRedo() { return !this.#active && this.#undone.length > 0 }
  get remaining() { return this.capacity - this.#used }
  get canStart() { return !this.#active && this.remaining > strokeCost }

  fit(width: number, height: number) {
    if (!this.#paper || (!this.#active && !this.#done.length && !this.#undone.length)) {
      const scale = Math.max(width, height) / 1800
      this.#paper = { width: width / scale, height: height / scale }
    }
    const scale = Math.min(width / this.#paper.width, height / this.#paper.height)
    return { width: this.#paper.width * scale, height: this.#paper.height * scale, scale }
  }

  begin(brush: Brush, point: Point) {
    if (!this.canStart) return false
    this.#active = { brush, points: [point] }
    this.#used += strokeCost + 1
    return true
  }

  extend(point: Point): Stroke | undefined {
    if (!this.#active || !this.remaining) return
    const last = this.#active.points.at(-1)!
    if (point.x === last.x && point.y === last.y) return
    this.#active.points.push(point)
    this.#used++
    return this.#active
  }

  finish(): Stroke | undefined {
    if (!this.#active) return
    const stroke = this.#active
    this.#done.push(stroke)
    this.#undone.length = 0
    this.#active = undefined
    return stroke
  }

  cancel() {
    if (!this.#active) return
    this.#used -= strokeCost + this.#active.points.length
    this.#active = undefined
  }

  undo() {
    if (!this.canUndo) return
    const stroke = this.#done.pop()!
    this.#used -= strokeCost + stroke.points.length
    this.#undone.push(stroke)
  }

  redo() {
    if (!this.canRedo) return
    const stroke = this.#undone.pop()!
    this.#used += strokeCost + stroke.points.length
    this.#done.push(stroke)
  }

  clear() {
    this.#paper = undefined
    this.#active = undefined
    this.#done.length = this.#undone.length = this.#used = 0
  }
}
