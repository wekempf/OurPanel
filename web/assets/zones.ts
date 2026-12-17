export type ZoneChoice = { kind: 'device' } | { kind: 'pinned', zone: string }

export function zoneChoice(saved: string | null): ZoneChoice {
  if (saved) {
    try {
      new Intl.DateTimeFormat(undefined, { timeZone: saved })
      return { kind: 'pinned', zone: saved }
    } catch {
      // Ignore obsolete or malformed saved zones.
    }
  }
  return { kind: 'device' }
}

export function effectiveZone(choice: ZoneChoice, device: string) {
  return choice.kind === 'device' ? device : choice.zone
}

export function localDay(now: Date, timeZone: string) {
  return new Intl.DateTimeFormat('sv-SE', { timeZone, year: 'numeric', month: '2-digit', day: '2-digit' }).format(now)
}

export function zoneLabel(timeZone: string, now: Date) {
  const parts = new Intl.DateTimeFormat(undefined, { timeZone, timeZoneName: 'longGeneric' }).formatToParts(now)
  return parts.find(part => part.type === 'timeZoneName')?.value ?? timeZone
}

export function localTime(now: Date, timeZone: string) {
  return new Intl.DateTimeFormat(undefined, { timeZone, hour: 'numeric', minute: '2-digit' }).format(now)
}
