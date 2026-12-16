export type Preference = 'automatic' | 'day' | 'night'

export function preference(value: string | null): Preference {
  return value === 'day' || value === 'night' ? value : 'automatic'
}

export function effectiveMode(choice: Preference, localHour: number): 'day' | 'night' {
  if (choice !== 'automatic') return choice
  return localHour >= 7 && localHour < 19 ? 'day' : 'night'
}

export function untilNextMinute(now: Date): number {
  return 60_000 - now.getSeconds() * 1000 - now.getMilliseconds()
}
