import type { AccessAuditEvent } from "@nervekit/contracts/access";

/** Events shown when Recent activity opens. */
export const FIRST_ACTIVITY_PAGE = 10;
/** Events each Show more adds. */
export const MORE_ACTIVITY_PAGE = 50;
/** The daemon returns at most this many events per request. */
export const MAX_ACTIVITY_EVENTS = 500;

/** How many events to request to show `shown`: one extra reveals whether more exist. */
export function activityRequestLimit(shown: number): number {
  return Math.min(shown + 1, MAX_ACTIVITY_EVENTS);
}

/** The events to show and whether Show more has anything left to add. */
export function activityPage(
  fetched: readonly AccessAuditEvent[],
  shown: number,
): { events: AccessAuditEvent[]; hasMore: boolean } {
  return {
    events: fetched.slice(0, shown),
    hasMore: fetched.length > shown && shown < MAX_ACTIVITY_EVENTS,
  };
}
