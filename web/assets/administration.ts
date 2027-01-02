import { nameEditor } from './name-editor.ts'
import { cancelConfirmation, confirmLoss } from './pages.ts'

type Member = { id: string; username: string; display: string; administrator: boolean; self: boolean; status: 'invited' | 'active' | 'disabled' }
type Rules = { methods: string; minutes: number; rp: string; minimum: number; common: boolean; uppercase: boolean; lowercase: boolean; digit: boolean; special: boolean }
type Panel = { id: string; current: boolean; name: string | null; registered: number }
type Snapshot = { people: Member[]; panels: Panel[]; rules: Rules }
type Link = { qr: string; link: string }
const el = (id: string) => document.getElementById(id)!
const input = (id: string) => el(id) as HTMLInputElement
const flags = ['common', 'uppercase', 'lowercase', 'digit', 'special'] as const

export function administration(request: (data: unknown) => Promise<unknown>, run: (work: () => Promise<void>) => Promise<void>, exit: () => void, clearCalendar: () => void, lock: () => void) {
  let timeout = 0
  let deadline = 0
  let timer = 0
  let generation = 0
  function hideLink() {
    el('share').hidden = true
    el('share-title').textContent = ''
    input('link').value = ''
    el('qr').removeAttribute('src')
  }
  function clear() {
    generation++
    cancelConfirmation(el('administration'))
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
    if (!el('administration').hidden && Date.now() >= deadline) { clear(); lock() }
  }
  document.addEventListener('visibilitychange', expire)
  window.addEventListener('pagehide', clear)
  el('hide-link').onclick = hideLink
  el('copy').onclick = () => void run(async () => {
    input('link').select()
    try { await navigator.clipboard.writeText(input('link').value); el('notice').textContent = 'Link copied.' }
    catch { el('notice').textContent = 'Copy the selected link and share it privately.' }
  })
  function reveal(result: Link, recipient: string) {
    if (el('administration').hidden) return
    el('share-title').textContent = `Private enrollment link for ${recipient}`
    input('link').value = result.link
    ;(el('qr') as HTMLImageElement).src = `data:image/svg+xml;base64,${result.qr}`
    el('share').hidden = false
    el('share-title').focus()
    el('share-title').scrollIntoView({ block: 'start' })
  }
  function member(person: Member) {
    const card = document.createElement('details')
    const summary = document.createElement('summary')
    summary.textContent = `${person.display} (${person.username}) · ${person.administrator ? 'Administrator' : 'Member'} · ${person.status}${person.self ? ' · You' : ''}`
    card.append(summary)
    if (person.status === 'invited') {
      card.open = true
      const help = document.createElement('p')
      help.textContent = 'Not enrolled yet. Already shared a link? They can still use it if valid. Replace link creates a new QR code and cancels the old one.'
      card.append(help)
    }
    function control(label: string, operation: string, warning?: string, effect?: string) {
      const button = document.createElement('button')
      button.textContent = label
      button.onclick = () => void run(async () => {
        if (warning && !await confirmLoss(card, label, warning, `${person.display} (${person.username})`)) return
        hideLink()
        const result = await request({ action: 'member', id: person.id, operation, confirmed: !!warning || !!effect })
        if (person.self && ['delete', 'demote', 'disable'].includes(operation)) { exit(); return }
        if (result) reveal(result as Link, person.display)
        await load()
      })
      if (!effect) { card.append(button); return }
      const review = document.createElement('details')
      const title = document.createElement('summary')
      title.textContent = label
      const description = document.createElement('p')
      description.textContent = effect
      button.textContent = `${label} · ${person.username}`
      review.append(title, description, button)
      card.append(review)
    }
    card.append(nameEditor('Username', person.username, 32, name => run(async () => {
      hideLink()
      await request({ action: 'member', id: person.id, operation: 'rename', confirmed: false, name })
      await load()
      el('notice').textContent = 'Username changed.'
    })))
    if (person.status === 'invited') {
      control('Replace link', 'replace', 'The previous invitation will stop working. Share the new link privately.')
      control('Revoke link', 'revoke', 'The current invitation will stop working. The username stays reserved.')
    } else {
      if (person.administrator) control('Make member', 'demote', undefined, 'Removes administrator access and signs this person out.')
      else control('Make administrator', 'promote', undefined, 'Grants full administrator access, including control over household accounts. This person will need to sign in again.')
      if (person.status === 'disabled') control('Enable', 'enable')
      else {
        control('Disable', 'disable', undefined, 'Signs this person out on all devices. You can enable the account again.')
        if (!person.self) control('Reset sign-in', 'reset', 'All credentials will be removed and every device signed out. Share the new enrollment link privately.')
      }
    }
    control('Delete account permanently', 'delete', 'This removes the account, its credentials and personal data. This cannot be undone.')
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
      await request({ action: 'revoke_panel', id: panel.id })
      await load()
    })
    card.append(name, button)
    return card
  }
  el('designate').onsubmit = event => {
    event.preventDefault()
    void run(async () => {
      await request({ action: 'designate', name: input('panel-name').value })
      input('panel-name').value = ''
      await load()
      if (!el('designate').hidden) el('panel-storage').textContent = 'Panel cookie not saved. Check browser permissions.'
    })
  }
  const policy = el('policy-fields') as HTMLFieldSetElement
  const editPolicy = el('edit-policy')
  const revertPolicy = el('revert-policy')
  function editingPolicy(edit: boolean) {
    policy.disabled = revertPolicy.hidden = el('save-policy').hidden = !edit
    editPolicy.hidden = edit
  }
  editPolicy.onclick = () => { editingPolicy(true); input('methods').focus() }
  async function load(enter = false) {
    if (!enter && el('administration').hidden) return
    const current = generation
    const { people, rules, panels } = await request({ action: 'view' }) as Snapshot
    if (current !== generation) return
    el('panel-list').replaceChildren(...panels.map(panelCard))
    const designated = panels.some(panel => panel.current)
    el('designate').hidden = designated
    el('panel-storage').textContent = ''
    if (designated) {
      let persistent = false
      try { persistent = await navigator.storage?.persist?.() ?? false } catch { /* Optional browser capability. */ }
      if (current !== generation) return
      if (!persistent) el('panel-storage').textContent = 'Storage is not guaranteed. The browser may remove drawings to free space.'
    }
    timeout = (rules.minutes || 2) * 60000
    el('admin-timeout').textContent = rules.minutes ? `Locks after ${rules.minutes} min of inactivity. Confirm your identity to return.` : 'Access is limited to this page. Confirm your identity again when you return.'
    el('members').replaceChildren(...people.map(member))
    function restorePolicy() {
      input('minutes').value = String(rules.minutes)
      input('length').value = String(rules.minimum)
      input('methods').value = rules.methods
      input('rp').value = rules.rp || location.hostname
      input('rp').readOnly = !!rules.rp
      for (const flag of flags) input(flag).checked = rules[flag]
      editingPolicy(false)
    }
    revertPolicy.onclick = () => { restorePolicy(); editPolicy.focus() }
    if (policy.disabled || el('administration').hidden) restorePolicy()
    el('administration').hidden = false
    activity()
  }
  const inviteAdmin = input('invite-admin')
  const grant = input('invite-grant')
  function roleChanged() {
    grant.checked = false
    grant.required = inviteAdmin.checked
    grant.parentElement!.hidden = !grant.required
  }
  inviteAdmin.onchange = roleChanged
  el('invite').onreset = () => queueMicrotask(roleChanged)
  el('invite').onsubmit = event => {
    event.preventDefault()
    void run(async () => {
      const administrator = inviteAdmin.checked
      if (administrator && !grant.checked) return
      hideLink()
      const display = input('invite-name').value
      const result = await request({ action: 'invite', username: input('invite-user').value, display, administrator, confirmed: administrator && grant.checked })
      ;(el('invite') as HTMLFormElement).reset()
      ;(el('invitation') as HTMLDetailsElement).open = false
      reveal(result as Link, display)
      await load()
    })
  }
  el('policy').onsubmit = event => {
    event.preventDefault()
    if (policy.disabled) return
    void run(async () => {
      await request({ action: 'policy', methods: input('methods').value, minutes: input('minutes').valueAsNumber,
        rp: input('rp').value, minimum: input('length').valueAsNumber, ...Object.fromEntries(flags.map(flag => [flag, input(flag).checked])) })
      clear()
      exit()
    })
  }
  return { clear, enter: () => load(true), activity }
}
