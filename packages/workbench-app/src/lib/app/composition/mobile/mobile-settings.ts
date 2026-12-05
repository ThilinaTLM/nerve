import type { SettingsNavGroup } from "$lib/presentation/settings";

/**
 * The settings pages a phone offers: managing devices (Remote access without
 * its listener settings), how Nerve gets your attention, and dictation and
 * read aloud (both run from the phone itself). Everything else is configuration done at a
 * computer.
 */
const phoneSettingsPages: ReadonlySet<string> = new Set([
  "remote-access",
  "notifications",
  "dictation",
  "read-aloud",
]);

export function isPhoneSettingsPage(pageId: string): boolean {
  return phoneSettingsPages.has(pageId);
}

/** The phone's settings pages, in desktop nav order. */
export function phoneSettingsItems(
  groups: readonly SettingsNavGroup[],
): SettingsNavGroup["items"] {
  return groups.flatMap((group) =>
    group.items.filter((item) => isPhoneSettingsPage(item.id)),
  );
}
