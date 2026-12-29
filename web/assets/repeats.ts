// Use civil dates, never the browser's offset, when constructing DATE rules.
export const weekdays = ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA']
export const weekday = (day: string) => weekdays[new Date(`${day}T00:00:00Z`).getUTCDay()]

type Pattern = { frequency: string; interval: string; days: string[]; ends: string; times: string; until: string; custom: string }

export function encodeRepeat(pattern: Pattern) {
  if (!pattern.frequency) return ''
  if (pattern.frequency === 'custom') return pattern.custom.trim().toUpperCase()
  let rule = `RRULE:FREQ=${pattern.frequency}`
  if (pattern.interval !== '1') rule += `;INTERVAL=${pattern.interval}`
  if (pattern.frequency === 'WEEKLY') rule += `;BYDAY=${pattern.days.join(',')}`
  if (pattern.ends === 'COUNT') rule += `;COUNT=${pattern.times}`
  if (pattern.ends === 'UNTIL') rule += `;UNTIL=${pattern.until.replaceAll('-', '')}`
  return rule
}

export function decodeRepeat(text: string, first: string): Pattern {
  const result = { frequency: '', interval: '1', days: [weekday(first)], ends: '', times: '10', until: first, custom: text }
  if (!text) return result
  const parts: Record<string, string> = Object.fromEntries(text.slice(6).split(';').map(item => item.split('=')))
  if (['DAILY','WEEKLY','MONTHLY','YEARLY'].includes(parts.FREQ)) {
    const candidate = {
      ...result, frequency: parts.FREQ, interval: parts.INTERVAL ?? '1', days: parts.BYDAY?.split(',') ?? result.days,
      ends: parts.COUNT ? 'COUNT' : parts.UNTIL ? 'UNTIL' : '', times: parts.COUNT ?? result.times,
      until: parts.UNTIL?.replace(/^(\d{4})(\d{2})(\d{2})$/, '$1-$2-$3') ?? first,
    }
    if ((!parts.UNTIL || /^\d{8}$/.test(parts.UNTIL)) && !text.includes('\n') && encodeRepeat(candidate) === text && candidate.days.every(day => weekdays.includes(day)) &&
        Number(candidate.interval) <= 999 && Number(candidate.times) <= 99999) return candidate
  }
  return { ...result, frequency: 'custom' }
}
