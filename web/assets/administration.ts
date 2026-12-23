type Member = { id: string; username: string; display: string; administrator: boolean; self: boolean; status: 'invited' | 'active' | 'disabled' }
type Rules = { methods: string; minutes: number; rp: string; minimum: number; common: boolean; uppercase: boolean; lowercase: boolean; digit: boolean; special: boolean }
type Panel = { id: string; current: boolean; name: string | null; registered: number }
type Snapshot = { people: Member[]; panels: Panel[]; rules: Rules }
type Link = { qr: string; link: string }
const el = (id: string) => document.getElementById(id)!
const input = (id: string) => el(id) as HTMLInputElement
const flags = ['common', 'uppercase', 'lowercase', 'digit', 'special'] as const

export function administration(request: (data: unknown) => Promise<unknown>, run: (work: () => Promise<void>) => Promise<void>, exit: () => void, clearCalendar: () => void) {
  let timeout = 0
  let deadline = 0
  let timer = 0
  function hideLink() {
    el('share').hidden = true
    input('link').value = ''
    el('qr').removeAttribute('src')
  }
  function clear() {
    clearCalendar()
    clearTimeout(timer)
    hideLink()
    el('administration').hidden = true
    el('members').replaceChildren()
    el('panel-list').replaceChildren()
    el('panel-storage').textContent = ''
    for (const form of el('administration').querySelectorAll('form')) form.reset()
  }
  function activity() {
    if (el('administration').hidden) return
    clearTimeout(timer)
    deadline = Date.now() + timeout
    timer = window.setTimeout(expire, timeout)
  }
  function expire() {
    if (!el('administration').hidden && Date.now() >= deadline) { clear(); exit() }
  }
  document.addEventListener('visibilitychange', expire)
  window.addEventListener('pagehide', clear)
  el('hide-link').onclick = hideLink
  el('copy').onclick = () => void run(async () => {
    input('link').select()
    try { await navigator.clipboard.writeText(input('link').value); el('notice').textContent = 'Link copied.' }
    catch { el('notice').textContent = 'Copy the selected link and share it privately.' }
  })
  function reveal(result: Link) {
    input('link').value = result.link
    ;(el('qr') as HTMLImageElement).src = `data:image/svg+xml;base64,${result.qr}`
    el('share').hidden = false
    input('link').focus()
  }
  function member(person: Member) {
    const card = document.createElement('details')
    const summary = document.createElement('summary')
    summary.textContent = `${person.display} (${person.username}) · ${person.administrator ? 'Administrator' : 'Member'} · ${person.status}${person.self ? ' · You' : ''}`
    card.append(summary)
    function control(label: string, operation: string, warning?: string) {
      const button = document.createElement('button')
      button.textContent = label
      button.onclick = () => void run(async () => {
        if (warning && !confirm(`${person.username}: ${warning}`)) return
        const name = operation === 'rename' ? prompt('New username', person.username) : undefined
        if (name === null) return
        hideLink()
        const result = await request({ action: 'member', id: person.id, operation, confirmed: !!warning, name })
        if (person.self && ['delete', 'demote', 'disable'].includes(operation)) { exit(); return }
        await load()
        if (result) reveal(result as Link)
      })
      card.append(button)
    }
    control('Rename username', 'rename')
    if (person.status === 'invited') {
      control('Replace link', 'replace', 'Replace the previous link?')
      control('Revoke link', 'revoke', 'Revoke the enrollment link?')
    } else {
      if (person.administrator) control('Make member', 'demote', 'Remove administrator access?')
      else control('Make administrator', 'promote', 'Grant full administration access?')
      if (person.status === 'disabled') control('Enable', 'enable')
      else {
        control('Disable', 'disable', 'Disable this account and sign out its devices?')
        if (!person.self) control('Reset sign-in', 'reset', 'Remove all credentials, sign out every device and create a new link?')
      }
    }
    control('Delete permanently', 'delete', 'Permanently delete this account, its credentials and personal data? This cannot be undone.')
    return card
  }
  function panelCard(panel: Panel) {
    const card = document.createElement('article')
    const name = document.createElement('p')
    const date = new Date(panel.registered * 1000).toLocaleString()
    name.textContent = `${panel.name || 'Household panel'} · ${date}${panel.current ? ' · This browser' : ''}`
    const button = document.createElement('button')
    button.textContent = 'Remove panel'
    button.onclick = () => void run(async () => {
      if (!confirm(`Remove ${name.textContent}? This hides the board without deleting local data.`)) return
      await request({ action: 'revoke_panel', id: panel.id })
      await load()
    })
    card.append(name, button)
    return card
  }
  el('designate').onsubmit = event => {
    event.preventDefault()
    void run(async () => {
      if (!confirm('Let everyone using this browser share a local board, even when signed out?')) return
      await request({ action: 'designate', name: input('panel-name').value })
      input('panel-name').value = ''
      await load()
      if (!el('designate').hidden) el('panel-storage').textContent = 'Panel cookie not saved. Check browser permissions.'
    })
  }
  async function load() {
    const { people, rules, panels } = await request({ action: 'view' }) as Snapshot
    el('panel-list').replaceChildren(...panels.map(panelCard))
    const designated = panels.some(panel => panel.current)
    el('designate').hidden = designated
    el('panel-storage').textContent = ''
    if (designated) {
      let persistent = false
      try { persistent = await navigator.storage?.persist?.() ?? false } catch { /* Optional browser capability. */ }
      if (!persistent) el('panel-storage').textContent = 'Storage is not guaranteed. The browser may remove drawings to free space.'
    }
    timeout = (rules.minutes || 2) * 60000
    el('members').replaceChildren(...people.map(member))
    input('minutes').value = String(rules.minutes)
    input('length').value = String(rules.minimum)
    input('methods').value = rules.methods
    input('rp').value = rules.rp || location.hostname
    input('rp').readOnly = !!rules.rp
    for (const flag of flags) input(flag).checked = rules[flag]
    el('administration').hidden = false
    activity()
  }
  el('invite').onsubmit = event => {
    event.preventDefault()
    void run(async () => {
      const administrator = input('invite-admin').checked
      if (administrator && !confirm('Invite this person as a full administrator?')) return
      hideLink()
      const result = await request({ action: 'invite', username: input('invite-user').value, display: input('invite-name').value, administrator, confirmed: administrator })
      ;(el('invite') as HTMLFormElement).reset()
      await load()
      reveal(result as Link)
    })
  }
  el('policy').onsubmit = event => {
    event.preventDefault()
    void run(async () => {
      await request({ action: 'policy', methods: input('methods').value, minutes: input('minutes').valueAsNumber,
        rp: input('rp').value, minimum: input('length').valueAsNumber, ...Object.fromEntries(flags.map(flag => [flag, input(flag).checked])) })
      clear()
      exit()
    })
  }
  return { clear, load, activity }
}
