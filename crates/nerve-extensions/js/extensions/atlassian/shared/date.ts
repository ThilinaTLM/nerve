/**
 * `new Date(text)` as Node reads it. This engine parses two shapes differently: a lower-case
 * `t` or `z` in an ISO date-time is valid, and text such as `Q1 2026` is not.
 */
export function parseDate(text: string): Date {
  if (/^\s*\d{4}(-\d{2}(-\d{2})?)?($|[Tt ])/.test(text))
    return new Date(text.replace(/(\d)t(?=\d)/, "$1T").replace(/z$/, "Z"));
  if (/jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec|\//i.test(text))
    return new Date(text);
  return new Date(Number.NaN);
}
