/**
 * Normalize Hitomi's date string (e.g. "2026-12-19 02:50:00-06") to valid ISO-8601
 * and format it in the user's local timezone as "YYYY-MM-DD HH:mm".
 */
export function formatHitomiDate(raw: string): string {
  if (!raw) {
    return ''
  }

  const trimmed = raw.trim()
  // Replace space between date and time with 'T'
  let iso = trimmed.replace(/^(\d{4}-\d{2}-\d{2})\s+(\d{2}:\d{2}:\d{2})/, '$1T$2')

  // Convert short timezone offset like "-06" / "+09" to "-06:00" / "+09:00"
  iso = iso.replace(/([+-]\d{2})$/, '$1:00')
  // Convert compact timezone offset like "-0600" to "-06:00"
  iso = iso.replace(/([+-]\d{2})(\d{2})$/, '$1:$2')

  const parsed = new Date(iso)
  if (Number.isNaN(parsed.getTime())) {
    return raw
  }

  const pad = (n: number) => String(n).padStart(2, '0')
  const year = parsed.getFullYear()
  const month = pad(parsed.getMonth() + 1)
  const day = pad(parsed.getDate())
  const hours = pad(parsed.getHours())
  const minutes = pad(parsed.getMinutes())

  return `${year}-${month}-${day} ${hours}:${minutes}`
}
