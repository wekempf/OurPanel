import { personalCalendars } from './personal-calendars.ts'
import { browserSession } from './session.ts'
import { administration } from './administration.ts'
import { connection } from './connection.ts'
import { pictureEditor } from './crop.ts'
import { changes, identityChanged, type Picture } from './picture.ts'

type Passkey = { id: string; label: string; created: number; used: number | null }
type Device = { id: string; current: boolean; created: number; used: number }
type User = Picture & { elevated: boolean; username: string; display: string; administrator: boolean; fresh: boolean; password: boolean; keys: Passkey[]; suggestion: string; devices: Device[] }
type Details = { calendars?: boolean; user?: User; passkeys: boolean; passwords: boolean; minimum: number }
const el = (id: string) => document.getElementById(id)!
const field = (id: string) => el(id) as HTMLInputElement
const error = el('error')
const notice = el('notice')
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
  error.textContent = reason instanceof Failure ? reason.message : reason instanceof DOMException ?
    'Couldn’t use that passkey. Try again or choose another sign-in method.' : 'Couldn’t contact OurPanel. Try again.'
  error.focus()
}
async function run(work: () => Promise<void>) {
  if (busy) return
  busy = true
  error.textContent = notice.textContent = ''
  document.querySelectorAll('button').forEach(button => { button.disabled = true })
  try { await work() } catch (reason) { showError(reason) } finally {
    document.querySelectorAll('button').forEach(button => { button.disabled = false })
    busy = false
  }
}
async function send(path: string, data?: unknown) {
  const response = await session.request('/account/' + path, data === undefined ? {} : {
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
  const name = document.createElement('input')
  name.value = key.label
  name.setAttribute('aria-label', 'Name of ' + key.label)
  const info = document.createElement('p')
  info.textContent = `Added ${date(key.created)} · ${key.used === null ? 'Never used' : 'Last used ' + date(key.used)}`
  card.append(name, info, button('Rename', () => change({ action: 'rename', id: key.id, label: name.value }, 'Passkey renamed.')),
    button('Remove', async () => {
      if (confirm(`Remove “${key.label}” from OurPanel? A copy may remain in your password manager.`)) {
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
  el('identity').textContent = `${user.username} · ${user.administrator ? 'Administrator' : 'Member'}`
  field('display').value = user.display
  field('label').value = user.suggestion
  el('keys').replaceChildren(...user.keys.map(keyCard))
  if (!user.keys.length) el('keys').textContent = 'No passkeys yet.'
  el('devices').replaceChildren(...user.devices.map(deviceCard))
  for (const action of el('security').querySelectorAll<HTMLElement>('button')) action.hidden = !user.fresh
  for (const input of el('keys').querySelectorAll('input')) input.readOnly = !user.fresh
  el('add').hidden = !details.passkeys || !user.fresh
  el('change').hidden = !details.passwords || !user.fresh
  el('minimum').textContent = `Use ${details.minimum}–128 characters.`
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
  await load()
  notice.textContent = purpose === 'login' ? 'Signed in.' : 'Identity confirmed.'
}
const resetCalendars = personalCalendars(data => send('calendars',data),run)
const clearCalendar = connection(data => send('calendar', data), run)
const admin = administration(data => send('administration', data), run, () => location.replace('/account'), clearCalendar)
function promptAdmin() {
  elevating = true
  el('title').textContent = 'Confirm administrator access'
  el('profile').hidden = el('security').hidden = true
  el('cancel-admin').hidden = el('verify').hidden = false
  el('title').scrollIntoView()
}
async function enterAdmin() {
  await admin.load()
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
el('admin').onclick = promptAdmin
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
submit('name', async () => {
  await send('profile', { display: field('display').value })
  notice.textContent = 'Display name saved.'
})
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
  if (confirm('Sign out on every device, including this one?')) {
    await send('security', { action: 'everywhere' })
    identityChanged()
    location.replace('/account')
  }
})
for (const checkbox of document.querySelectorAll<HTMLInputElement>('[data-show]')) {
  checkbox.onchange = () => { field(checkbox.dataset.show!).type = checkbox.checked ? 'text' : 'password' }
}
changes?.addEventListener('message', () => { picture(); location.replace('/account') })
window.addEventListener('pagehide', () => changes?.close())
window.addEventListener('pageshow', event => { if (event.persisted) location.reload() })
void run(async () => {
  session = await browserSession(abort.signal)
  await load()
  if (['#panels', '#administration'].includes(location.hash) && !el('admin').hidden) {
    const identity = await send('identity')
    if (identity?.elevated) await enterAdmin()
    else promptAdmin()
  }
  for (const event of ['pointerdown', 'keydown']) document.addEventListener(event, () => {
    if (!signedIn || busy) return
    const administrative = !el('administration').hidden
    if (administrative) admin.activity()
    void session.interaction(administrative ? 'administrative' : 'ordinary').then(response => {
      if (administrative && response && !response.ok && !el('administration').hidden) {
        admin.clear()
        promptAdmin()
      }
    }).catch(() => {})
  })
})
