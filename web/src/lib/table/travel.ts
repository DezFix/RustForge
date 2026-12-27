import { locale } from '../i18n/lang'
import type { Calendar } from '../protocol/Calendar'

const dayFormat = new Intl.DateTimeFormat(locale, { timeZone: 'UTC', weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })

export function calendarLabel(calendar: Calendar) {
  const time = new Date(Date.parse(`${calendar.date}T00:00:00Z`) + calendar.minute * 60_000)
  if (Number.isNaN(time.valueOf())) return 'Календарь кампании'
  const hour = time.getUTCHours()
  const part = hour < 6 || hour >= 22 ? 'ночь' : hour < 12 ? 'утро' : hour < 18 ? 'день' : 'вечер'
  return `${dayFormat.format(time)} · ${time.toISOString().slice(11, 16)} · ${part}`
}

export function duration(minutes: number) {
  const hours = Math.floor(minutes / 60)
  const rest = minutes % 60
  return [hours ? `${hours} ч` : '', rest || !hours ? `${rest} мин` : ''].filter(Boolean).join(' ')
}
