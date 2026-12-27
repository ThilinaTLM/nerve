"""The conversations of the demo home.

Nerve really has them: the prompts go to the server, a scripted model answers
(`internet.py`), and the tools run in the demo workspace. A scene therefore shows
what Nerve does today, and a changed storage format needs no change here.

The n-th answer of a turn is the n-th request the model gets after the prompt, so
every prompt has to be unique.
"""

from __future__ import annotations

from dataclasses import dataclass, field


@dataclass
class Answer:
    text: str = ""
    thinking: str = ""
    calls: list[tuple[str, dict]] = field(default_factory=list)
    # Seconds before the answer, so that background work can end first.
    delay: float = 0
    # The provider refuses the request with this message.
    error: str = ""
    # Never ends: the server stops first, which interrupts the conversation. Only for the last conversation.
    hangs: bool = False


@dataclass
class Turn:
    prompt: str
    answers: list[Answer]
    # Continues after the answer to this earlier turn, as a new branch.
    after: int | None = None


@dataclass
class Conversation:
    title: str
    hours: float
    turns: list[Turn]
    project: str = "aurora"
    profile: str = "coding"
    rules: str = "supervised"
    pinned: bool = False
    completed: bool = False
    # (pull_request | issue, number, created | referenced) in aurora-demo/aurora-api
    references: list[tuple[str, int, str]] = field(default_factory=list)


def short(title: str, hours: float, prompt: str, answer: str, **options) -> Conversation:
    return Conversation(title, hours, [Turn(prompt, [Answer(answer)])], **options)


REVIEWS = [
    ("Middleware review", "Review rate-limit middleware and edge cases.",
     "The burst option is wired correctly. The limit is per replica; a fleet-wide cap would need shared state."),
    ("Booking route review", "Check booking route wiring and validation coverage.",
     "POST /bookings uses the limiter. Existing booking validation remains unchanged."),
    ("Abuse case review", "Review client-key abuse risks during festival booking on-sales.",
     "The limiter counts by client key. Rotating keys can spread traffic across buckets, so verify client-key trust "
     "at the proxy boundary."),
    ("Test coverage review", "Review rate-limit test results and identify boundary coverage gaps.",
     "The focused run reports 3 passing tests. Add coverage for expiry after the 60 second window and for isolation "
     "between client keys."),
    ("Rollout review", "Review operational limits and rollout checks for the booking limiter.",
     "The counters reset on restart and apply per replica. Monitor rejected POST /bookings requests during a staged "
     "rollout."),
]

RATE_LIMITING = Conversation(
    "Add rate limiting to the booking API", 2, pinned=True,
    references=[("pull_request", 42, "created"), ("issue", 37, "referenced")],
    turns=[Turn(
        "The booking endpoints get hammered during festival on-sales. Add rate limiting to POST /bookings, reusing the "
        "middleware skeleton if it is usable.",
        [
            Answer(
                "Let me look at the existing middleware and the booking routes before changing anything.",
                thinking="There is already a rate-limit middleware skeleton in aurora-api. If it holds a sliding window "
                "per client key, it only needs a burst option and wiring into the create handler.",
                calls=[("read", {"path": "aurora-api/src/middleware/rate-limit.ts"}),
                       ("grep", {"pattern": "rateLimit", "path": "aurora-api/src"})]),
            Answer(
                "The middleware exists but nothing calls it. I will add a burst allowance and wire it into the create "
                "handler.",
                calls=[
                    ("edit", {"path": "aurora-api/src/middleware/rate-limit.ts", "edits": [
                        {"oldText": "  max: number;\n}", "newText": "  max: number;\n  burst?: number;\n}"},
                        {"oldText": "  const hits = new Map<string, number[]>();\n",
                         "newText": "  const hits = new Map<string, number[]>();\n"
                                    "  const burst = options.burst ?? options.max;\n"},
                        {"oldText": "recent.length <= options.max", "newText": "recent.length <= burst"},
                    ]}),
                    ("edit", {"path": "aurora-api/src/routes/bookings.ts", "edits": [
                        {"oldText": "export const bookingRoutes",
                         "newText": 'import { rateLimit } from "../middleware/rate-limit.js";\n\n'
                                    "const limit = rateLimit({ windowMs: 60_000, max: 120, burst: 160 });\n\n"
                                    "export const bookingRoutes"},
                        {"oldText": "create: createBooking", "newText": "create: limit(createBooking)"},
                    ]}),
                    ("bash", {"command": "pnpm test", "cwd": "aurora-api", "background": True}),
                ]),
            Answer("The limiter is wired in, and its tests are running in the background.", delay=5),
            Answer(
                "Rate limiting is in place on POST /bookings: a 60 second sliding window, 120 sustained requests per "
                "client key, and a burst allowance of 160. All 3 tests pass.\n\n"
                "The limiter is in-process, so it counts per API replica rather than across the fleet. I will have the "
                "change reviewed from five angles before you roll it out.",
                calls=[("subagent_prompt", {"assignments": [
                    {"name": name, "profile": "explore", "prompt": prompt} for name, prompt, _ in REVIEWS]})]),
            Answer("Five reviewers are on it."),
            # The first report wakes the agent; the others arrive during this answer.
            Answer(calls=[("subagent_status", {})], delay=5),
            Answer(
                "All five reviews are in, and none of them blocks the change:\n\n"
                "- The **burst allowance** and the route wiring are correct.\n"
                "- Two **test gaps** remain: window expiry and isolation between client keys.\n"
                "- A **fleet-wide cap** needs shared state and is worth a separate change.\n\n"
                "Open a reviewer in the island above the composer to read its full report."),
        ])],
)

ROLLOUT = Conversation(
    "Choose the booking limiter rollout", 1, references=[("pull_request", 42, "referenced")],
    turns=[Turn("Help me choose a safe rollout for the new booking limiter.", [Answer(
        "The focused tests pass. Before changing deployment settings, choose how broadly to enable the limiter.",
        calls=[("ask_user", {"questions": [{
            "id": "rollout",
            "question": "How should we roll out the booking limiter?",
            "options": [
                {"label": "Staging first", "recommended": True,
                 "description": "Verify rejected requests and burst capacity before production."},
                {"label": "One production replica", "description": "Start with a small canary and watch booking errors."},
                {"label": "Prepare a rollout plan",
                 "description": "Review monitoring and rollback steps before deploying."},
            ]}]})])])],
)

RELEASE_SCRIPT = """\
await atlassian.defaults();
const done = await jira.issues.search({
  jql: 'project = AUR AND fixVersion = "2.4" AND statusCategory = Done',
  fields: ["summary", "issuetype"],
  limit: 50,
});
const drafts = await confluence.pages.search({ space: "REL", title: "Aurora 2.4" });
const status = await web.fetch("https://status.aurora.example/summary.json");
const incidents = status.content.incidents.length;
const rows = done.map((issue) => `| ${issue.key} | ${issue.summary} |`);
const page = await confluence.pages.create({
  space: "REL",
  title: "Aurora 2.4 release notes",
  body: "## Shipped\\n\\n| Key | Summary |\\n| --- | --- |\\n" + rows.join("\\n"),
});
console.log(`${done.length} issues, ${drafts.length} existing drafts, ${incidents} open incidents`);
console.log(`created ${page.title}`);
"""

RELEASE_NOTES = Conversation(
    "Draft the Aurora 2.4 release notes", 3.5,
    turns=[Turn(
        "Collect everything we shipped in Aurora 2.4 from Jira and draft the release notes page in the REL Confluence "
        "space.",
        [
            Answer("I will read the 2.4 issues, check whether a draft already exists, and create the page in one script.",
                   calls=[("quick_script", {"code": RELEASE_SCRIPT})]),
            Answer("The release notes page is created in the REL space with the 14 issues we shipped. No earlier 2.4 "
                   "draft existed, and the status page reports no open incidents."),
        ])],
)

STRATEGIES = Conversation(
    "Compare limiter strategies for POST /bookings", 3, references=[("pull_request", 42, "referenced")],
    turns=[Turn("Before we merge PR #42, compare the realistic limiter strategies for POST /bookings.", [Answer("""\
## Limiter strategies for POST /bookings

Three options fit the festival on-sale pattern. In order of effort:

1. **Per-replica sliding window** — what the middleware does today; no new infrastructure.
2. **Shared counter store** — one cap across the fleet, at the cost of a new dependency.
3. **Edge rate limiting** — reject at the proxy before requests reach the API.

| Option | Fleet-wide cap | New infrastructure | Failure mode |
| --- | --- | --- | --- |
| Per-replica window | No | None | Cap scales with replica count |
| Shared counter store | Yes | Redis-compatible store | Falls back to per-replica |
| Edge limiting | Yes | Proxy rules | Coarse, keyed by IP only |

The current middleware only needs a burst option to cover short spikes:

```ts
export const bookingLimiter = rateLimit({
  windowMs: 60_000,
  max: 120,
  burst: 160,
});
```

I would start with option 1 and revisit once the rollout shows real traffic.""")])],
)

FLAKY_DEPLOYS = Conversation(
    "Investigate flaky staging deploys", 26,
    turns=[
        Turn("Staging deploys fail roughly one run in four and then succeed on retry. Find out why.", [
            Answer(
                "I will compare the deploy definitions of staging and production.",
                thinking="A failure that clears on retry usually means a readiness race or a resource ceiling rather "
                "than a broken manifest.",
                calls=[("read", {"path": "aurora-infra/deploy/staging.tf"}),
                       ("read", {"path": "aurora-infra/deploy/production.tf"})]),
            Answer("The readiness budget is 5 seconds in both environments, but staging has half the CPU, so a cold "
                   "start often misses it. Either raise the budget or give staging the CPU of production."),
        ]),
        Turn("Try the CPU route: I want staging to behave like production.", [
            Answer("Raising staging to 1000m matches production, at roughly double the staging compute cost.", calls=[
                ("edit", {"path": "aurora-infra/deploy/staging.tf",
                          "edits": [{"oldText": 'cpu      = "500m"', "newText": 'cpu      = "1000m"'}]})]),
            Answer("Staging now starts with the CPU of production, so cold starts fit the existing budget."),
        ], after=0),
        Turn("Before picking a fix, is the compose build path even the same one CI uses?", [
            Answer("Checking what staging builds from.", calls=[("read", {"path": "aurora-infra/compose.yaml"})]),
            Answer("No. Staging builds from source while CI uses a prebuilt image, so their cold starts differ."),
        ], after=0),
        Turn("Raise the readiness budget instead and show me the diff.", [
            Answer(calls=[
                ("edit", {"path": "aurora-infra/deploy/staging.tf",
                          "edits": [{"oldText": 'readiness_timeout = "5s"', "newText": 'readiness_timeout = "20s"'}]})]),
            Answer("The staging readiness budget is now 20 seconds, which covers the slowest cold start we saw."),
        ], after=0),
    ],
)

CONVERSATIONS = [
    RATE_LIMITING,
    ROLLOUT,
    Conversation("Migrate venue photos to the new CDN", 4, turns=[Turn(
        "Move the venue photo URLs over to the new CDN host and update the cache headers.",
        [Answer(error="The venue photo manifest is larger than the context window of the model.")])]),
    RELEASE_NOTES,
    STRATEGIES,
    FLAKY_DEPLOYS,
    Conversation("Move the venue card onto design tokens", 50, turns=[Turn(
        "The venue card still hardcodes colours. Move it onto the token stylesheet.", [
            Answer(calls=[("read", {"path": "aurora-web/src/lib/tokens.css"})]),
            Answer(calls=[("edit", {"path": "aurora-web/src/lib/VenueCard.svelte", "edits": [
                {"oldText": "background: #ffffff;", "newText": "background: var(--surface-raised);"},
                {"oldText": "color: #14181f;", "newText": "color: var(--text);"}]})]),
            Answer("The venue card now reads its colours from the token sheet, so it follows theme changes."),
        ])]),
    short("Plan the fleet-wide rate limiter", 5,
          "Sketch what a fleet-wide rate limiter would take, without touching code yet.",
          "It takes a shared counter store, a sliding window per client key in that store, and a fallback to the "
          "in-process limiter when the store is unreachable.", profile="planning"),
    short("Why is the availability endpoint slow?", 8,
          "GET /venues/availability takes about 900ms. Where does the time go?",
          "It looks up every venue separately, so latency grows with the number of venues.", rules="read_only"),
    short("Tidy the compose build contexts", 30, "Pin the compose build contexts to relative paths.",
          "Done. Both services now build from sibling directories.", completed=True),
    short("Empty state copy for the mobile booking list", 74, "The empty state reads oddly. Suggest better copy.",
          '"No bookings today" is fine for staff, but a filtered view without results needs its own message.',
          completed=True),
    short("Review the booking cancellation endpoint", 96, "Read the cancellation route and tell me what is missing.",
          "Cancellation is not idempotent: repeating it returns a 500 rather than the first result.",
          rules="read_only"),
    short("Timezone handling in booking windows", 150, "Bookings near midnight land on the wrong day for some venues.",
          "The window is computed in server time rather than venue time, so venues to the east roll over early."),
    short("Finish the seasonal crop summary", 14, "Finish the seasonal summary with stable alphabetical rows.",
          "The summary now returns rows sorted by crop, with a count for each.", project="northstar", pinned=True),
    short("Show frost warnings on the planting calendar", 27,
          "Highlight days with a frost risk on the planting calendar.",
          "Days with a frost risk now carry a blue marker, and the legend explains the threshold.",
          project="northstar"),
    short("Add machine-readable handoff export", 9, "Add a --json option, but keep the Markdown handoff as the default.",
          "Relayboard prints JSON with --json and keeps the Markdown checklist as its default.", project="relayboard",
          pinned=True),
    short("Sort handoff items by priority", 28, "Sort handoff items so urgent ones come first.",
          "Items now sort by priority, then by the order they were written.", project="relayboard"),
    Conversation("Backfill the venue availability cache", 0.4, rules="autonomous", turns=[Turn(
        "Backfill the availability cache for every venue, then report the hit rate.",
        [Answer("Warming the cache venue by venue and checking hit rates as I go.", hangs=True)])]),
]


def answer_to(prompts: list[str], answers_since: list[int]) -> Answer:
    """The scripted answer to a request whose user messages are `prompts`, oldest
    first, each with the number of model messages after it."""
    for prompt, count in zip(reversed(prompts), reversed(answers_since)):
        for conversation in CONVERSATIONS:
            for turn in conversation.turns:
                if turn.prompt in prompt:
                    return turn.answers[count] if count < len(turn.answers) else Answer("Noted.")
        for _, task, report in REVIEWS:
            if task in prompt:
                return Answer(report, delay=3)
    return Answer("Noted.")
