export type Choice = { id: string; temporary?: { id: string; through: string } }

function valid(id?: string): id is string {
  return !!id && /^[a-zA-Z0-9_-]{1,64}$/.test(id)
}

export function readChoice(saved: string | null): Choice {
  // Legacy id:date represented a lasting preference. Don't infer an expiry.
  const [id, override, through] = saved?.split(':') ?? []
  const choice: Choice = { id: valid(id) ? id : 'default' }
  if (valid(override) && through && /^\d{4}-\d{2}-\d{2}$/.test(through)) {
    choice.temporary = { id: override, through }
  }
  return choice
}

export function selectTheme(day: string, choice: Choice, scheduled?: string | null) {
  if (choice.temporary && day <= choice.temporary.through) {
    return { id: choice.temporary.id, reason: `Temporary through ${choice.temporary.through}` }
  }
  if (valid(scheduled ?? undefined) && scheduled) return { id: scheduled, reason: 'Scheduled for today' }
  return { id: choice.id, reason: 'Default theme' }
}
