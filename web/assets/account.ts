import { nameEditor } from './name-editor.ts'
import { confirmLoss } from './pages.ts'
import { personalCalendars } from './personal-calendars.ts'
import { browserSession } from './session.ts'
import { administration } from './administration.ts'
import { connection } from './connection.ts'
import { pictureEditor } from './crop.ts'
import { changes, identityChanged, type Picture } from './picture.ts'

type Passkey = { id: string; label: string; created: number; used: number | null }
type Device = { id: string; current: boolean; created: number; used: number }
type User = Picture & { remoteAdministrator: boolean; elevated: boolean; username: string; display: string; administrator: boolean; fresh: boolean; password: boolean; keys: Passkey[]; suggestion: string; devices: Device[] }
type Details = { calendars?: boolean; user?: User; passkeys: boolean; passwords: boolean; minimum: number }
const el = (id: string) => document.getElementById(id)!
const field = (id: string) => el(id) as HTMLInputElement
const error = el('error')
const notice = el('notice')
const back = el('account-back') as HTMLAnchorElement
const originPage = location.hash.slice('#from-'.length)
if (location.hash.startsWith('#from-') && ['tasks', 'whiteboard', 'settings'].includes(originPage)) {
  back.href = `/${originPage}`
} else if (location.hash === '#panels') back.href = '/settings'
const abort = new AbortController()
let session: Awaited<ReturnType<typeof browserSession>>
let signedIn = false
let elevating = false
let busy = false
class Failure extends Error {}

try {
  const mode = localStorage.getItem('ourpanel.display.mode')
  const hour = new Date().getHours()
  document.documentElement.dataset.mode = mode === 'night' || (mode !== 'day' && (hour < 7 || hour >= 19)) ? 'night' : 'day'
} catch { /* Account access does not depend on device preferences. */ }
function showError(reason: unknown) {
  error.textContent = reason instanceof Failure ? reason.message : reason instanceof DOMException && reason.name === 'TimeoutError' ?
    'OurPanel took too long to respond. Check your connection and try again.' : reason instanceof DOMException ?
    'Couldn’t use that passkey. Try again or choose another sign-in method.' : 'Couldn’t contact OurPanel. Try again.'
  error.focus()
}
async function run(work: () => Promise<void>) {
  if (busy) return
  busy = true
  const opener = document.activeElement
  error.textContent = notice.textContent = ''
  document.querySelectorAll('button').forEach(button => { button.disabled = true })
  try { await work() } catch (reason) { showError(reason) } finally {
    document.querySelectorAll('button').forEach(button => { button.disabled = false })
    busy = false
    if (document.activeElement === document.body && opener instanceof HTMLButtonElement) opener.focus({ preventScroll: true })
  }
}
async function send(path: string, data?: unknown) {
  const response = await session.request('/account/' + path, data === undefined ? { signal: AbortSignal.timeout(10000) } : {
    method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(data),
  })
  if (!response.ok) {
    if (path === 'verify' && response.status === 403) {
      throw new Failure('OurPanel couldn’t verify this browser session. Reload the page and try again.')
    }
    if ((response.status === 401 || response.status === 403) && path !== 'verify') {
      el('security').hidden = true
      el('verify').hidden = false
      if (path === 'administration' || path === 'calendar') {
        admin.clear()
        promptAdmin()
      }
      if (response.status === 401) { location.replace('/account'); throw new Failure('Please sign in again.') }
      throw new Failure('Confirm it’s you again, then retry the change.')
    }
    const message = response.headers.get('content-type')?.startsWith('text/plain') ? await response.text() : ''
    throw new Failure(message || 'This request couldn’t be completed. Try again.')
  }
  if (response.status !== 204) return response.json()
}
function date(seconds: number) { return new Date(seconds * 1000).toLocaleString() }
function button(text: string, action: () => Promise<void>) {
  const control = document.createElement('button')
  control.type = 'button'
  control.textContent = text
  control.addEventListener('click', () => void run(action))
  return control
}
async function change(data: unknown, message: string) {
  await send('security', data)
  await load()
  notice.textContent = message
}
function keyCard(key: Passkey) {
  const card = document.createElement('fieldset')
  const name = nameEditor('Passkey name', key.label, 80, label => run(() =>
    change({ action: 'rename', id: key.id, label }, 'Passkey renamed.')))
  const info = document.createElement('p')
  info.textContent = `Added ${date(key.created)} · ${key.used === null ? 'Never used' : 'Last used ' + date(key.used)}`
  card.append(name, info,
    button('Remove passkey', async () => {
      if (await confirmLoss(card, 'Remove passkey', 'This passkey will no longer sign you in. A copy may remain in your password manager.', key.label)) {
        await change({ action: 'remove', id: key.id }, 'Passkey removed.')
      }
    }))
  return card
}
function deviceCard(device: Device) {
  const card = document.createElement('fieldset')
  const text = document.createElement('p')
  text.textContent = `${device.current ? 'This device' : 'Other device'} · Signed in ${date(device.created)} · Active ${date(device.used)}`
  card.append(text)
  if (!device.current) card.append(button('Sign out this device', () => change({ action: 'revoke', device: device.id }, 'Device signed out.')))
  return card
}
const picture = pictureEditor(async (owner, png) => {
  const response = await session.request('/account/picture', {
    method: png ? 'POST' : 'DELETE', body: png,
    headers: { 'X-Picture-Owner': owner, 'Content-Type': 'image/png' },
  })
  if (!response.ok) throw new Failure()
  await load()
  notice.textContent = png ? 'Picture saved.' : 'Picture removed.'
})
async function load() {
  const details: Details = await send('details')
  const { user } = details
  signedIn = !!user
  picture(user)
  el('title').textContent = user ? 'My Account' : 'Sign in'
  el('profile').hidden = !user
  resetCalendars()
  el('my-calendars').hidden = !details.calendars
  el('find-calendars').hidden = !user?.fresh
  if (!user?.fresh) el('personal-status').textContent = 'Confirm your identity below to choose calendars.'
  el('admin').hidden = !user?.administrator
  el('remote-admin').hidden = !user?.remoteAdministrator
  el('verify').hidden = !!user?.fresh
  el('security').hidden = !user
  el('verify-help').hidden = !!user?.fresh
  const passkey = details.passkeys && (!user || user.keys.length > 0)
  const password = details.passwords && (!user || user.password)
  el('passkey').hidden = !passkey
  el('named').hidden = !passkey || signedIn
  el('user-label').hidden = signedIn
  el('fallback').hidden = signedIn && !password
  el('fallback').querySelector('summary')!.textContent = signedIn ? 'Use your password' : password ? 'Use a username or password' : 'Use a username'
  ;(el('fallback') as HTMLDetailsElement).open = !passkey
  el('password-fields').hidden = !password
  el('use-password').textContent = signedIn ? 'Confirm password' : 'Sign in'
  if (!user) return
  el('identity').textContent = `${user.username} · ${user.administrator || user.remoteAdministrator ? 'Administrator' : 'Member'}`
  if (!namePending && el('name-retry').hidden) field('display').value = user.display
  field('label').value = user.suggestion
  el('keys').replaceChildren(...user.keys.map(keyCard))
  if (!user.keys.length) el('keys').textContent = 'No passkeys yet.'
  el('devices').replaceChildren(...user.devices.map(deviceCard))
  for (const action of el('security').querySelectorAll<HTMLButtonElement>('button')) {
    if (!action.closest('.name-editor')) action.hidden = !user.fresh
  }
  for (const card of el('keys').querySelectorAll('fieldset')) {
    card.disabled = !user.fresh
    card.querySelector<HTMLButtonElement>('.primary')!.hidden = !user.fresh
  }
  el('add').hidden = !details.passkeys || !user.fresh
  el('change').hidden = !details.passwords || !user.fresh
  el('minimum').textContent = `Use ${details.minimum}–128 characters.`
  return user
}
async function followAdminLink(user?: User) {
  if (!user?.administrator || !['#panels', '#administration'].includes(location.hash)) return
  if (user.elevated) await enterAdmin()
  else promptAdmin()
}
async function verify(method: 'password' | 'passkey', username?: string) {
  const purpose = elevating ? 'administration' : signedIn ? 'personal' : 'login'
  const password = field('password')
  const proof = method === 'password' ? { method, username: field('username').value, password: password.value } : { method, username }
  const result = await send('verify', { purpose, proof })
  if (method === 'passkey') {
    if (!window.PublicKeyCredential?.parseRequestOptionsFromJSON) throw new Failure('This browser cannot use passkeys. Try a newer browser or your password.')
    const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(result.options.publicKey)
    const assertion = await navigator.credentials.get({ publicKey })
    if (!(assertion instanceof PublicKeyCredential)) throw new Failure('Sign-in cancelled.')
    const rotation = await send('verify', { purpose, proof: { method: 'assertion', ticket: result.ticket, response: assertion.toJSON() } })
    session.rotate(rotation)
  } else { session.rotate(result) }
  password.value = ''
  if (purpose === 'administration') {
    await enterAdmin()
    return
  }
  const user = await load()
  notice.textContent = purpose === 'login' ? 'Signed in.' : 'Identity confirmed.'
  if (purpose === 'login') await followAdminLink(user)
}
const resetCalendars = personalCalendars(data => send('calendars',data),run)
const clearCalendar = connection(data => send('calendar', data), run)
const admin = administration(data => send('administration', data), run, () => location.replace('/account'), clearCalendar, lockAdmin)
function lockAdmin() {
  session.forgetDocument()
  promptAdmin()
  notice.textContent = 'Administration locked. Confirm your identity to return. Previously shared invitations still work until used, replaced, revoked or expired.'
}
function promptAdmin() {
  elevating = true
  el('title').textContent = 'Confirm administrator access'
  el('profile').hidden = el('security').hidden = true
  el('cancel-admin').hidden = el('verify').hidden = false
  el('title').scrollIntoView()
}
async function enterAdmin() {
  await admin.enter()
  if (el('administration').hidden) return
  elevating = false
  el('title').textContent = 'Administration'
  el('cancel-admin').hidden = el('profile').hidden = el('security').hidden = el('verify').hidden = true
  if (location.hash === '#panels') {
    const panels = el('panels') as HTMLDetailsElement
    panels.open = true
    panels.querySelector('summary')!.focus()
    panels.scrollIntoView({ block: 'start' })
  } else el('exit').focus()
}
el('admin').onclick = () => void run(async () => {
  const user = await load()
  if (user?.administrator) {
    if (user.elevated) await enterAdmin()
    else promptAdmin()
  }
})
el('cancel-admin').onclick = () => location.replace('/account')
el('exit').onclick = () => void run(async () => {
  const rotation = await send('administration', { action: 'exit' })
  admin.clear()
  session.rotate(rotation)
  location.replace('/account')
})
function submit(id: string, action: () => Promise<void>) {
  el(id).addEventListener('submit', event => { event.preventDefault(); void run(action) })
}
submit('verify', () => verify('password'))
el('passkey').onclick = () => void run(() => verify('passkey'))
el('named').onclick = () => void run(() => verify('passkey', field('username').value))
// Commit a completed edit (blur or Enter), not every intermediate keystroke.
const display = field('display')
const nameStatus = el('name-status')
let namePending: Promise<void> | undefined
function saveName() {
  if (namePending || !signedIn) return
  if (!display.value.trim()) {
    nameStatus.textContent = 'Enter a display name. Your previous name is still in use.'
    return
  }
  display.readOnly = true
  el('name-retry').hidden = true
  nameStatus.textContent = 'Saving…'
  namePending = send('profile', { display: display.value }).then(() => {
    nameStatus.textContent = 'Display name saved.'
  }).catch(reason => {
    nameStatus.textContent = reason instanceof Failure ? reason.message : 'Couldn’t confirm the change. Check your connection.'
    el('name-retry').hidden = false
  }).finally(() => { namePending = undefined; display.readOnly = false })
}
display.oninput = () => { nameStatus.textContent = '' }
display.onchange = saveName
el('name').onsubmit = event => { event.preventDefault(); saveName() }
back.onclick = event => {
  if (!namePending) return
  event.preventDefault()
  void namePending.then(() => { if (el('name-retry').hidden) location.assign(back.href) })
}
submit('change', async () => {
  const password = field('new-password')
  await change({ action: 'password', password: password.value }, 'Password saved.')
  password.value = ''
})
submit('add', async () => {
  const label = field('label').value
  const { ticket, options } = await send('security', { action: 'register' })
  const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(options.publicKey)
  const key = await navigator.credentials.create({ publicKey })
  if (!(key instanceof PublicKeyCredential)) throw new Failure('Passkey creation cancelled.')
  await change({ action: 'finish', label, ticket, response: key.toJSON() }, 'Passkey added.')
})
el('logout').onclick = () => void run(async () => { await send('sign-out', {}); identityChanged(); location.replace('/account') })
el('everywhere').onclick = () => void run(async () => {
  await send('security', { action: 'everywhere' })
  identityChanged()
  location.replace('/account')
})
for (const checkbox of document.querySelectorAll<HTMLInputElement>('[data-show]')) {
  checkbox.onchange = () => { field(checkbox.dataset.show!).type = checkbox.checked ? 'text' : 'password' }
}
changes?.addEventListener('message', () => { picture(); location.replace('/account') })
window.addEventListener('pagehide', () => changes?.close())
window.addEventListener('pageshow', event => { if (event.persisted) location.reload() })
void run(async () => {
  notice.textContent = 'Loading your account…'
  let user: User | undefined
  try {
    session = await browserSession(abort.signal)
    user = await load()
    el('account-retry').hidden = true
  } finally { notice.textContent = '' }
  await followAdminLink(user)
  for (const event of ['pointerdown', 'keydown']) document.addEventListener(event, () => {
    if (!signedIn || busy) return
    const administrative = !el('administration').hidden
    if (administrative) admin.activity()
    void session.interaction(administrative ? 'administrative' : 'ordinary').then(response => {
      if (administrative && response && [401, 403].includes(response.status) && !el('administration').hidden) {
        admin.clear()
        lockAdmin()
      }
    }).catch(() => {})
  })
})
