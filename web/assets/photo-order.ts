// One shuffle per sleep session. Exploring either end of the ring reveals
// unseen photos until the two paths meet, then wraps without re-shuffling.
export class PhotoOrder<T> {
  private readonly ring: T[]
  private index = 0

  constructor(photos: readonly T[], random = Math.random) {
    this.ring = [...photos]
    for (let end = this.ring.length - 1; end > 0; end--) {
      const other = Math.floor(random() * (end + 1))
      const item = this.ring[end]
      this.ring[end] = this.ring[other]
      this.ring[other] = item
    }
  }

  move(direction: -1 | 0 | 1): T | undefined {
    const size = this.ring.length
    if (!size) return undefined
    this.index = (this.index + direction + size) % size
    return this.ring[this.index]
  }
}
