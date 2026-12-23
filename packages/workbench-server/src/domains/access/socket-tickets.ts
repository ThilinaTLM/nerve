import { randomBytes } from "node:crypto";
import type { Principal } from "./access-gate.js";

const LIFETIME_MS = 30_000;
const MAX_PENDING = 1000;

/**
 * Single-use tickets that open one WebSocket. A browser cannot send an
 * `Authorization` header with an upgrade, and a credential in the URL could
 * end up in a log. Memory only.
 */
export class SocketTickets {
  readonly #tickets = new Map<
    string,
    { principal: Principal; expiresAt: number }
  >();

  constructor(private readonly now: () => number) {}

  issue(principal: Principal): string {
    const now = this.now();
    for (const [ticket, { expiresAt }] of this.#tickets) {
      if (expiresAt <= now || this.#tickets.size >= MAX_PENDING)
        this.#tickets.delete(ticket);
    }
    const ticket = randomBytes(32).toString("base64url");
    this.#tickets.set(ticket, { principal, expiresAt: now + LIFETIME_MS });
    return ticket;
  }

  redeem(ticket: string): Principal | undefined {
    const found = this.#tickets.get(ticket);
    this.#tickets.delete(ticket);
    return found && found.expiresAt > this.now() ? found.principal : undefined;
  }
}
