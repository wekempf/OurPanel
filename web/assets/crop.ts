import { confirmLoss, finishPage, openPage } from './pages.ts'
import { identityChanged, pictureView, type Picture } from './picture.ts'

type Point = { x: number; y: number }
const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value))

export function pictureEditor(update: (owner: string, png?: Blob) => Promise<void>) {
  const byId = (id: string) => document.getElementById(id)!
  const view = pictureView(byId('current-picture') as HTMLCanvasElement)
  const input = byId('photo-file') as HTMLInputElement
  const page = byId('crop')
  const canvas = byId('position') as HTMLCanvasElement
  const zoom = byId('zoom') as HTMLInputElement
  const previews = [...page.querySelectorAll<HTMLCanvasElement>('[data-preview]')]
  const points = new Map<number, Point>()
  let user: Picture | undefined
  let photo: ImageBitmap | undefined
  let x = 0, y = 0, generation = 0
  let saving = false
  const size = () => Math.min(photo!.width, photo!.height) / zoom.valueAsNumber
  function draw() {
    if (!photo) return
    const side = size()
    x = clamp(x, side / 2, photo.width - side / 2)
    y = clamp(y, side / 2, photo.height - side / 2)
    const context = canvas.getContext('2d')!
    context.clearRect(0, 0, 384, 384)
    const scale = 288 / side
    context.drawImage(photo, 192 - x * scale, 192 - y * scale, photo.width * scale, photo.height * scale)
    context.beginPath()
    context.rect(0, 0, 384, 384)
    context.moveTo(336, 192)
    context.arc(192, 192, 144, 0, 2 * Math.PI)
    context.fillStyle = 'rgba(0,0,0,.6)'
    context.fill('evenodd')
    context.beginPath()
    context.arc(192, 192, 144, 0, 2 * Math.PI)
    context.strokeStyle = 'white'
    context.lineWidth = 2
    context.stroke()
    const output = previews[0].getContext('2d')!
    output.clearRect(0, 0, 128, 128)
    output.save()
    output.beginPath()
    output.arc(64, 64, 64, 0, 2 * Math.PI)
    output.clip()
    output.imageSmoothingQuality = 'high'
    output.drawImage(photo, x - side / 2, y - side / 2, side, side, 0, 0, 128, 128)
    output.restore()
    const other = previews[1].getContext('2d')!
    other.clearRect(0, 0, 128, 128)
    other.drawImage(previews[0], 0, 0)
  }
  function clear() {
    generation++
    points.clear()
    photo?.close()
    photo = undefined
    input.value = ''
    for (const item of [canvas, ...previews]) item.getContext('2d')!.clearRect(0, 0, item.width, item.height)
    finishPage(page)
  }
  byId('choose-picture').onclick = () => input.click()
  input.onchange = async () => {
    const file = input.files?.[0]
    if (!file || !user) return
    clear()
    const current = generation
    const error = byId('photo-error')
    error.textContent = ''
    try {
      if (file.size > 12 * 1024 * 1024 || !['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) throw new Error()
      const image = await createImageBitmap(file, { imageOrientation: 'from-image' })
      if (current !== generation || image.width * image.height > 32_000_000) {
        image.close()
        if (current !== generation) return
        throw new Error()
      }
      photo = image
      x = image.width / 2
      y = image.height / 2
      zoom.value = '1'
      byId('crop-error').textContent = ''
      draw()
      openPage(page, byId('choose-picture'))
      canvas.focus()
    } catch { error.textContent = 'Choose a JPEG, PNG or WebP up to 12 MiB and 32 megapixels.' }
  }
  zoom.oninput = draw
  canvas.onkeydown = event => {
    const delta = (event.shiftKey ? 0.1 : 0.02) * size()
    switch (event.key) {
      case 'ArrowLeft': x += delta; break
      case 'ArrowRight': x -= delta; break
      case 'ArrowUp': y += delta; break
      case 'ArrowDown': y -= delta; break
      default: return
    }
    event.preventDefault()
    draw()
  }
  function gesture() {
    const [a, b] = points.values()
    return b ? { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, span: Math.hypot(a.x - b.x, a.y - b.y) } : { ...a, span: 0 }
  }
  canvas.onpointerdown = e => {
    if (points.size >= 2 || saving) return
    canvas.setPointerCapture(e.pointerId)
    points.set(e.pointerId, { x: e.clientX, y: e.clientY })
  }
  canvas.onpointermove = e => {
    if (!points.has(e.pointerId) || saving) return
    const old = gesture()
    points.set(e.pointerId, { x: e.clientX, y: e.clientY })
    const next = gesture()
    const ratio = size() / (canvas.clientWidth * .75)
    x -= (next.x - old.x) * ratio
    y -= (next.y - old.y) * ratio
    if (old.span > 0) zoom.valueAsNumber = clamp(zoom.valueAsNumber * next.span / old.span, 1, 5)
    draw()
  }
  canvas.onlostpointercapture = e => { points.delete(e.pointerId) }
  page.addEventListener('pageback', e => { if (saving) e.preventDefault() })
  page.addEventListener('pageleave', () => { if (photo) clear() })
  async function commit(remove: boolean) {
    if (!user || saving) return
    saving = true
    const owner = user.owner
    const error = byId(remove ? 'photo-error' : 'crop-error')
    error.textContent = ''
    try {
      const png = remove ? undefined : await new Promise<Blob>((resolve, reject) => previews[0].toBlob(blob => blob ? resolve(blob) : reject()))
      await update(owner, png)
      clear()
      identityChanged()
    } catch { error.textContent = 'Couldn’t update the picture. Check your connection and sign-in, then try again.' }
    finally { saving = false }
  }
  byId('save-picture').onclick = () => void commit(false)
  const removal = byId('remove-picture')
  removal.onclick = async () => {
    const owner = user?.owner
    if (await confirmLoss(removal, 'Remove picture', 'Your initials will replace this picture on every device. You’ll need the original file to add it again.') && user?.owner === owner) await commit(true)
  }
  window.addEventListener('pagehide', () => { clear(); void view() })
  return (next?: Picture & { elevated: boolean }) => {
    page.toggleAttribute('data-elevated', !!next?.elevated)
    if (next?.owner !== user?.owner) clear()
    user = next
    removal.hidden = !user?.picture
    void view(user)
  }
}
