/** How long the "Confirm send" state waits for a second press. */
export const ASK_USER_CONFIRM_TIMEOUT_MS = 4000;

export type AskUserSendTimers = {
  setTimeout(callback: () => void, delayMs: number): unknown;
  clearTimeout(handle: unknown): void;
};

export type AskUserSendDecision =
  /** Send the answers now. */
  | "send"
  /** Some questions are unanswered: the button now waits for a second press. */
  | "confirm"
  /** Nothing is answered: there is nothing to send. */
  | "none";

/**
 * Send rule of an ask_user card. A fully answered card sends at once; with
 * unanswered questions the first press arms a confirm state and the second
 * press sends. The confirm state ends on `reset()` (an answer changed, focus
 * left the button) and after a timeout.
 */
export class AskUserSendGate {
  #armed = false;
  #timer: unknown;
  readonly #onChange: (confirming: boolean) => void;
  readonly #timers: AskUserSendTimers;
  readonly #timeoutMs: number;

  constructor(
    onChange: (confirming: boolean) => void,
    timers: AskUserSendTimers = globalThis,
    timeoutMs = ASK_USER_CONFIRM_TIMEOUT_MS,
  ) {
    this.#onChange = onChange;
    this.#timers = timers;
    this.#timeoutMs = timeoutMs;
  }

  get confirming(): boolean {
    return this.#armed;
  }

  press(answered: number, total: number): AskUserSendDecision {
    const confirmed = this.#armed;
    this.reset();
    if (answered <= 0) return "none";
    if (answered >= total || confirmed) return "send";
    this.#armed = true;
    this.#timer = this.#timers.setTimeout(() => this.reset(), this.#timeoutMs);
    this.#onChange(true);
    return "confirm";
  }

  reset(): void {
    if (this.#timer !== undefined) this.#timers.clearTimeout(this.#timer);
    this.#timer = undefined;
    if (!this.#armed) return;
    this.#armed = false;
    this.#onChange(false);
  }
}
