import { finishPage, openPage } from './pages.ts'

type Source = { id: string; name: string; color?: string; status?: string }
const colors = ['#2676ad', '#a0588f', '#478251', '#c66c21', '#6958ac', '#008383']
function color(source: Source) {
  const index = Array.from(source.id).reduce((sum, c) => sum + c.charCodeAt(0), 0)
  return source.color ?? colors[index % colors.length]
}
export function calendarFilter(root: HTMLElement, reload: () => void) {
  const button = root.querySelector<HTMLButtonElement>('[data-filter-calendars]')
  const page = root.querySelector<HTMLElement>('[data-calendar-list]')
  if (!button || !page) return
  const list = page.querySelector<HTMLElement>('[data-calendar-choices]')!
  let sources: Source[] = [], viewer: string | null = null
  const hidden = new Set<string>()
  function clear() {
    finishPage(page); button!.hidden = true; sources = []; hidden.clear(); list.replaceChildren()
  }
  button.onclick = () => {
    list.replaceChildren()
    for (const source of sources) {
      const row = document.createElement('label'), check = document.createElement('input'), dot = document.createElement('i')
      check.type = 'checkbox'; check.checked = !hidden.has(source.id)
      check.onchange = () => {
        if (check.checked) hidden.delete(source.id); else hidden.add(source.id)
        button.toggleAttribute('data-filtered', !!hidden.size)
        reload()
      }
      dot.style.backgroundColor = color(source)
      const state = source.status && source.status !== 'fresh' ? ` · ${source.status}` : ''
      row.append(check, dot, source.name + state); list.append(row)
    }
    openPage(page, button)
  }
  return {
    clear,
    headers(headers: Record<string, string>) { if (hidden.size) headers['X-OurPanel-Hidden'] = [...hidden].join(',') },
    update(next: { sources: Source[]; viewer: string | null }) {
      if (viewer !== next.viewer) {
        const retry = hidden.size > 0
        clear(); viewer = next.viewer
        if (retry) queueMicrotask(reload)
      }
      if (sources.some(s => !next.sources.some(n => n.id === s.id))) { finishPage(page); list.replaceChildren() }
      sources = next.sources
      for (const id of hidden) if (!sources.some(s => s.id === id)) hidden.delete(id)
      button.hidden = sources.length < 2 && !hidden.size
      button.toggleAttribute('data-filtered', !!hidden.size)
    },
    mark(id: string, element: HTMLElement) {
      const source = sources.find(s => s.id === id)
      if (!source) return
      element.style.borderInlineStartColor = color(source)
      element.title = source.name
    },
  }
}
