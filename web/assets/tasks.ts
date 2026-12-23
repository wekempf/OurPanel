import { loadToken } from './session.ts'

type Cadence = 'once' | 'daily' | 'weekly' | 'monthly'
type Task = { revision: string; title: string; assignee: string | null; due: string | null; repeat: Cadence }
type Done = Task & { completed: number; undo: boolean }
type Board = { open: Task[]; done: Done[]; edit: boolean }
const repeats = { once: '', daily: 'Daily', weekly: 'Weekly', monthly: 'Monthly' }

function element<K extends keyof HTMLElementTagNameMap>(name: K, text = '') {
  const item = document.createElement(name)
  item.textContent = text
  return item
}

export function mountTasks(root: HTMLElement, zone: string, today: string, signal: AbortSignal) {
  const rows = root.querySelector<HTMLElement>('[data-task-rows]')!
  const count = root.querySelector<HTMLElement>('[data-task-count]')!
  const person = root.querySelector<HTMLSelectElement>('[data-task-person]')!
  const names = root.querySelector<HTMLDataListElement>('datalist')!
  const message = root.querySelector<HTMLElement>('[data-task-message]')!
  const retry = root.querySelector<HTMLButtonElement>('[data-task-retry]')!
  const add = root.querySelector<HTMLButtonElement>('[data-task-new]')!
  const editor = root.querySelector<HTMLDialogElement>('dialog')!
  const form = editor.querySelector('form')!
  const field = (name: string) => form.elements.namedItem(name) as HTMLInputElement
  const repeat = editor.querySelector('select')!
  const remove = editor.querySelector<HTMLButtonElement>('[data-task-delete]')!
  const problem = editor.querySelector<HTMLElement>('[data-edit-error]')!
  const tabs = root.querySelectorAll<HTMLButtonElement>('[data-list]')
  let list = 'open'
  let board: Board | undefined
  let editing: Task | undefined
  let saving = false
  let reading: AbortController | undefined

  function notify(text: string, failed = false) {
    message.textContent = text
    retry.hidden = !failed
  }
  function schedule() {
    field('due').required = repeat.value !== 'once'
    editor.querySelector('small')!.hidden = !field('due').required
  }
  function edit(item?: Task) {
    editing = item
    editor.querySelector('h2')!.textContent = item ? 'Edit task' : 'Add task'
    problem.textContent = ''
    field('title').value = item?.title ?? ''
    field('assignee').value = item ? item.assignee ?? '' : person.value
    field('due').value = item ? item.due ?? '' : today
    repeat.value = item?.repeat ?? 'once'
    remove.hidden = !item
    schedule()
    editor.showModal()
  }
  function displayDate(iso: string) {
    if (iso === today) return 'Today'
    return new Date(iso + 'T00:00:00Z').toLocaleDateString(undefined, {
      timeZone: 'UTC', month: 'short', day: 'numeric', year: iso.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric',
    })
  }
  function card(item: Task | Done) {
    const row = element('div')
    row.className = 'task-card'
    const completed = 'completed' in item
    const information = element('div')
    const title = element('strong', item.title)
    const label = element('span', item.assignee ?? 'Anyone')
    label.className = 'task-owner'
    const meta = element('div')
    meta.append(label)
    if (item.repeat !== 'once') meta.append(element('span', '↻ ' + repeats[item.repeat]))
    if (completed) {
      meta.append(element('span', new Date(item.completed).toLocaleString(undefined, {
        timeZone: zone, month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit',
      })))
    } else if (item.due) {
      const date = element('span', displayDate(item.due))
      if (item.due < today) date.className = 'task-late'
      meta.append(date)
    }
    information.append(title, meta)
    if (!completed && board?.edit) {
      const check = element('button', '✓')
      check.className = 'task-check'
      check.setAttribute('aria-label', `Complete ${item.title}`)
      check.onclick = () => void change({ action: 'complete', revision: item.revision, zone }, 'Completed. Find it in Done to undo.')
      row.append(check)
    } else row.append(element('span', completed ? '✓' : '•'))
    row.append(information)
    if (board?.edit && (!completed || item.undo)) {
      const button = element('button', completed ? 'Undo' : 'Edit')
      button.setAttribute('aria-label', `${button.textContent} ${item.title}`)
      button.onclick = () => completed ? void change({ action: 'undo', revision: item.revision }, 'Returned to Open.') : edit(item)
      row.append(button)
    }
    return row
  }
  function render() {
    if (!board) return
    const selected = person.value
    const match = (task: Task) => !selected || task.assignee === selected
    const open = board.open.filter(match)
    const due = open.filter(item => item.due && item.due <= today)
    const done = board.done.filter(match)
    count.textContent = `${due.length} due by today · ${open.length} open`
    add.hidden = !board.edit
    root.querySelector<HTMLElement>('[data-task-readonly]')!.hidden = board.edit
    for (const tab of tabs) tab.setAttribute('aria-pressed', String(tab.dataset.list === list))
    const fragment = document.createDocumentFragment()
    function group(heading: string, tasks: (Task | Done)[]) {
      if (!tasks.length) return
      fragment.append(element('h2', `${heading} · ${tasks.length}`), ...tasks.map(card))
    }
    if (list === 'done') {
      group('Recently finished', done)
    } else {
      group('Overdue', due.filter(item => item.due! < today))
      group('Today', due.filter(item => item.due === today))
      if (list === 'open') {
        group('Coming up', open.filter(item => item.due && item.due > today))
        group('No due date', open.filter(item => !item.due))
      }
    }
    if (!fragment.childElementCount) {
      fragment.append(element('p', list === 'done' ? 'Completed tasks will appear here.' : list === 'today' ? 'All caught up for today!' : 'No open tasks here.'))
    }
    rows.replaceChildren(fragment)
  }
  async function reload(manual = false) {
    if (saving || reading || document.hidden) return
    const request = new AbortController()
    reading = request
    try {
      await loadToken()
      const response = await fetch('/tasks/data', {
        signal: AbortSignal.any([signal, request.signal, AbortSignal.timeout(10000)]),
        mode: 'same-origin', redirect: 'error', cache: 'no-store',
      })
      if (!response.ok) throw new Error()
      const next: Board = await response.json()
      if (request.signal.aborted) return
      if (manual || !retry.hidden) notify('')
      if (JSON.stringify(next) === JSON.stringify(board)) return
      board = next
      const selected = person.value
      const people = [...new Set([...next.open, ...next.done].flatMap(item => item.assignee ? [item.assignee] : []))].sort()
      names.replaceChildren(...people.map(name => new Option(name, name)))
      person.replaceChildren(new Option('Everyone', ''), ...people.map(name => new Option(name, name)))
      if (people.includes(selected)) person.value = selected
      render()
    } catch {
      if (!request.signal.aborted && !signal.aborted) notify('Can’t refresh the list. It may be out of date.', true)
    } finally { if (reading === request) reading = undefined }
  }
  async function change(body: object, success: string) {
    if (saving) return
    saving = true
    reading?.abort()
    reading = undefined
    problem.textContent = ''
    notify('Saving…')
    for (const control of root.querySelectorAll<HTMLButtonElement>('button, input, select')) control.disabled = true
    let failure = ''
    try {
      const csrf = await loadToken()
      const result = await fetch('/tasks/data', {
        method: 'POST', mode: 'same-origin', redirect: 'error', signal: AbortSignal.timeout(12000),
        headers: { 'Content-Type': 'application/json', 'X-CSRF-Token': csrf }, body: JSON.stringify(body),
      })
      if (result.ok) {
        if (editor.open) {
          editor.close()
          list = 'open'
          person.value = ''
          render()
        }
        notify(success)
      } else if (result.status === 409 || result.status === 422) failure = await result.text()
      else if ([401, 403].includes(result.status)) failure = 'Check your sign-in or panel access, then try again.'
      else failure = 'Couldn’t save. Check the list before retrying.'
    } catch { failure = 'Couldn’t confirm the change. Check the list before retrying.' }
    finally {
      saving = false
      for (const control of root.querySelectorAll<HTMLButtonElement>('button, input, select')) control.disabled = false
    }
    await reload()
    if (failure) {
      notify(failure, true)
      if (editor.open) problem.textContent = failure
    }
  }
  for (const tab of tabs) tab.onclick = () => { list = tab.dataset.list!; rows.scrollTop = 0; render() }
  person.onchange = () => { rows.scrollTop = 0; render() }
  retry.onclick = () => void reload(true)
  add.onclick = () => edit()
  repeat.onchange = schedule
  editor.oncancel = e => { if (saving) e.preventDefault() }
  editor.querySelector<HTMLButtonElement>('[data-task-cancel]')!.onclick = () => editor.close()
  remove.onclick = () => {
    if (editing && confirm('Delete this open task and stop any repeats?')) void change({ action: 'delete', revision: editing.revision }, 'Task deleted.')
  }
  form.onsubmit = event => {
    event.preventDefault()
    const task = { title: field('title').value, assignee: field('assignee').value, due: field('due').value || null, repeat: repeat.value }
    void change(editing ? { action: 'edit', revision: editing.revision, task } : { action: 'add', task }, 'Task saved.')
  }
  const timer = window.setInterval(() => void reload(), 30000)
  signal.addEventListener('abort', () => clearInterval(timer), { once: true })
  window.addEventListener('focus', () => void reload(), { signal })
  document.addEventListener('visibilitychange', () => void reload(), { signal })
  void reload()
  return (nextZone: string, nextDay: string) => {
    if (nextZone === zone && nextDay === today) return
    zone = nextZone
    today = nextDay
    render()
  }
}
