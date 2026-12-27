/** «1 герой», «2 героя», «5 героев». */
export function plural(n: number, one: string, few: string, many: string): string {
  const [d, h] = [n % 10, n % 100]
  return `${n} ${d === 1 && h !== 11 ? one : d >= 2 && d <= 4 && (h < 10 || h >= 20) ? few : many}`
}
