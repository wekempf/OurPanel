import { loadToken } from './session.ts'
const token = location.hash.slice(1)
history.replaceState(null, '', location.pathname)
// Opening a new invitation in this same tab may only change the fragment.
// Start a clean document rather than reusing the previous recipient or proof.
window.addEventListener('hashchange', () => { if (location.hash) location.reload() })
const el = (id: string) => document.getElementById(id)!
const field = (id: string) => el(id) as HTMLInputElement
const error = el('error')
let csrf = ''
let busy = false
class EnrollmentError extends Error {}
try {
  const mode = localStorage.getItem('ourpanel.display.mode')
  const hour = new Date().getHours()
  document.documentElement.dataset.mode = mode === 'night' || (mode !== 'day' && (hour < 7 || hour >= 19)) ? 'night' : 'day'
} catch { /* Local preferences are optional. */ }
async function request(step: unknown) {
  const response = await fetch('/enroll/claim', { method: 'POST', mode: 'same-origin', redirect: 'error', referrerPolicy: 'strict-origin',
    headers: { 'Content-Type': 'application/json', 'X-CSRF-Token': csrf }, body: JSON.stringify({ token, step }), signal: AbortSignal.timeout(30000) })
  if (!response.ok) throw new EnrollmentError(await response.text() || 'Reopen your original link and try again.')
  if (response.status === 204) { field('secret').value = ''; location.replace('/account'); return }
  return response.json()
}
async function run(work: () => Promise<void>) {
  if (busy) return
  busy = true
  error.textContent = ''
  document.querySelectorAll('button').forEach(button => { button.disabled = true })
  try { await work() } catch (reason) {
    if (el('key').hidden && el('password').hidden) el('recipient').textContent = ''
    error.textContent = reason instanceof EnrollmentError ? reason.message : reason instanceof DOMException ? 'Couldn’t create the passkey. Try again.' : 'Couldn’t finish. Check the connection and try again.'
  } finally {
    document.querySelectorAll('button').forEach(button => { button.disabled = false })
    busy = false
  }
}
el('key').onsubmit = event => {
  event.preventDefault()
  void run(async () => {
    const label = field('label').value
    const { ticket, options } = await request({ action: 'passkey' })
    const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(options.publicKey)
    const key = await navigator.credentials.create({ publicKey })
    if (!(key instanceof PublicKeyCredential)) throw new EnrollmentError('Passkey creation cancelled.')
    await request({ action: 'finish', ticket, label, response: key.toJSON() })
  })
}
el('password').onsubmit = event => {
  event.preventDefault()
  void run(async () => { await request({ action: 'password', password: field('secret').value }) })
}
el('show').onchange = () => { field('secret').type = field('show').checked ? 'text' : 'password' }
void run(async () => {
  if (!token) {
    el('recipient').textContent = ''
    throw new EnrollmentError('Scan the original QR code or open the complete private link on home Wi-Fi. Reloading this page doesn’t restore a link.')
  }
  csrf = await loadToken()
  const user = await request({ action: 'view' })
  el('recipient').textContent = `${user.display} (${user.username}) — choose one sign-in method.`
  if (user.recovery) {
    document.querySelector('h1')!.textContent = 'Recover administrator access'
    el('recipient').textContent += ' Saving will replace all previous sign-in methods and sign this account out on every device.'
  }
  const available = !!window.PublicKeyCredential?.parseCreationOptionsFromJSON
  el('key').hidden = !user.passkeys || !available
  el('password').hidden = !user.passwords
  el('help').textContent = `Use ${user.minimum}–128 characters.`
  if (!available && !user.passwords) throw new EnrollmentError('Open the original link in a browser that supports passkeys.')
})
