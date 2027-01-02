import { confirmLoss } from './pages.ts'

type Choice = { name: string; selected: boolean; shared: boolean; color: string }
type Menu = { ticket: string; choices: Choice[] }
const el = (id: string) => document.getElementById(id)!
const field = (id: string) => el(id) as HTMLInputElement

export function personalCalendars(request: (body: unknown) => Promise<unknown>, run: (work: () => Promise<void>) => Promise<void>) {
  const login = el('personal-login') as HTMLFormElement
  const form = el('select-calendars') as HTMLFormElement
  const status = el('personal-status'), list = el('icloud-choices')
  const remove = el('unlink-icloud')
  let revision: string | null = null
  let generation = 0
  function reset() {
    generation++
    login.reset(); list.replaceChildren(); form.onsubmit = null
    login.hidden = form.hidden = remove.hidden = true
    status.textContent = ''
  }
  function row(choice: Choice, index: number) {
    const group = document.createElement('fieldset')
    function control(type: string, label: string) {
      const wrapper = document.createElement('label'), input = document.createElement('input')
      input.type = type; wrapper.append(input, label); group.append(wrapper)
      return input
    }
    const include = control('checkbox', choice.name || `Calendar ${index + 1}`)
    const color = control('color', 'Color'), shared = control('checkbox', 'Share with household')
    include.checked = choice.selected; shared.checked = choice.shared; color.value = choice.color
    const publish = control('checkbox', 'Allow signed-out guests to see all events, locations and notes')
    const update = () => {
      color.disabled = shared.disabled = !include.checked
      publish.checked = false
      publish.required = include.checked && shared.checked && !choice.shared
      publish.parentElement!.hidden = !publish.required
    }
    shared.onchange = update
    include.onchange = update; update(); list.append(group)
    return () => include.checked ? [{ index, color: color.value, shared: shared.checked }] : []
  }
  async function find(credentials?: { account: string; password: string }) {
    const current = generation
    status.textContent = 'Looking for calendars…'
    let menu: Menu
    try { menu = await request({ action: 'discover', credentials }) as Menu }
    finally { field('personal-key').value = ''; status.textContent = '' }
    if (current !== generation) return
    const rows = menu.choices.map(row)
    if (!rows.length) { status.textContent = 'No additional calendars found.'; return }
    login.hidden = true; form.hidden = false
    status.textContent = 'Choose calendars within five minutes. Unchecking a calendar never deletes events at Apple.'
    form.onsubmit = event => {
      event.preventDefault()
      const choices = rows.flatMap(read => read())
      if (!revision && !choices.length) { status.textContent = 'Choose at least one calendar.'; return }
      void run(async () => {
        await request({ action: 'save', ticket: menu.ticket, choices })
        reset(); status.textContent = 'Calendars saved. Open Today to see your selection.'
      })
    }
  }
  el('find-calendars').onclick = () => void run(async () => {
    reset()
    const result = await request({ action: 'status' }) as { revision: string | null }
    revision = result.revision
    if (revision) { remove.hidden = false; await find() }
    else login.hidden = false
  })
  login.onsubmit = event => {
    event.preventDefault()
    void run(() => find({ account: field('personal-apple').value.trim(), password: field('personal-key').value }))
  }
  remove.onclick = () => void run(async () => {
    if (!await confirmLoss(remove, 'Disconnect my iCloud calendars', 'These calendars will disappear from OurPanel, including ones you shared. Family and your events at Apple won’t change.')) return
    await request({ action: 'disconnect', revision })
    reset(); status.textContent = 'Personal calendars disconnected.'
  })
  window.addEventListener('pagehide', reset)
  return reset
}
