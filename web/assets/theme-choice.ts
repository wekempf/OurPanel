export type Choice = { id: string, date: string }
export type Schedule = Record<string, string>

export function readChoice(saved: string | null): Choice {
  const [id, date] = saved?.split(':') ?? []
  if (id && /^[a-zA-Z0-9_-]{1,64}$/.test(id) && date && /^\d{4}-\d{2}-\d{2}$/.test(date)) {
    return { id, date }
  }
  return { id: 'default', date: '' }
}

export function selectTheme(day: string, choice: Choice, schedule: Schedule) {
  if (choice.date === day) return { id: choice.id, reason: 'Chosen today' }
  const daily = schedule[day.slice(5)]
  if (daily) return { id: daily, reason: 'Scheduled for today' }
  const monthly = schedule[day.slice(5, 7)]
  if (monthly) return { id: monthly, reason: 'Scheduled this month' }
  return { id: choice.id, reason: 'Preferred theme' }
}
