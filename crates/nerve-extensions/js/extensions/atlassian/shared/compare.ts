/** Code unit order: this engine's `localeCompare` differs from Node's. */
export function compareText(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}
