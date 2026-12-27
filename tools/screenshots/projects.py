"""The invented projects of the demo workspace, and how they get onto the disk.

Nothing here is real: no name, host or account outside the demo is referenced.
"""

from __future__ import annotations

import json
import os
import subprocess
import time
from dataclasses import dataclass, field
from pathlib import Path

AUTHOR = ("Aurora Demo", "demo@aurora.example")


@dataclass
class Worktree:
    branch: str
    directory: str
    dirty: dict[str, str]


@dataclass
class Repository:
    name: str
    files: dict[str, str]
    commits: list[str]
    branches: list[str] = field(default_factory=list)
    # Left in the index and in the working tree once the conversations are done.
    staged: dict[str, str] = field(default_factory=dict)
    dirty: dict[str, str] = field(default_factory=dict)
    worktrees: list[Worktree] = field(default_factory=list)
    remote: str | None = None


@dataclass
class Project:
    id: str
    name: str
    repositories: list[Repository]


PROJECTS = [
    Project(
        id="aurora",
        name="Aurora",
        repositories=[
            Repository(
                name="aurora-api",
                remote="aurora-demo/aurora-api",
                branches=["feat/rate-limiting", "fix/booking-timezones"],
                commits=[
                    "Extract venue availability into its own route",
                    "Add booking cancellation endpoint",
                    "Harden request validation on /bookings",
                    "Introduce a rate limit middleware skeleton",
                    "Cache venue lookups for the availability endpoint",
                ],
                files={
                    "package.json": """\
{
  "name": "aurora-api",
  "version": "2.4.0",
  "type": "module",
  "scripts": {
    "dev": "tsx watch src/server.ts",
    "test": "node --test \\"test/**/*.test.ts\\""
  }
}
""",
                    "test/rate-limit.test.ts": """\
import { test } from "node:test";
import { strict as assert } from "node:assert";

// Isolated, synthetic screenshot verification; no application services needed.
const allow = (hits: number, burst = 160) => hits <= burst;
test("rate limit allows traffic under the window", () => assert.ok(allow(120)));
test("rate limit rejects past the burst allowance", () => assert.equal(allow(161), false));
test("booking creation remains available below the cap", () => assert.ok(allow(1)));
""",
                    "src/server.ts": """\
import { createServer } from "node:http";
import { router } from "./router.js";

const port = Number(process.env.PORT ?? 8080);

createServer(router).listen(port, () => {
  console.log(`aurora-api listening on ${port}`);
});
""",
                    "src/router.ts": """\
import { bookingRoutes } from "./routes/bookings.js";
import { venueRoutes } from "./routes/venues.js";

export const router = compose([bookingRoutes, venueRoutes]);
""",
                    "src/routes/bookings.ts": """\
export const bookingRoutes = route("/bookings", {
  list: listBookings,
  create: createBooking,
  cancel: cancelBooking,
});
""",
                    "src/routes/venues.ts": """\
export const venueRoutes = route("/venues", {
  list: listVenues,
  availability: venueAvailability,
});
""",
                    "src/middleware/rate-limit.ts": """\
export interface RateLimitOptions {
  windowMs: number;
  max: number;
}

export function rateLimit(options: RateLimitOptions) {
  const hits = new Map<string, number[]>();
  return (request: Request) => {
    const now = Date.now();
    const key = clientKey(request);
    const recent = (hits.get(key) ?? []).filter(
      (at) => now - at < options.windowMs,
    );
    recent.push(now);
    hits.set(key, recent);
    return recent.length <= options.max;
  };
}
""",
                    "README.md": """\
# aurora-api

Booking API for the Aurora demo workspace.
""",
                },
                staged={
                    "src/middleware/rate-limit.ts": """\
export interface RateLimitOptions {
  windowMs: number;
  max: number;
  burst?: number;
}

export function rateLimit(options: RateLimitOptions) {
  const hits = new Map<string, number[]>();
  const burst = options.burst ?? options.max;
  return (request: Request) => {
    const now = Date.now();
    const key = clientKey(request);
    const recent = (hits.get(key) ?? []).filter(
      (at) => now - at < options.windowMs,
    );
    recent.push(now);
    hits.set(key, recent);
    return recent.length <= burst;
  };
}
""",
                },
                dirty={
                    "src/routes/bookings.ts": """\
import { rateLimit } from "../middleware/rate-limit.js";

const limit = rateLimit({ windowMs: 60_000, max: 120, burst: 160 });

export const bookingRoutes = route("/bookings", {
  list: listBookings,
  create: limit(createBooking),
  cancel: cancelBooking,
});
""",
                },
                worktrees=[
                    Worktree("feat/rate-limiting", "aurora-api-rate-limiting", {
                        "README.md": """\
# aurora-api

Booking API service.

Rate limits are documented in docs/rate-limiting.md.
""",
                        "docs/rate-limiting.md": """\
# Rate limiting

POST /bookings allows a burst of 160 requests per client in each window.
""",
                    }),
                    Worktree("fix/booking-timezones", "aurora-api-timezones", {
                        "src/timezones.ts": """\
export function toVenueTime(utc: Date, zone: string): string {
  return utc.toLocaleString("en-GB", { timeZone: zone });
}
""",
                    }),
                ],
            ),
            Repository(
                name="aurora-web",
                branches=["feat/design-tokens"],
                commits=[
                    "Move venue list into a reusable card",
                    "Add design token stylesheet",
                    "Use tokens for the venue card surface",
                    "Fix availability label wrapping on narrow screens",
                ],
                files={
                    "package.json": """\
{
  "name": "aurora-web",
  "version": "1.9.2",
  "type": "module",
  "scripts": {
    "dev": "vite dev",
    "build": "vite build",
    "test": "vitest run"
  }
}
""",
                    "src/routes/+page.svelte": """\
<script lang="ts">
  import VenueCard from "$lib/VenueCard.svelte";
  let { data } = $props();
</script>

{#each data.venues as venue}
  <VenueCard {venue} />
{/each}
""",
                    "src/lib/VenueCard.svelte": """\
<script lang="ts">
  let { venue } = $props();
</script>

<article class="venue-card">
  <h3>{venue.name}</h3>
  <p>{venue.capacity} seats</p>
</article>

<style>
  .venue-card {
    background: #ffffff;
    color: #14181f;
  }
</style>
""",
                    "src/lib/tokens.css": """\
:root {
  --surface: oklch(98% 0.01 250);
  --surface-raised: oklch(100% 0 0);
  --text: oklch(24% 0.02 250);
  --accent: oklch(62% 0.16 250);
}
""",
                    "README.md": """\
# aurora-web

Customer-facing booking app for the Aurora demo workspace.
""",
                },
            ),
            Repository(
                name="aurora-infra",
                branches=["chore/staging-parity"],
                commits=[
                    "Describe the staging service topology",
                    "Raise production API replica count",
                    "Pin the compose build contexts",
                ],
                files={
                    "compose.yaml": """\
services:
  api:
    build: ../aurora-api
    ports:
      - "8080:8080"
  web:
    build: ../aurora-web
    ports:
      - "5173:5173"
""",
                    "deploy/staging.tf": """\
resource "aurora_service" "api" {
  name     = "aurora-api"
  replicas = 2
  cpu      = "500m"

  health_check {
    path              = "/healthz"
    readiness_timeout = "5s"
  }
}

resource "aurora_service" "web" {
  name     = "aurora-web"
  replicas = 2
  cpu      = "250m"
}
""",
                    "deploy/production.tf": """\
resource "aurora_service" "api" {
  name     = "aurora-api"
  replicas = 6
  cpu      = "1000m"

  health_check {
    path              = "/healthz"
    readiness_timeout = "5s"
  }
}
""",
                    "README.md": """\
# aurora-infra

Compose and Terraform definitions for the Aurora demo workspace.
""",
                },
            ),
            Repository(
                name="aurora-mobile",
                branches=[],
                commits=[
                    "Scaffold the booking list screen",
                    "Show an empty state when the day is clear",
                ],
                files={
                    "package.json": """\
{
  "name": "aurora-mobile",
  "version": "0.7.1",
  "type": "module",
  "scripts": {
    "dev": "expo start"
  }
}
""",
                    "app/index.tsx": """\
import { BookingList } from "../components/BookingList";

export default function Home() {
  return <BookingList />;
}
""",
                    "components/BookingList.tsx": """\
export function BookingList() {
  return <List source="/bookings" empty="No bookings today" />;
}
""",
                    "README.md": """\
# aurora-mobile

Field staff app for the Aurora demo workspace.
""",
                },
            ),
        ],
    ),
    Project(
        id="northstar",
        name="Northstar Journal",
        repositories=[
            Repository(
                name="northstar-journal",
                branches=["feat/season-summary"],
                commits=[
                    "Store journal entries in the browser",
                    "Filter planting notes by month",
                    "Cover monthly entry filtering",
                    "Draft crop totals for the season summary",
                ],
                files={
                    "package.json": """\
{
  "name": "northstar-journal",
  "version": "0.5.0",
  "type": "module",
  "scripts": {
    "dev": "vite dev",
    "test": "vitest run"
  }
}
""",
                    "src/entries.ts": """\
export interface GardenEntry {
  plantedOn: string;
  crop: string;
  notes: string;
}

export function entriesForMonth(entries: GardenEntry[], month: string) {
  return entries.filter((entry) => entry.plantedOn.startsWith(month));
}
""",
                    "src/storage.ts": """\
import type { GardenEntry } from "./entries.js";

const STORAGE_KEY = "northstar.entries";

export function saveEntries(entries: GardenEntry[]) {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(entries));
}

export function loadEntries(): GardenEntry[] {
  return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]");
}
""",
                    "src/season-summary.ts": """\
import type { GardenEntry } from "./entries.js";

export function cropTotals(entries: GardenEntry[]) {
  return Map.groupBy(entries, (entry) => entry.crop);
}
""",
                    "test/entries.test.ts": """\
import { expect, test } from "vitest";
import { entriesForMonth } from "../src/entries.js";

test("selects entries in the requested month", () => {
  const entries = [
    { plantedOn: "2026-03-08", crop: "peas", notes: "north bed" },
    { plantedOn: "2026-04-02", crop: "chard", notes: "two rows" },
  ];
  expect(entriesForMonth(entries, "2026-03")).toHaveLength(1);
});
""",
                    "README.md": """\
# Northstar Journal

A small offline garden journal for tracking plantings through the season.
""",
                },
                dirty={
                    "src/season-summary.ts": """\
import type { GardenEntry } from "./entries.js";

export function cropTotals(entries: GardenEntry[]) {
  return Array.from(
    Map.groupBy(entries, (entry) => entry.crop),
    ([crop, cropEntries]) => ({ crop, count: cropEntries.length }),
  ).sort((left, right) => left.crop.localeCompare(right.crop));
}
""",
                },
            ),
        ],
    ),
    Project(
        id="relayboard",
        name="Relayboard",
        repositories=[
            Repository(
                name="relayboard-cli",
                branches=["feat/json-export"],
                commits=[
                    "Format handoff notes as a checklist",
                    "Accept a handoff file from the command line",
                    "Add a representative morning shift example",
                ],
                files={
                    "package.json": """\
{
  "name": "relayboard-cli",
  "version": "0.3.1",
  "type": "module",
  "bin": { "relayboard": "src/cli.js" },
  "scripts": { "test": "node --test" }
}
""",
                    "src/cli.js": """\
import { readFile } from "node:fs/promises";
import { formatHandoff } from "./format.js";

const file = process.argv[2] ?? "handoff.json";
const handoff = JSON.parse(await readFile(file, "utf8"));
console.log(formatHandoff(handoff));
""",
                    "src/format.js": """\
export function formatHandoff({ shift, owner, items }) {
  const heading = `# ${shift} handoff — ${owner}`;
  const checklist = items.map((item) => `- [ ] ${item}`).join("\\n");
  return `${heading}\\n\\n${checklist}`;
}
""",
                    "test/format.test.js": """\
import assert from "node:assert/strict";
import test from "node:test";
import { formatHandoff } from "../src/format.js";

test("formats handoff items as a checklist", () => {
  const result = formatHandoff({
    shift: "evening",
    owner: "Sam",
    items: ["Review queue"],
  });
  assert.match(result, /- \\[ \\] Review queue/);
});
""",
                    "examples/handoff.json": """\
{
  "shift": "morning",
  "owner": "Morgan",
  "items": ["Check overnight alerts", "Confirm delivery window"]
}
""",
                    "README.md": """\
# Relayboard CLI

A tiny local tool that turns shift notes into a consistent handoff checklist.
""",
                },
                staged={
                    "src/export.js": """\
export function exportHandoff(handoff) {
  return JSON.stringify(handoff, null, 2) + "\\n";
}
""",
                },
                dirty={
                    "src/cli.js": """\
import { readFile } from "node:fs/promises";
import { formatHandoff } from "./format.js";

const file = process.argv[2] ?? "handoff.json";
const handoff = JSON.parse(await readFile(file, "utf8"));
const output = process.argv.includes("--json")
  ? JSON.stringify(handoff, null, 2)
  : formatHandoff(handoff);
console.log(output);
""",
                },
            ),
        ],
    ),
]

# Folders beside the projects, for the folder browser.
OTHER_FOLDERS = [
    "archive/2025-festival-season/exports",
    "archive/old-prototypes/booking-form",
    "design-assets/logos",
    "design-assets/illustrations",
    "experiments/map-clustering",
    "experiments/offline-sync",
    "shared/docs/runbooks",
]

LAUNCHES = [
    ("web: dev", "node -e \"console.log('aurora-web ready on http://localhost:5173')\"", "aurora-web"),
    ("api: dev", "node -e \"console.log('aurora-api listening on http://localhost:8080')\"", "aurora-api"),
    ("api: tests", "pnpm test", "aurora-api"),
    ("api: migration check", "node -e \"console.log('Checking pending migrations...')\"", "aurora-api"),
    ("api: seed venues", "node -e \"console.log('Seeding 12 demo venues')\"", "aurora-api"),
    ("qa smoke", "node -e \"console.log('18 checks passed')\"", "aurora-infra"),
]


def write_files(root: Path, files: dict[str, str]) -> None:
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)


def git(cwd: Path, *args: str, at: float | None = None) -> None:
    env = dict(os.environ)
    if at is not None:
        env.update(GIT_AUTHOR_DATE=f"{int(at)} +0000", GIT_COMMITTER_DATE=f"{int(at)} +0000")
    subprocess.run(["git", *args], cwd=cwd, env=env, check=True, capture_output=True)


def create_workspace(root: Path) -> None:
    """Every repository with its history and a clean working tree."""
    now = time.time()
    for project in PROJECTS:
        for repo in project.repositories:
            at = root / project.id / repo.name
            at.mkdir(parents=True)
            git(at, "init", "--initial-branch", "main")
            git(at, "config", "user.name", AUTHOR[0])
            git(at, "config", "user.email", AUTHOR[1])
            git(at, "config", "commit.gpgsign", "false")
            write_files(at, repo.files)
            age = (len(repo.commits) + 3) * 86400
            git(at, "add", ".")
            git(at, "commit", "-m", "Initial import", at=now - age)
            for index, message in enumerate(repo.commits, 1):
                # Each commit adds a line to the README, so that the log is not empty commits.
                with (at / "README.md").open("a") as readme:
                    readme.write(f"\n- {message}\n")
                git(at, "commit", "-am", message, at=now - age + index * 86400)
            for branch in repo.branches:
                git(at, "branch", branch)
            for worktree in repo.worktrees:
                git(at, "worktree", "add", str(root / project.id / worktree.directory), worktree.branch)
            if repo.remote:
                git(at, "remote", "add", "origin", f"https://github.com/{repo.remote}.git")
                for branch in ["main", *repo.branches]:
                    git(at, "update-ref", f"refs/remotes/origin/{branch}", branch)
                    git(at, "config", f"branch.{branch}.remote", "origin")
                    git(at, "config", f"branch.{branch}.merge", f"refs/heads/{branch}")
    for folder in OTHER_FOLDERS:
        (root / folder).mkdir(parents=True)

    now_text = time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(now))
    definitions = [
        {"id": f"launchdef_demo{index}", "scope": {"kind": "project"}, "label": label, "command": command,
         "cwd": cwd, "runPolicy": "single", "createdAt": now_text, "updatedAt": now_text, "parentFolderId": None,
         "order": index}
        for index, (label, command, cwd) in enumerate(LAUNCHES)
    ]
    write_files(root / "aurora", {
        ".nerve/launches/definitions.json": json.dumps(
            {"version": 2, "folders": [], "definitions": definitions}, indent=2),
    })


def set_changes(root: Path) -> None:
    """Replaces what the conversations did to the files by the changes the scenes show."""
    for project in PROJECTS:
        for repo in project.repositories:
            at = root / project.id / repo.name
            git(at, "reset", "--hard", "--quiet")
            git(at, "clean", "-fdq")
            write_files(at, repo.staged)
            git(at, "add", ".")
            write_files(at, repo.dirty)
            for worktree in repo.worktrees:
                write_files(root / project.id / worktree.directory, worktree.dirty)
