const input = (id: string) => document.getElementById(id) as HTMLInputElement
const form = document.querySelector<HTMLFormElement>('#setup')!
const steps = [...form.querySelectorAll('section')]
const next = document.querySelector<HTMLButtonElement>('#next')!
const back = document.querySelector<HTMLButtonElement>('#back')!
const error = document.getElementById('error')!
const restart = document.getElementById('restart')!
const rules = document.querySelector<HTMLDetailsElement>('#rules')!
const methods = [...form.querySelectorAll<HTMLInputElement>('[name=methods]')]
const credential = [...form.querySelectorAll<HTMLInputElement>('[name=method]')]
const selected = (items: HTMLInputElement[]) => items.find(item => item.checked)!.value
let step = 0
let csrf = ''
let busy = false

try {
  const mode = localStorage.getItem('ourpanel.display.mode')
  const hour = new Date().getHours()
  document.documentElement.dataset.mode = mode === 'night' || (mode !== 'day' && (hour < 7 || hour >= 19)) ? 'night' : 'day'
} catch { /* Browser storage is optional for setup. */ }
input('address').value = location.origin
input('rp').value = location.hostname
const supportsPasskeys = window.isSecureContext && !/^[\d.]+$|:/.test(location.hostname) &&
  typeof PublicKeyCredential !== 'undefined' && typeof PublicKeyCredential.parseCreationOptionsFromJSON === 'function' &&
  typeof PublicKeyCredential.prototype.toJSON === 'function' && typeof navigator.credentials?.create === 'function'
if (!supportsPasskeys) {
  for (const item of methods) item.disabled = item.value !== 'passwords'
  methods.find(item => item.value === 'passwords')!.checked = true
  input('rp').disabled = true
  document.getElementById('unsupported')!.hidden = false
}

function update() {
  const policy = selected(methods)
  rules.hidden = policy === 'passkeys'
  document.getElementById('choice')!.hidden = policy !== 'both'
  if (policy !== 'both') credential.find(item => item.value + 's' === policy)!.checked = true
  const password = selected(credential) === 'password'
  document.getElementById('passkey-fields')!.hidden = password
  document.getElementById('password-fields')!.hidden = !password
  input('password').disabled = !password
  input('label').disabled = password
  const required = ['uppercase', 'lowercase', 'digit', 'special'].filter(key => input(key).checked)
    .map(key => input(key).parentElement!.textContent!.replace('Require ', ''))
  document.getElementById('guidance')!.textContent = `Use ${input('minimum').value}–128 characters.` +
    (required.length ? ` Include ${required.join(', ')}.` : '')
  next.textContent = step < 2 ? 'Continue' : password ? 'Create account' : 'Create passkey'
}
function show(index: number) {
  step = index
  error.textContent = ''
  steps.forEach((section, i) => { section.hidden = i !== step })
  document.getElementById('progress')!.textContent = `Step ${step + 1} of 3`
  back.hidden = step === 0
  update()
  steps[step]!.querySelector('h1')!.focus()
}
function valid() {
  const fields = steps[step]!.querySelectorAll<HTMLInputElement>('input:enabled')
  for (const field of fields) {
    if (rules.hidden && rules.contains(field)) continue
    if (!field.checkValidity()) {
      if (rules.contains(field)) rules.open = true
      field.reportValidity()
      return false
    }
  }
  return true
}
class SetupError extends Error {}
async function post(path: string, body: unknown) {
  const response = await fetch(path, { method: 'POST', credentials: 'same-origin', redirect: 'error',
    headers: { 'Content-Type': 'application/json', 'X-CSRF-Token': csrf },
    body: JSON.stringify(body), signal: AbortSignal.timeout(30000) })
  if (!response.ok) {
    if ([401, 403, 409, 410].includes(response.status)) restart.hidden = false
    const message = [400, 403, 409, 410, 503].includes(response.status) ? await response.text() : ''
    throw new SetupError(message || 'Setup could not continue. Reload and try again.')
  }
  return response
}
async function submit() {
  const details = {
    username: input('username').value, display: input('display').value, code: input('code')?.value ?? '',
    rp: input('rp').value, methods: selected(methods), minimum: rules.hidden ? 8 : input('minimum').valueAsNumber,
    uppercase: input('uppercase').checked, lowercase: input('lowercase').checked, digit: input('digit').checked,
    special: input('special').checked, common: input('common').checked,
  }
  if (selected(credential) === 'password') {
    await post('/setup/claim', { action: 'password', details, password: input('password').value })
  } else {
    const result = await post('/setup/claim', { action: 'passkey', details, label: input('label').value })
    const { ticket, options } = await result.json()
    const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(options.publicKey)
    const key = await navigator.credentials.create({ publicKey })
    if (!(key instanceof PublicKeyCredential)) throw new SetupError('Passkey creation was cancelled.')
    await post('/setup/claim', { action: 'finish', ticket, response: key.toJSON() })
  }
  input('password').value = ''
  location.replace('/')
}
form.noValidate = true
form.addEventListener('change', update)
input('reveal').addEventListener('change', () => { input('password').type = input('reveal').checked ? 'text' : 'password' })
back.addEventListener('click', () => show(step - 1))
form.addEventListener('submit', async event => {
  event.preventDefault()
  if (busy || !csrf || !valid()) return
  if (step < 2) { show(step + 1); return }
  busy = next.disabled = back.disabled = true
  error.textContent = ''
  next.textContent = 'Setting up…'
  try { await submit() } catch (reason) {
    error.textContent = reason instanceof SetupError ? reason.message : reason instanceof DOMException ?
      'The passkey wasn’t created. Try again, choose a password, or go back to change sign-in methods.' :
      'Couldn’t contact OurPanel. Check the connection and try again.'
    busy = next.disabled = back.disabled = false
    update()
  }
})
async function start() {
  const response = await fetch('/session/csrf', { cache: 'no-store', signal: AbortSignal.timeout(10000) })
  if (!response.ok) throw new SetupError('Session unavailable.')
  csrf = await response.text()
  await post('/setup/start', {})
  update()
  next.disabled = false
}
start().catch(() => { csrf = ''; error.textContent = 'Setup could not start. Check your connection and allow cookies.'; restart.hidden = false })
