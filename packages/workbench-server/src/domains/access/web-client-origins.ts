/**
 * Whether `origin` is a web page, so a possible web client this daemon did not
 * serve. Any address may host one. Such a page never acts through cookies or
 * the local token: it must present the device credential it got by pairing
 * (`AccessGate`), so other pages gain nothing. `null` (sandboxed frames, local
 * files) is not a client.
 */
export function isWebClientOrigin(origin: string | null | undefined): boolean {
  return !!origin && /^https?:\/\//.test(origin) && URL.canParse(origin);
}
