import { closePages, confirmLoss, finishPage, guardDraft, openPage } from './pages.ts'
import { loadToken, sameSiteRequest } from './session.ts'
import { iconChoices, type mountDecorations, type Source as ArtSource } from './decorations.ts'
import { decodeRepeat, encodeRepeat, weekday, weekdays } from './repeats.ts'

type Source = { id: string; name: string; mine: boolean; writable: boolean; shared: boolean }
type WindowData = { sources: Source[]; member: boolean; connection: number }
type Target = { series: string; version: string; occurrence?: string }
type Range = { start: string; end: string; zone: string }
type Draft = { title: string; description: string; location: string; start: string; end: string; allDay: boolean; zone: string; repeat: string; icon?: string }
function shift(day: string, amount: number) {
  const date = new Date(`${day}T00:00:00Z`)
  date.setUTCDate(date.getUTCDate() + amount)
  return date.toISOString().slice(0, 10)
}
class Unconfirmed extends Error {}
async function post(path: string, data: object, write = false) {
  const token = await loadToken()
  try {
    const response = await fetch('/calendar/' + path, { method: 'POST', cache: 'no-store', ...sameSiteRequest,
      headers: { 'X-CSRF-Token': token, 'Content-Type': 'application/json' }, body: JSON.stringify(data), signal: AbortSignal.timeout(32000) })
    if (write && response.status >= 500) throw new Unconfirmed()
    if (!response.ok) throw new Error(await response.text() || 'Check your sign-in and calendar permissions.')
    return await response.json()
  } catch (error) {
    if (write && (error instanceof TypeError || error instanceof DOMException || error instanceof SyntaxError)) throw new Unconfirmed()
    throw error
  }
}
function explain(error: unknown) {
  return error instanceof Unconfirmed ? 'Save not confirmed. Check the calendar before making any further changes.' :
    error instanceof Error && error.message ? error.message : 'Unable to open this calendar.'
}
export function mountEvents(root: HTMLElement, artwork: ReturnType<typeof mountDecorations>, reload: () => void, current: () => string) {
  const get = <T extends HTMLElement = HTMLElement>(selector: string) => root.querySelector<T>(selector)!
  const editor = get('[data-appointment]')
  if (!editor || !artwork) return
  const art = artwork
  const owner = get('[data-personal]')
  const note = get('[data-save-note]')
  note.querySelector('button')!.onclick = () => { note.hidden = true }
  const form = get<HTMLFormElement>('[data-event-form]')
  const fields = get<HTMLFieldSetElement>('[data-inputs]')
  const input = (name: string) => get<HTMLInputElement>(`[name=${name}]`)
  const destination = get<HTMLSelectElement>('[name=destination]')
  const status = get('[data-event-status]')
  const add = get<HTMLButtonElement>('[data-add-event]')
  const save = get<HTMLButtonElement>('[data-commit-event]')
  const remove = get<HTMLButtonElement>('[data-delete-event]')
  const revert = get<HTMLButtonElement>('[data-revert-event]')
  const zone = get<HTMLSelectElement>('[name=eventZone]')
  const personal = get<HTMLSelectElement>('[name=owned]')
  const tabs = get('[data-editor-tabs]')
  const eventTab = get<HTMLButtonElement>('#event-tab')
  const dayTab = get<HTMLButtonElement>('#day-tab')
  const content = get('.editor-content')
  const dayPanel = get('#day-panel')
  let artworkOnly = false, eventDirty = false, eventSaved = false
  let initial: { draft: Draft; calendar: string } | undefined
  let originalTitle = ''
  let artDate = ''
  const scroll = [0, 0]
  function showDay(day: boolean) {
    scroll[Number(form.hidden)] = content.scrollTop
    form.hidden = day; dayPanel.hidden = !day
    for (const button of [eventTab,dayTab]) {
      const selected = (button === dayTab) === day
      button.setAttribute('aria-selected', String(selected)); button.tabIndex = selected ? 0 : -1
    }
    content.scrollTop = scroll[Number(day)]!
    if (!artworkOnly && day && !art.dirty && (!art.ready || artDate !== input('startDay').value)) {
      artDate = input('startDay').value
      void art.open(artDate)
    }
    configure()
  }
  eventTab.onclick = () => showDay(false)
  dayTab.onclick = () => showDay(true)
  tabs.onkeydown = e => {
    if (!['ArrowRight','ArrowLeft','Home','End'].includes(e.key)) return
    e.preventDefault()
    const day = e.key === 'End' || e.key !== 'Home' && !form.hidden
    showDay(day); (day ? dayTab : eventTab).focus()
  }
  form.oninput = () => { eventDirty = true }
  function actions() {
    const unit = artworkOnly ? 'customization' : form.hidden ? 'day' : 'event'
    save.textContent = form.hidden && art.deleting ? 'Remove rule' : `Save ${unit}`
    revert.title = `Revert ${unit} changes`
    revert.setAttribute('aria-label', revert.title)
    eventTab.toggleAttribute('data-draft', eventDirty)
    dayTab.toggleAttribute('data-draft', art.dirty)
  }
  editor.addEventListener('input', actions)
  get('[data-art-remove]').addEventListener('click', actions)
  const checks = weekdays.map((day, i) => {
    const label = document.createElement('label')
    const check = document.createElement('input')
    check.type = 'checkbox'; check.value = day
    label.append(check, ['Sun','Mon','Tue','Wed','Thu','Fri','Sat'][i])
    get('[data-practice-days]').append(label)
    return check
  })
  let view: WindowData = { sources: [], member: false, connection: 0 }
  let range: Range, context: Range, connection: number
  let target: Target | undefined
  let busy = false, generation = 0
  let preferred = ''
  let recurring = false
  let rights = { create: false, edit: false, delete: false }
  const source = (id: string) => view.sources.find(s => s.id === id)
  function configure() {
    const allDay = input('allDay').checked
    for (const label of editor.querySelectorAll<HTMLElement>('[data-clock]')) label.hidden = allDay
    const frequency = input('cadence').value
    const basic = !!frequency && frequency !== 'custom'
    for (const label of editor.querySelectorAll<HTMLElement>('[data-basic]')) label.hidden = !basic
    get('[data-repeat-fields]').hidden = !!target?.occurrence
    get('[data-practice-days]').hidden = frequency !== 'WEEKLY'
    get('[data-advanced]').hidden = frequency !== 'custom'
    get('[data-times]').hidden = input('stop').value !== 'COUNT'
    get('[data-last]').hidden = input('stop').value !== 'UNTIL'
    get('[data-icon-choice]').hidden = destination.value.startsWith('icloud-') || !!target && destination.value === 'icloud'
    get('[data-audience]').textContent = source(destination.value)?.shared ? 'Visible to everyone on this dashboard' : 'Private · Only you'
    for (const field of fields.querySelectorAll<HTMLInputElement>('input,textarea,select')) {
      field.disabled = !!field.closest('[data-inputs] [hidden]')
    }
    destination.disabled = !!target
    input('allDay').disabled = !!target?.occurrence
    actions()
    save.disabled = busy
    remove.hidden = form.hidden || !target || destination.value.startsWith('icloud') && !(target.occurrence ? rights.edit : rights.delete)
  }
  form.onchange = configure
  destination.addEventListener('change', async () => {
    preferred = destination.value
    if (!preferred.startsWith('icloud-') || target) return
    const ticket = generation, calendar = preferred
    pending(true); status.textContent = 'Checking calendar…'
    try {
      const access = await post('sources', { action: 'access', connection, calendar })
      if (ticket !== generation) return
      status.textContent = access.create ? '' : 'This iCloud calendar is read-only. Choose another calendar.'
      if (!access.create) { preferred = destination.value = '' }
    } catch {
      if (ticket === generation) { preferred = destination.value = ''; status.textContent = 'Could not confirm access. Choose another calendar or retry.' }
    } finally {
      if (ticket === generation) { pending(false); configure() }
    }
  })
  function options() {
    const list = view.sources.filter(s => s.writable && (!s.id.startsWith('icloud') || (target ? rights.edit || rights.delete : s.id !== 'icloud' || rights.create)))
    destination.replaceChildren(...list.map(s => new Option(s.name, s.id)))
    if (!target && view.sources[0]?.id === 'icloud' && !rights.create) destination.add(new Option('Choose a writable calendar', ''), 0)
    destination.value = preferred || (view.sources[0]?.id === 'icloud' && !rights.create ? '' : list[0]?.id ?? '')
    configure()
  }
  function populate(draft: Draft) {
    const first = draft.start.slice(0, 10)
    input('summary').value = draft.title; input('place').value = draft.location; input('notes').value = draft.description
    input('allDay').checked = draft.allDay
    input('startDay').value = first; input('endDay').value = draft.allDay ? shift(draft.end, -1) : draft.end.slice(0, 10)
    input('startClock').value = draft.start.slice(11, 19) || '09:00'; input('endClock').value = draft.end.slice(11, 19) || '10:00'
    zone.replaceChildren(...[...new Set([draft.zone, 'UTC', ...Intl.supportedValuesOf('timeZone')])].map(z => new Option(z,z)))
    const repeat = decodeRepeat(draft.repeat, first)
    input('cadence').value = repeat.frequency; input('every').value = repeat.interval; input('stop').value = repeat.ends
    input('amount').value = repeat.times; input('last').value = repeat.until; input('rrule').value = repeat.custom
    for (const check of checks) check.checked = repeat.days.includes(check.value)
    iconChoices(get('[data-icon-choice] [data-icon-grid]'), 'eventIcon', draft.icon ?? '', target?.occurrence ? 'Inherit' : 'Automatic')
    let before = first
    input('startDay').onchange = () => {
      const next = input('startDay').value
      if (input('endDay').value === before || input('endDay').value < next) input('endDay').value = next
      if (checks.filter(c => c.checked).length === 1) for (const c of checks) c.checked = c.value === weekday(next)
      before = next
    }
  }
  function pending(value: boolean) {
    busy = value; fields.disabled = remove.disabled = save.disabled = revert.disabled = value
    content.inert = tabs.inert = value
  }
  async function open(when: string, calendar = '', edit?: Target, day = false) {
    if (!editor.hidden || busy || add.hidden) return
    const ticket = ++generation
    target = edit; preferred = calendar; context = range; connection = view.connection
    get('#appointment-title').textContent = target ? target.occurrence ? 'Edit this occurrence' : recurring ? 'Edit entire series' : 'Edit event' : view.member ? 'Calendar entry' : 'Add event'
    art.clear(); artworkOnly = eventDirty = eventSaved = false; artDate = ''
    tabs.hidden = !view.member; editor.toggleAttribute('data-member', view.member)
    scroll.fill(0); content.scrollTop = 0; form.hidden = false; dayPanel.hidden = true
    actions()
    get('[data-manage]').hidden = !view.member || !!target
    fields.hidden = true; remove.hidden = true; pending(true); status.textContent = 'Checking calendar…'
    openPage(editor)
    try {
      let warning = ''
      rights = { create:false, edit:false, delete:false }
      const checking = target ? calendar : 'icloud'
      if (checking.startsWith('icloud') && source(checking)?.writable) {
        try { rights = await post('sources', {action:'access',connection,calendar:checking}) } catch { warning = 'Could not confirm iCloud access. Choose another calendar or try again.' }
        if (!rights.create && !target && !warning) warning = 'iCloud is read-only. Choose another calendar.'
      }
      if (ticket !== generation) return
      if (target && calendar.startsWith('icloud') && !rights.edit && !rights.delete) throw new Error(warning || 'This iCloud calendar is read-only.')
      const date = when.slice(0,10), time = when.slice(11,16)
      const end = time ? new Date(Date.parse(`${date}T${time}:00Z`) + 3600000).toISOString().slice(0,16) : shift(date,1)
      const draft: Draft = target ? await post('edit',{action:'inspect',range:context,calendar,target,connection}) :
        {title:'',location:'',description:'',start:time ? `${date}T${time}` : date,end,zone:range.zone,allDay:!time,repeat:''}
      if (ticket !== generation) return
      originalTitle = target?.occurrence ? `${draft.title} · ${draft.start.slice(0, 10)}` : draft.title
      fields.hidden = false; pending(false); populate(draft); options(); status.textContent = warning
      initial = { draft, calendar: destination.value }
      showDay(day && view.member)
    } catch (e) { if (ticket === generation) { busy = false; status.textContent = explain(e) } }
  }
  function draft(): Draft {
    const first = input('startDay').value, last = input('endDay').value, allDay = input('allDay').checked
    const days = checks.filter(c => c.checked).map(c => c.value)
    if (!target?.occurrence && input('cadence').value === 'WEEKLY' && !days.includes(weekday(first))) throw new Error('Include the first weekday in the repeat pattern or change the start date.')
    if (last < first || !allDay && last === first && input('endClock').value <= input('startClock').value) throw new Error('Choose an end after the start.')
    const repeat = target?.occurrence ? '' : encodeRepeat({ frequency:input('cadence').value, interval:input('every').value, days,
      ends:input('stop').value,times:input('amount').value,until:input('last').value,custom:input('rrule').value })
    return { title:input('summary').value, description:input('notes').value,location:input('place').value,allDay,zone:zone.value,repeat,
      start:allDay ? first : `${first}T${input('startClock').value}`,end:allDay ? shift(last,1) : `${last}T${input('endClock').value}` }
  }
  async function submit(deleting: boolean) {
    if (busy || fields.hidden && !artworkOnly) return
    if (deleting && art.dirty) { status.textContent = 'Save or discard your Day changes before deleting the event.'; return }
    if (deleting) {
      if (!target) return
      const action = target.occurrence ? 'Delete this occurrence' : recurring ? 'Delete entire series' : 'Delete event'
      const scope = target.occurrence ? 'Other occurrences will stay on the calendar. ' : recurring ? 'All occurrences, including exceptions, will be removed. ' : ''
      if (!await confirmLoss(editor, action, scope + 'This cannot be undone.', originalTitle)) return
    }
    const writeEvent = !form.hidden
    if (!writeEvent && (!art.ready || !art.dirty)) { status.textContent = 'Choose a theme or icon, or make a change before saving.'; return }
    const ticket = generation
    try {
      if (writeEvent && !deleting) {
        if (!form.checkValidity()) { showDay(false); form.reportValidity(); return }
        if (!destination.value || (target ? destination.value.startsWith('icloud') && !rights.edit : destination.value === 'icloud' && !rights.create)) throw new Error('Choose a writable calendar.')
      }
      const data = !writeEvent ? null : deleting ? {action:'delete',target} : {action:target ? 'update' : 'create',target,draft:draft(),icon:destination.value.startsWith('icloud-') ? undefined : form.querySelector<HTMLInputElement>('[name=eventIcon]:checked')?.value}
      if (!writeEvent && !art.form.reportValidity()) return
      pending(true); status.textContent = 'Saving…'
      if (!data) {
        await art.submit()
        if (ticket !== generation) return
        if (eventDirty) {
          art.clear(); artDate = ''; pending(false); showDay(false)
          status.textContent = 'Day saved. Your event is still a draft.'
          reload()
          return
        }
      } else {
        const result = await post('edit',{ ...data,calendar:destination.value,connection,range:context },true)
        if (ticket !== generation) return
        const warnings = []
        if (result.iconFailed) warnings.push('Event saved. Set its icon separately in event details.')
        if (result.refreshFailed) warnings.push('Saved to iCloud. Other views may need a manual refresh.')
        note.querySelector('span')!.textContent = warnings.join(' ')
        note.hidden = !warnings.length
        if (art.dirty) {
          // Retire the successful event write. A retry on Day must never
          // create a second appointment or reuse the old provider revision.
          eventDirty = false; eventSaved = true; tabs.hidden = true
          get('#appointment-title').textContent = 'Customize day'
          pending(false); showDay(true)
          status.textContent = ['Event saved. Day changes are still a draft.', ...warnings].join(' ')
          reload()
          return
        }
      }
      closePages(root); reload()
    } catch (e) {
      if (ticket !== generation) return
      pending(false)
      status.textContent = explain(e)
      if (e instanceof Unconfirmed) { save.disabled = remove.disabled = content.inert = tabs.inert = true; reload() }
    }
  }
  form.onsubmit = e => { e.preventDefault(); void submit(false) }
  save.onclick = () => void submit(false)
  remove.onclick = () => void submit(true)
  function discardEntry() {
    if (eventSaved) closePages(root)
    else finishPage(editor)
  }
  revert.onclick = () => {
    if (busy) return
    status.textContent = ''
    if (form.hidden && eventDirty) {
      art.clear(); artDate = ''; showDay(false)
    } else if (!form.hidden && art.dirty && initial) {
      eventDirty = false; preferred = initial.calendar
      populate(initial.draft); options(); showDay(true)
    } else discardEntry()
  }
  editor.addEventListener('pageleave', () => {
    generation++; originalTitle = ''; initial = undefined; eventDirty = false
    pending(false); form.reset(); art.clear()
    eventSaved = false
  })
  guardDraft(editor, () => busy && (!fields.hidden || artworkOnly), () => eventDirty || art.dirty, 'Discard calendar changes', discardEntry)
  add.onclick = () => void open(current())
  get('[data-customize]').onclick = () => void open(current(), '', undefined, true)
  root.addEventListener('customize-event', e => {
    if (!view.member || !editor.hidden) return
    artworkOnly = true; eventSaved = eventDirty = false; target = undefined; tabs.hidden = true
    status.textContent = ''; get('#appointment-title').textContent = 'Customize event'
    editor.setAttribute('data-member', ''); pending(false); showDay(true)
    openPage(editor); void art.open('', (e as CustomEvent<ArtSource>).detail)
  })
  const publish = input('publish')
  function sharing() {
    publish.checked = false
    publish.required = input('shared').checked && !source(personal.value)?.shared
    publish.parentElement!.hidden = !publish.required
  }
  input('shared').onchange = sharing
  let calendarDirty = false
  personal.onchange = () => {
    calendarDirty = personal.disabled = false
    const selected = source(personal.value)
    input('calendarName').value = selected?.name ?? ''; input('shared').checked = selected?.shared ?? false
    sharing()
  }
  get('[data-manage]').onclick = () => {
    personal.replaceChildren(new Option('New calendar',''),...view.sources.filter(s => s.mine && !s.id.startsWith('icloud-')).map(s => new Option(s.name,s.id)))
    personal.dispatchEvent(new Event('change')); get('[data-personal] p').textContent = ''; openPage(owner, get('[data-manage]'))
  }
  const ownerForm = owner.querySelector('form')!
  const saveCalendar = ownerForm.querySelector<HTMLButtonElement>('[type=submit]')!
  const revertCalendar = get<HTMLButtonElement>('[data-revert-calendar]')
  ownerForm.oninput = event => { if (event.target !== personal) calendarDirty = personal.disabled = true }
  revertCalendar.onclick = () => { if (!saveCalendar.disabled) finishPage(owner) }
  guardDraft(owner, () => saveCalendar.disabled, () => calendarDirty, 'Discard calendar changes')
  ownerForm.onsubmit = async e => {
    e.preventDefault()
    if (saveCalendar.disabled) return
    const shared = input('shared').checked
    if (shared && !source(personal.value)?.shared && !publish.checked) { sharing(); publish.reportValidity(); return }
    saveCalendar.disabled = revertCalendar.disabled = ownerForm.inert = true
    try {
      await post('sources',{action:'personal',id:personal.value || null,name:input('calendarName').value,shared},true)
      finishPage(owner); preferred = destination.value; reload()
    } catch (error) { get('[data-personal] p').textContent = explain(error) } finally { saveCalendar.disabled = revertCalendar.disabled = ownerForm.inert = false }
  }
  return {
    open,
    update(next: WindowData, period: Range) {
      if (view.member && !next.member || view.sources.some(s => !next.sources.some(n => n.id === s.id))) {
        closePages(root)
      }
      const changed = JSON.stringify(view.sources) !== JSON.stringify(next.sources)
      view = next; range = period; add.hidden = !next.sources.some(s => s.writable)
      if (changed && !editor.hidden && !busy && !target) options()
    },
    event(props: Record<string, string>) {
      recurring = !!props.occurrence
      const cal = source(props.calendar)
      get('[data-event-source]').textContent = (cal?.name ?? 'Calendar') + (cal?.writable ? '' : ' · Read only')
      const edit = get<HTMLButtonElement>('[data-alter]'), all = get<HTMLButtonElement>('[data-series]')
      edit.hidden = !cal?.writable || !props.version; all.hidden = edit.hidden || !props.occurrence
      edit.textContent = props.occurrence ? 'Edit this occurrence' : 'Edit event'
      const change = (one: boolean) => open(current(),props.calendar,{ series:props.series,version:props.version,occurrence:one ? props.occurrence : undefined })
      edit.onclick = () => void change(true); all.onclick = () => void change(false)
      if (props.calendar !== 'icloud') get('[data-event-edit]').hidden = true
    },
  }
}
