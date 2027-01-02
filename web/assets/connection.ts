import { confirmLoss } from './pages.ts'

type Status = { reuse: boolean; linkable: boolean; revision: number; available: boolean; name: string | null }
type Choices = { ticket: string; names: string[] }
const el = (id: string) => document.getElementById(id)!

export function connection(request: (data: unknown) => Promise<unknown>, run: (work: () => Promise<void>) => Promise<void>) {
  const details = el('connection') as HTMLDetailsElement
  const status = el('calendar-state')
  const login = el('calendar-login') as HTMLFormElement
  const owner = el('link-owner') as HTMLFormElement
  const choice = el('calendar-choice') as HTMLFormElement
  const list = el('calendar-list') as HTMLSelectElement
  const saved = el('calendar-saved')
  const disconnect = el('calendar-disconnect')
  const cleanup = el('calendar-cleanup')
  let revision = -1
  let ticket = ''
  let epoch = 0
  function reset() {
    ticket = ''
    login.reset()
    owner.reset()
    list.replaceChildren()
    choice.hidden = true
    login.hidden = false
  }
  function clear() {
    ++epoch
    reset()
    details.open = false
    status.textContent = ''
    disconnect.hidden = cleanup.hidden = el('calendar-actions').hidden = true
  }
  async function load(message = '') {
    const start = epoch
    const current = await request({ action: 'status' }) as Status
    if (start !== epoch) return
    reset()
    revision = current.revision
    status.textContent = message + (current.name === null ? 'No connected calendar.' : `Selected: ${current.name || 'Untitled calendar'}.`)
    if (!current.available) status.textContent += ' Ask the operator to configure OpenBao.'
    el('calendar-actions').hidden = !current.available
    owner.hidden = !current.linkable
    saved.hidden = !current.reuse
    disconnect.hidden = current.name === null
  }
  async function find(credentials?: { account: string; password: string }) {
    const start = epoch
    reset()
    status.textContent = 'Checking iCloud…'
    try {
      const result = await request({ action: 'discover', revision, credentials }) as Choices
      if (start !== epoch) return
      if (!result.names.length) { status.textContent = 'No event calendars found. Nothing changed.'; return }
      ticket = result.ticket
      list.replaceChildren(...result.names.map((name, i) => new Option(name || `Calendar ${i + 1}`, String(i))))
      status.textContent = 'Account verified. Choose a calendar within five minutes. Nothing has been saved yet.'
      choice.hidden = false
      login.hidden = saved.hidden = true
      list.focus()
    } catch (error) {
      if (start === epoch) status.textContent = 'Test failed. No settings changed.'
      throw error
    }
  }
  async function change(data: unknown, message: string) {
    const start = epoch
    reset()
    status.textContent = 'Updating calendar…'
    try { await request(data) } catch (error) {
      if (start === epoch) status.textContent = 'Check the current settings before trying again.'
      throw error
    }
    if (start !== epoch) return
    await load(message)
    if (start !== epoch) return
    try { await request({ action: 'cleanup' }); cleanup.hidden = true }
    catch {
      if (start !== epoch) return
      cleanup.hidden = false
      status.textContent += ' Previous credential cleanup is pending.'
    }
  }
  details.ontoggle = () => {
    if (details.open) void run(() => load())
    else clear()
  }
  el('calendar-status').onclick = () => void run(() => load())
  owner.onsubmit = event => {
    event.preventDefault()
    void run(() => change({ action: 'link', revision }, 'Linked. Return to My Account → Calendars to choose calendars. '))
  }
  saved.onclick = () => void run(() => find())
  login.onsubmit = event => {
    event.preventDefault()
    void run(() => find({ account: (el('apple-account') as HTMLInputElement).value.trim(), password: (el('apple-password') as HTMLInputElement).value }))
  }
  choice.onsubmit = event => {
    event.preventDefault()
    void run(() => change({ action: 'save', ticket, index: list.selectedIndex }, 'Saved. Event synchronization is separate. '))
  }
  el('calendar-cancel').onclick = () => void run(async () => {
    reset()
    await request({ action: 'cancel' })
    await load()
  })
  disconnect.onclick = () => void run(async () => {
    if (await confirmLoss(disconnect, 'Disconnect Family calendar', 'This removes Family from every dashboard and disconnects personal calendars using this login. Revoke the app-specific password separately at Apple.')) {
      await change({ action: 'disconnect', revision }, 'Disconnected. ')
    }
  })
  cleanup.onclick = () => void run(async () => {
    await request({ action: 'cleanup' })
    cleanup.hidden = true
    await load('Cleanup checked. ')
  })
  return clear
}
