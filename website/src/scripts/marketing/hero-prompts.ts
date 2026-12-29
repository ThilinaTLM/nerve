/* The hero film's four chapters, in the order of the page's story: the prompt
 * typed into the drawn composer, the lead profile that takes it, and the
 * caption under the window. What each run then shows is drawn in
 * `HeroWorkbench.astro`. Names and paths belong to the demo workspace, aurora.
 */

export type HeroPrompt = {
  profile: "lead" | "coding" | "forge";
  label: string;
  text: string;
  /* Conversation title, in the side panel and the chat tab. */
  title: string;
  /* Short name in the chapter bar. */
  chapter: string;
  caption: string;
};

export const heroPrompts: readonly HeroPrompt[] = [
  {
    profile: "lead",
    label: "Lead",
    text: "Migrate the API to Fastify. Split it across sub-agents",
    title: "Migrate the API to Fastify",
    chapter: "Split",
    caption: "A Lead splits the work across sub-agents",
  },
  {
    profile: "coding",
    label: "Coding",
    text: "Booking tests fail at random. Fix the cause and open a PR",
    title: "Fix the flaky booking tests",
    chapter: "Ship",
    caption: "Agents work, test and open the pull request",
  },
  {
    profile: "forge",
    label: "Forge",
    text: "Add launches that check our QA and production deploys",
    title: "Add environment checks",
    chapter: "Set up",
    caption: "Forge sets up your project",
  },
  {
    profile: "coding",
    label: "Coding",
    text: "Help me choose a safe rollout for the booking limiter",
    title: "Choose the limiter rollout",
    chapter: "Answer",
    caption: "You answer from your phone",
  },
];
