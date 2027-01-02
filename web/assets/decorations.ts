import { closePages } from './pages.ts'
import { icons, refreshSchedule, themeChoices } from './themes.ts'
import { decodeRepeat, encodeRepeat, weekday, weekdays } from './repeats.ts'
import { loadToken, sameSiteRequest } from './session.ts'

type Art = { theme?: string | null; icon?: string | null }
type Dates = { kind: 'date'; first: string; through: string; repeat: string }
type EventTarget = { kind: 'event'; series: string; occurrence: string | null }
type Rule = { target: Dates | EventTarget; art: Art }
type Book = { revision: number; entries: [number, Rule][] }
export type Source = { series: string; occurrence?: string; title: string; artwork?: Art }
type Days = Record<string, Art>

// Rows of calendar-icons.webp. Match by symbol, not server catalog order.
const artwork = [
  '📣 ⚽ 🎒 🩺 🦷 👓 💊 🏥',
  '💉 ✂️ 💆 🏀 ⚾ 🏈 🏐 🎾',
  '⛳ 🏊 🩰 🤸 🏃 🚲 🏋️ ⛺',
  '🏖️ 🚗 🚆 🏨 🚌 📚 📝 🎓',
  '💼 🤝 💰 🧾 🛒 📦 🔧 🧹',
  '🌱 ♻️ 🍽️ ☕ 🍕 🧺 🎬 🎭',
  '🎤 🎹 🎨 🎲 💍 👶 🎁 ✈️',
  '🐾 💞 🎂 🎉 🎵 🏠 ⭐',
].flatMap(row => row.split(' '))

function iconNode(id?: string | null) {
  const icon = id && icons().get(id)
  if (!icon) return
  const node = document.createElement('span')
  node.className = 'calendar-art'
  node.setAttribute('role', 'img')
  node.setAttribute('aria-label', icon.name)
  node.title = icon.name
  if (icon.image) {
    const image = new Image()
    image.alt = ''
    image.src = icon.image
    image.onerror = () => { node.textContent = '★' }
    node.append(image)
  } else if (icon.symbol) {
    const tile = artwork.indexOf(icon.symbol)
    if (tile < 0) node.textContent = icon.symbol
    else {
      node.style.backgroundImage = 'url(/assets/calendar-icons.webp)'
      node.style.backgroundSize = '800% 800%'
      node.style.backgroundPosition = `${tile % 8 * 100 / 7}% ${Math.floor(tile / 8) * 100 / 7}%`
    }
  }
  return node
}

export function iconChoices(group: HTMLElement, name: string, selected: string, fallback: string) {
  group.replaceChildren()
  const choices = new Map([['', fallback], ['none', 'No icon']])
  for (const [id, icon] of icons()) choices.set(id, icon.name)
  if (!choices.has(selected)) choices.set(selected, 'Missing icon')
  for (const [value, labelText] of choices) {
    const label = document.createElement('label')
    const input = document.createElement('input')
    input.type = 'radio'; input.name = name; input.value = value; input.checked = selected === value
    label.append(input)
    const icon = iconNode(value)
    if (icon) { icon.setAttribute('aria-hidden','true'); label.append(icon) }
    label.append(labelText)
    group.append(label)
  }
  group.scrollTop = 0
}

export function mountDecorations(root: HTMLElement, signal: AbortSignal) {
  const dialog = root.querySelector<HTMLElement>('[data-art-editor]')
  if (!dialog) return
  const editor = dialog
  const form = editor.querySelector<HTMLFormElement>('form')!
  const get = (selector: string) => editor.querySelector<HTMLElement>(selector)!
  const field = (name: string) => form.elements.namedItem(name) as HTMLInputElement
  const select = (name: string) => form.elements.namedItem(name) as HTMLSelectElement
  const remove = editor.querySelector<HTMLButtonElement>('[data-art-remove]')!
  const entry = root.querySelector<HTMLElement>('[data-appointment]')!
  const fields = editor.querySelector<HTMLFieldSetElement>('[data-art-fields]')!
  const status = get('[data-art-status]')
  const scope = select('scope')
  const saved = select('saved')
  const first = field('first')
  const through = field('through')
  const frequency = select('frequency')
  const theme = select('theme')
  const eventEdit = root.querySelector<HTMLButtonElement>('[data-event-edit]')!

  const grid = root.querySelector<HTMLElement>('[data-grid]')!
  let days: Days = {}
  let book: Book
  let id: number | undefined
  let source: Source | undefined
  let selectedDay = ''
  let dirty = false
  let deleting = false
  let ready = false
  let load: AbortController | undefined
  let lastFirst = ''

  function draw() {
    for (const cell of grid.querySelectorAll<HTMLElement>('.month-day[data-date]')) {
      const icon = days[cell.dataset.date!]?.icon
      const previous = cell.querySelector<HTMLElement>(':scope > .calendar-art')
      if (previous && previous.dataset.key === icon) continue
      previous?.remove()
      if (grid.dataset.kind !== 'dayGridMonth' || !icon) continue
      const node = iconNode(icon)
      if (node) { node.dataset.key = icon; cell.append(node) }
    }
  }
  document.addEventListener('ourpanel:catalog', draw, { signal })
  form.oninput = e => {
    if (e.target === saved || e.target === scope) return
    dirty = true
    saved.disabled = scope.disabled = true
  }

  const weekdaysInputs = weekdays.map((value, index) => {
    const label = document.createElement('label')
    const input = document.createElement('input')
    input.type = 'checkbox'; input.value = value
    label.append(input, ['Sun','Mon','Tue','Wed','Thu','Fri','Sat'][index])
    get('[data-weekdays]').append(label)
    return input
  })
  function visible(selector: string, show: boolean) {
    const group = get(selector)
    group.hidden = !show
    for (const control of group.querySelectorAll<HTMLInputElement>('input,textarea,select')) control.disabled = !show
  }
  function schedule() {
    const basic = !!frequency.value && frequency.value !== 'custom'
    visible('[data-interval]', basic)
    visible('[data-weekdays]', frequency.value === 'WEEKLY')
    visible('[data-end]', basic)
    visible('[data-count]', basic && field('ends').value === 'COUNT')
    visible('[data-until]', basic && field('ends').value === 'UNTIL')
    visible('[data-custom]', frequency.value === 'custom')
    through.min = first.value
    field('until').min = first.value
  }
  function repeat() {
    return encodeRepeat({ frequency: frequency.value, interval: field('interval').value,
      days: weekdaysInputs.filter(input => input.checked).map(input => input.value),
      ends: field('ends').value, times: field('times').value, until: field('until').value, custom: field('custom').value })
  }
  first.onchange = () => {
    if (through.value === lastFirst || through.value < first.value) through.value = first.value
    if (weekdaysInputs.filter(i => i.checked).length === 1) {
      for (const input of weekdaysInputs) input.checked = input.value === weekday(first.value)
    }
    lastFirst = first.value
    schedule()
  }
  frequency.onchange = schedule
  field('ends').onchange = schedule
  function populate(art: Art) {
    theme.replaceChildren(new Option(source ? 'Inherit / no suggestion' : 'Leave unchanged', ''))
    if (source?.occurrence && scope.value === 'one') theme.add(new Option('Ignore series theme', 'none'))
    for (const option of themeChoices()) theme.add(new Option(option.name, option.id))
    if (art.theme && ![...theme.options].some(item => item.value === art.theme)) theme.add(new Option('Missing theme — replace it', art.theme))
    theme.value = art.theme ?? ''
    iconChoices(get('[data-icon-grid]'), 'icon', art.icon ?? '', source ? 'Inherit' : 'Automatic')
  }
  function target(): EventTarget {
    return { kind: 'event', series: source!.series, occurrence: scope.value === 'one' ? source!.occurrence! : null }
  }
  function choose() {
    dirty = deleting = false
    saved.disabled = scope.disabled = false
    remove.textContent = 'Remove customization'
    fields.disabled = false
    status.textContent = ''
    const match = book.entries.find(([key, { target: t }]) => source
      ? t.kind === 'event' && t.series === source.series && t.occurrence === target().occurrence
      : key === Number(saved.value))
    id = match?.[0]
    remove.hidden = id == null
    const rule = match?.[1]
    populate(rule?.art ?? {})
    visible('[data-date-options]', !source)
    if (!source) {
      const date = rule?.target.kind === 'date' ? rule.target : undefined
      lastFirst = first.value = date?.first ?? selectedDay
      through.value = date?.through ?? selectedDay
      const pattern = decodeRepeat(date?.repeat ?? '', first.value)
      for (const name of ['frequency','interval','ends','times','until','custom'] as const) field(name).value = pattern[name]
      for (const input of weekdaysInputs) input.checked = pattern.days.includes(input.value)
      schedule()
    }
  }
  scope.onchange = saved.onchange = choose
  function clear() {
    load?.abort(); fields.hidden = true; source = undefined
    ready = dirty = deleting = false
  }
  signal.addEventListener('abort', () => load?.abort(), { once: true })

  async function open(day: string, event?: Source) {
    clear()
    selectedDay = day; source = event
    get('[data-art-context]').textContent = event?.title ?? 'Household calendar · Visible to everyone'
    get('[data-art-hint]').textContent = event
      ? 'Only OurPanel changes. A theme suggestion applies on event days unless a day schedule takes priority.'
      : 'Use separate rules for different repeats. One-time dates win over repeating rules, then the most recently saved choice wins. Automatic uses the first visible event with an icon, all-day first.'
    fields.hidden = true; remove.hidden = true
    status.textContent = 'Loading choices…'
    const controller = load = new AbortController()
    try {
      const response = await fetch('/calendar/rules', { cache: 'no-store', redirect: 'error', signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)]) })
      if (!response.ok) throw new Error()
      const result: Book = await response.json()
      if (controller.signal.aborted) return
      book = result
      saved.replaceChildren(new Option('New date or range', ''))
      if (!event) {
        for (const [key, rule] of book.entries.slice().reverse()) {
          const t = rule.target
          if (t.kind !== 'date') continue
          const label = [t.first + (t.first === t.through ? '' : ` – ${t.through}`), t.repeat.split('\n')[0].replace('RRULE:FREQ=',''),
            themeChoices().find(x => x.id === rule.art.theme)?.name, rule.art.icon === 'none' ? 'No icon' : icons().get(rule.art.icon ?? '')?.name].filter(Boolean).join(' · ')
          saved.add(new Option(label, String(key)))
          if (!saved.value && t.first === day && t.through === day && !t.repeat) saved.value = String(key)
        }
      }
      get('[data-saved-row]').hidden = !!event || saved.options.length === 1
      get('[data-scope-row]').hidden = !event?.occurrence
      scope.value = event?.occurrence ? 'one' : 'all'
      fields.hidden = false; choose(); ready = true
    } catch {
      if (!controller.signal.aborted) status.textContent = 'Can’t load choices. Check your sign-in and try again.'
    }
  }

  async function submit() {
    if (!ready || (!dirty && !deleting)) return
    const art = { theme: theme.value || null, icon: field('icon').value || null }
    if (!deleting && !art.theme && !art.icon) {
      throw new Error('Choose a theme or icon, or remove the existing rule to return to automatic.')
    }
    if (!deleting && !source && frequency.value === 'WEEKLY' && !weekdaysInputs.some(i => i.checked && i.value === weekday(first.value))) {
      throw new Error('Include the first day in your weekly choices, or change the first day.')
    }
    const selected = source ? target() : { kind: 'date', first: first.value, through: through.value, repeat: repeat() }
    const body = JSON.stringify({ revision: book.revision, id, rule: deleting ? null : { target: selected, art } })
    const csrf = await loadToken()
    if (entry.hidden || signal.aborted) throw new Error('Editor closed.')
    const response = await fetch('/calendar/rules', { method: 'POST', body, ...sameSiteRequest,
      headers: { 'Content-Type': 'application/json', 'X-CSRF-Token': csrf }, signal: AbortSignal.timeout(12000) })
    if (!response.ok) throw new Error([409,422].includes(response.status) ? await response.text() : 'Couldn’t save. Check your sign-in and try again.')
    dirty = deleting = false
    void refreshSchedule()
  }
  form.onsubmit = event => { event.preventDefault(); entry.querySelector<HTMLButtonElement>('[data-commit-event]')!.click() }
  remove.onclick = () => {
    deleting = !deleting; fields.disabled = deleting
    remove.textContent = deleting ? 'Undo removal' : 'Remove customization'
    status.textContent = deleting ? 'Save to remove this customization for everyone.' : ''
  }

  return {
    open, clear, submit, form,
    get dirty() { return dirty || deleting },
    get deleting() { return deleting },
    get ready() { return ready },
    update(next: Days) { days = next; draw() },
    draw,
    event(event: Source) {
      const holder = root.querySelector<HTMLElement>('[data-event-art]')!
      const icon = iconNode(event.artwork?.icon)
      holder.replaceChildren(...(icon ? [icon] : []))
      eventEdit.hidden = !event.series
      eventEdit.onclick = () => root.dispatchEvent(new CustomEvent('customize-event', { detail: event }))
    },
    reset() { closePages(root); days = {}; draw() },
  }
}
