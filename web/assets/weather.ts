type Observation = {
  time: number; icon: string; temperature: number; unit: string; feels: number;
  humidity: number; wind: number; speed: string; condition: string
}
type Weather = { status: 'unavailable' } | { status: 'current' | 'stale'; reading: Observation }

export function mountWeather() {
  const control = document.querySelector<HTMLButtonElement>('[data-weather]')
  if (!control) return
  const button = control
  const dialog = document.querySelector<HTMLDialogElement>('#weather')!
  const title = dialog.querySelector<HTMLElement>('[data-conditions]')!
  const details = dialog.querySelector<HTMLElement>('[data-forecast]')!
  const status = dialog.querySelector<HTMLElement>('[data-observed]')!
  const degree = button.querySelector<HTMLElement>('[data-temperature]')!
  const summary = button.querySelector<HTMLElement>('[data-summary]')!
  let zone = 'UTC'
  let last: Weather = { status: 'unavailable' }
  let pending: AbortController | undefined
  let timer: number | undefined
  function render() {
    if (last.status === 'unavailable') {
      degree.textContent = '☁ —'
      summary.textContent = 'Unavailable'
      button.setAttribute('aria-label', 'Weather unavailable')
      title.textContent = 'Weather unavailable'
      details.textContent = ''
      status.textContent = 'OurPanel will check again automatically.'
      return
    }
    const r = last.reading
    const temp = `${r.temperature}${r.unit}`
    const stale = last.status === 'stale'
    degree.textContent = `${stale ? '!' : r.icon} ${temp}`
    summary.textContent = stale ? 'Out of date' : r.condition
    title.textContent = `${r.condition} · ${temp}`
    button.setAttribute('aria-label', `Weather: ${title.textContent}${stale ? ', out of date' : ''}`)
    details.textContent = `Feels like ${r.feels}${r.unit} · Humidity ${r.humidity}% · Wind ${r.wind} ${r.speed}`
    const observed = new Date(r.time * 1000).toLocaleString(undefined, {
      timeZone: zone, month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit', timeZoneName: 'short',
    })
    status.textContent = `${stale ? 'Out of date · ' : ''}Conditions for ${observed}`
  }
  async function check() {
    if (document.hidden || pending) return
    clearTimeout(timer)
    const request = new AbortController()
    pending = request
    try {
      const response = await fetch('/weather', {
        cache: 'no-store', mode: 'same-origin', redirect: 'error',
        signal: AbortSignal.any([request.signal, AbortSignal.timeout(8000)]),
      })
      if (!response.ok) throw new Error()
      last = await response.json()
    } catch {
      last = { status: 'unavailable' }
    } finally {
      pending = undefined
      if (!request.signal.aborted) {
        render()
        timer = window.setTimeout(check, 60000)
      }
    }
  }
  button.onclick = () => { dialog.showModal(); void check() }
  dialog.onclose = () => button.focus({ preventScroll: true })
  document.addEventListener('visibilitychange', () => { if (!document.hidden) void check() })
  window.addEventListener('pagehide', () => { clearTimeout(timer); pending?.abort() })
  void check()
  return (nextZone: string) => {
    if (zone !== nextZone) { zone = nextZone; render() }
  }
}
