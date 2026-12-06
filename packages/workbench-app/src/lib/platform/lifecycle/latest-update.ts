/**
 * Orders a request's response against later updates of the same state (an
 * event, another request): a response is applied only when nothing newer
 * started or arrived after its request began.
 */
export class LatestUpdate {
  #version = 0;

  /** Records an update applied now; responses to earlier requests become stale. */
  touch(): void {
    this.#version += 1;
  }

  /** Call when a request starts; the check is true while nothing newer happened. */
  begin(): () => boolean {
    const version = ++this.#version;
    return () => version === this.#version;
  }
}
