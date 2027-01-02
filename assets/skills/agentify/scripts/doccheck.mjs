#!/usr/bin/env node
// Checks of docs/, local/ and AGENTS.md. Node >= 18, no dependencies. Run from the root. Report-only.
//   node doccheck.mjs links     [PATH...]           broken relative links/#anchors in .md and .html, and links from
//                                                   shared files into local/ (default: docs AGENTS.md)
//   node doccheck.mjs refs      [PATH...]           backticked paths/symbols absent from code (WARN only; same default)
//   node doccheck.mjs structure [--proposals DIR]   local/ ignored and in one place, entry files, proposal headers
//                                                   (ERROR); folder names, size, stale drafts (WARN)
// Exit: 0 = ok or WARN only; 1 = any ERROR; 2 = usage error, path not found, internal error.
// Not checked: root-relative (/x) links, links inside HTML comments.
// Silence a size WARN on a deliberately long file with <!-- size: reviewed -->.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { spawnSync } from "node:child_process";
import {
  basename,
  dirname,
  extname,
  join,
  relative,
  resolve,
  sep,
} from "node:path";

const WORDS_WARN = { entry: 800, page: 1500 };
const MUST_MAX = 10;
const STALE_DAYS = 180;

const read = (p) => readFileSync(p, "utf8").replace(/\r\n?/g, "\n");
const isDir = (p) => existsSync(p) && statSync(p).isDirectory();
const posix = (p) => p.split(sep).join("/");
const dec = (x) => {
  try {
    return decodeURIComponent(x);
  } catch {
    return x;
  }
};
const stripFences = (s) =>
  s.replace(/^(```|~~~)[^\n]*\n[\s\S]*?^\1[^\n]*$/gm, "");
// Linear scan: drops every comment, including an unterminated trailing one.
const stripComments = (s) => {
  let out = "";
  let i = 0;
  for (let start; (start = s.indexOf("<!--", i)) !== -1;) {
    out += s.slice(i, start);
    const end = s.indexOf("-->", start + 4);
    if (end === -1) return out;
    i = end + 3;
  }
  return out + s.slice(i);
};
const stripCode = (s) =>
  stripComments(stripFences(s)).replace(/`[^`\n]*`/g, "");
const git = (...a) => {
  const r = spawnSync("git", a, { encoding: "utf8", maxBuffer: 1 << 28 });
  return r.status === 0 ? r.stdout : null;
};
const inGit = () =>
  git("rev-parse", "--is-inside-work-tree")?.trim() === "true";
const isRepo = (d) => existsSync(join(d, ".git"));
const SKIP_DIRS = new Set(["node_modules", "local", "target", "vendor"]);
// Repositories up to two folders below the root: the components of a workspace.
function childRepos(dir = ".", depth = 2) {
  return readdirSync(dir, { withFileTypes: true })
    .filter(
      (e) =>
        e.isDirectory() && !e.name.startsWith(".") && !SKIP_DIRS.has(e.name),
    )
    .sort((a, b) => a.name.localeCompare(b.name))
    .flatMap((e) => {
      const d = join(dir, e.name);
      if (isRepo(d)) return [d];
      return depth > 1 ? childRepos(d, depth - 1) : [];
    });
}

function walk(p, exts) {
  if (!isDir(p)) return existsSync(p) ? [p] : [];
  return readdirSync(p, { withFileTypes: true })
    .sort((a, b) => a.name.localeCompare(b.name))
    .flatMap((e) => {
      const q = join(p, e.name);
      if (!existsSync(q)) return []; // dangling symlink
      return isDir(q)
        ? walk(q, exts)
        : exts.includes(extname(e.name))
          ? [q]
          : [];
    });
}

function targets(args, exts, fallback) {
  const list = args.length ? args : fallback.filter((f) => existsSync(f));
  if (!list.length) usage(`nothing to check: no ${fallback.join(" or ")}`);
  for (const a of list) if (!existsSync(a)) usage(`path not found: ${a}`);
  return list.flatMap((a) => walk(a, exts));
}

// GitHub-style heading slugs (ATX + setext), with -1, -2 suffixes for duplicates. Cached.
const anchorCache = new Map();
function anchors(file) {
  if (anchorCache.has(file)) return anchorCache.get(file);
  const src = read(file);
  const ids = new Set(
    [...src.matchAll(/\b(?:id|name)\s*=\s*["']?([^"'\s>]+)/gi)].map(
      (m) => m[1],
    ),
  );
  if (extname(file) !== ".html") {
    const body = stripFences(src).replace(
      /^([^\n#>\-*|][^\n]*)\n(=+|-{2,})[ \t]*$/gm,
      "# $1",
    );
    const seen = new Map();
    for (const [, h] of body.matchAll(/^#{1,6}\s+(.+?)\s*#*\s*$/gm)) {
      const base = h
        .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
        .replace(/[`*~]/g, "")
        .trim()
        .toLowerCase()
        .replace(/[^\p{L}\p{N}\s_-]/gu, "")
        .replace(/\s/g, "-");
      const n = seen.get(base) ?? 0;
      seen.set(base, n + 1);
      ids.add(n ? `${base}-${n}` : base);
    }
  }
  anchorCache.set(file, ids);
  return ids;
}

const HREF = /\b(?:href|src)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi;
function linkTargets(file) {
  const src = read(file);
  const html = (s) => [...s.matchAll(HREF)].map((m) => m[1] ?? m[2] ?? m[3]);
  if (extname(file) === ".html") return html(stripComments(src));
  const s = stripCode(src);
  // Inline links allow one level of balanced parentheses in the target.
  const inline = [
    ...s.matchAll(
      /\]\(\s*(<[^>]+>|(?:[^()\s]|\([^()\s]*\))+)(?:\s+["'(][^)]*)?\s*\)/g,
    ),
  ].map((m) => m[1].replace(/^<|>$/g, ""));
  const refdef = [...s.matchAll(/^\s{0,3}\[[^\]]+\]:\s*<?([^\s>]+)>?/gm)].map(
    (m) => m[1],
  );
  return [...inline, ...refdef, ...html(s)];
}

const external = (t) =>
  /^[a-z][a-z0-9+.-]*:/i.test(t) || t.startsWith("//") || t.startsWith("/");
const splitTarget = (t) => {
  const [p, f] = t.split("#");
  return [dec(p.split("?")[0]), f && dec(f)];
};

function checkLink(file, t) {
  if (!t || external(t)) return null;
  const [path, frag] = splitTarget(t);
  const dest = path ? resolve(dirname(file), path) : resolve(file);
  if (inLocal(dest) && !inLocal(file))
    return `ERROR ${posix(file)}: ${t} (links into local/, which only this machine has)`;
  if (!existsSync(dest)) return `ERROR ${posix(file)}: ${t} (missing)`;
  if (
    frag &&
    !isDir(dest) &&
    [".md", ".html"].includes(extname(dest)) &&
    !anchors(dest).has(frag)
  )
    return `ERROR ${posix(file)}: ${t} (anchor)`;
  return null;
}

const DEFAULT_PATHS = ["docs", "AGENTS.md"];
const inLocal = (p) => posix(relative(".", p)).split("/")[0] === "local";

function links(args) {
  return targets(args, [".md", ".html"], DEFAULT_PATHS).flatMap((f) =>
    linkTargets(f)
      .map((t) => checkLink(f, t))
      .filter(Boolean),
  );
}

const PATHISH = /^\.{0,2}[\\/]?[\w.-]+([\\/][\w.-]+)+[\\/]?$/;
const IDENT = /^(?:[A-Za-z_]\w*::)*([A-Za-z_]\w*)(?:\(.*\))?$/;
const CODEISH =
  /^(?:[A-Z][a-z0-9]+[A-Z]\w*|[A-Z][A-Z0-9]*_[A-Z0-9_]+|[a-z][a-z0-9]*_[a-z0-9_]+)$/;

// Advisory. Blind spots: path:line / #L anchors / globs are skipped; a symbol found only in a comment counts as found.
function refs(args) {
  const repos = [...(inGit() ? ["."] : []), ...childRepos()];
  if (!repos.length) return ["WARN refs: no git repository here; skipped"];
  const files = repos.flatMap((repo) =>
    (
      git(
        "-C",
        repo,
        "-c",
        "core.quotepath=off",
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
      ) ?? ""
    )
      .split("\0")
      .filter(Boolean)
      .map((x) => posix(join(repo, x))),
  );
  const dirs = new Set(files.flatMap((x) => x.split("/").slice(0, -1)));
  const symCache = new Map();
  const symFound = (s) => {
    if (!symCache.has(s))
      symCache.set(
        s,
        repos.some(
          (repo) =>
            spawnSync("git", [
              "-C",
              repo,
              "grep",
              "--untracked",
              "-qwI",
              s,
              "--",
              ".",
              ":!*.md",
              ":!*.html",
            ]).status !== 1,
        ),
      );
    return symCache.get(s);
  };
  const out = [];
  for (const f of targets(args, [".md"], DEFAULT_PATHS)) {
    const toks = new Set(
      [...stripFences(read(f)).matchAll(/`([^`\n]+)`/g)].map((m) =>
        m[1].trim().replace(/[,.]$/, ""),
      ),
    );
    for (const tok of toks) {
      if (/\s|=/.test(tok)) continue;
      if (PATHISH.test(tok)) {
        const t = tok
          .replace(/\\/g, "/")
          .replace(/^\.{0,2}\//, "")
          .replace(/\/$/, "");
        if (!dirs.has(t.split("/")[0])) continue; // runtime path, not a repo path
        const hit = files.some(
          (x) =>
            x === t ||
            x.endsWith("/" + t) ||
            x.startsWith(t + "/") ||
            x.includes("/" + t + "/"),
        );
        if (!hit)
          out.push(
            `WARN ${posix(f)}: \`${tok}\` (path not found; confirm before acting)`,
          );
        continue;
      }
      const m = IDENT.exec(tok);
      if (m && CODEISH.test(m[1]) && !symFound(m[1]))
        out.push(
          `WARN ${posix(f)}: \`${tok}\` (symbol not found; confirm before acting)`,
        );
    }
  }
  return out;
}

const STATUSES = ["Draft", "Accepted", "Active"];
const DATED = /^\d{4}-\d{2}-\d{2}-[a-z0-9]+(?:-[a-z0-9]+)*$/;
const DEBT_LOOSE = /^[ \t]*(?:[-*+][ \t]+)?\**known debt\**[ \t]*:/im;

// A proposal starts with "# <Title>", then "**Status:** <status>".
function proposalProblem(s) {
  const [title, meta] = stripComments(s)
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean);
  if (!/^# \S/.test(title ?? "")) return 'first line is not "# <Title>"';
  const status = /^\*\*Status:\*\*\s*(\S+)$/.exec(meta ?? "")?.[1];
  if (!STATUSES.includes(status))
    return `no "**Status:** ${STATUSES.join("|")}" line after the title`;
  return null;
}

// The one folder that holds local/: the primary checkout, or the workspace root.
function primaryRoot() {
  const first = git("worktree", "list", "--porcelain")?.split(/\r?\n/)[0];
  return first?.startsWith("worktree ") ? first.slice(9) : resolve(".");
}

function checkLocal(root, out) {
  const ignored = spawnSync("git", ["check-ignore", "-q", "local/x"]).status;
  if (inGit() && ignored === 1)
    out.push("ERROR .gitignore: local/ is not ignored; add /local/");
  if (inGit() && git("ls-files", "--", "local")?.trim())
    out.push("ERROR local/: Git tracks files in it");
  if (resolve(root) !== resolve(".") && isDir("local"))
    out.push(
      `ERROR local/: this is a worktree; move its content to ${posix(join(root, "local"))}`,
    );
  for (const repo of childRepos())
    if (isDir(join(repo, "local")))
      out.push(
        `WARN ${posix(join(repo, "local"))}: a workspace keeps one local/, in its root`,
      );
  for (const kind of ["qa", "scratch"]) {
    const dir = join(root, "local", kind);
    if (!isDir(dir)) continue;
    const odd = readdirSync(dir).filter((n) => !DATED.test(n));
    if (odd.length)
      out.push(
        `WARN local/${kind}: ${odd.length} entries not named yyyy-mm-dd-<name>, such as ${odd[0]}`,
      );
  }
}

function checkDocs(out) {
  const readme = join("docs", "README.md");
  if (!existsSync(readme)) out.push("ERROR docs/README.md: missing");
  if (!isDir("docs")) return;
  for (const f of walk("docs", [".md"])) {
    const s = read(f);
    const limit = f === readme ? WORDS_WARN.entry : WORDS_WARN.page;
    const words = s.split(/\s+/).filter(Boolean).length;
    if (words > limit && !s.includes("<!-- size: reviewed -->"))
      out.push(
        `WARN ${posix(f)}: ${words} words (> ~${limit}); fine if all of it is useful`,
      );
    const prose = stripCode(s);
    const musts = (prose.match(/\bMUST\b/g) ?? []).length;
    if (musts > MUST_MAX)
      out.push(
        `WARN ${posix(f)}: ${musts} MUST rules (> ${MUST_MAX}); are some only defaults?`,
      );
    if (DEBT_LOOSE.test(prose))
      out.push(
        `WARN ${posix(f)}: write debt as a blockquote ("> **Known debt:** ...")`,
      );
  }
}

function checkAgentFiles(out) {
  if (!existsSync("AGENTS.md")) out.push("ERROR AGENTS.md: missing");
  else {
    const s = read("AGENTS.md");
    for (const name of ["docs/README.md", "local/"])
      if (!s.includes(name))
        out.push(`ERROR AGENTS.md: does not mention ${name}`);
    for (const name of [
      "proposals/",
      "local/qa/",
      "local/scratch/",
      "git worktree list",
    ])
      if (!s.includes(name))
        out.push(
          `WARN AGENTS.md: no rule about ${name}; agents learn it only here`,
        );
    for (const repo of childRepos())
      if (!s.includes(`${posix(repo)}/`) && !s.includes(`\`${posix(repo)}\``))
        out.push(`WARN AGENTS.md: does not mention the repository ${repo}/`);
  }
  for (const repo of childRepos()) {
    const file = join(repo, "AGENTS.md");
    if (!existsSync(file)) out.push(`WARN ${posix(file)}: missing`);
    else if (read(file).includes("../"))
      out.push(
        `ERROR ${posix(file)}: names a path outside its repository (../), which a clone of it alone lacks`,
      );
  }
}

function checkProposals(dir, out) {
  for (const name of readdirSync(dir).sort()) {
    const p = join(dir, name);
    if (name === "README.md" || (!isDir(p) && extname(name) !== ".md"))
      continue;
    const entry = isDir(p) ? join(p, "README.md") : p;
    if (!existsSync(entry)) {
      out.push(`ERROR ${posix(p)}: folder proposal without README.md`);
      continue;
    }
    const s = read(entry);
    const problem = proposalProblem(s);
    if (problem) out.push(`ERROR ${posix(entry)}: ${problem}`);
    // An ignored file has no commit, so its own date counts.
    const committed = Number(git("log", "-1", "--format=%ct", "--", p)?.trim());
    const changed = committed ? committed * 1000 : statSync(entry).mtimeMs;
    if (
      /^\*\*Status:\*\* Draft/m.test(s) &&
      Date.now() - changed > STALE_DAYS * 86400e3
    )
      out.push(
        `WARN ${posix(entry)}: Draft untouched for ${STALE_DAYS} days; ask whether to keep it`,
      );
  }
}

function structure(args) {
  const named = args[0] === "--proposals";
  if (args.length !== (named ? 2 : 0)) usage("structure takes [--proposals DIR]");
  const out = [];
  const root = primaryRoot();
  checkLocal(root, out);
  checkDocs(out);
  checkAgentFiles(out);
  const proposals = named ? args[1] : join(root, "local", "proposals");
  if (named && !isDir(proposals)) usage(`path not found: ${proposals}`);
  if (isDir(proposals)) checkProposals(proposals, out);
  return out;
}

function usage(msg) {
  if (msg) console.error(`doccheck: ${msg}`);
  console.error("usage: node doccheck.mjs links|refs [PATH...] | structure [--proposals DIR]");
  process.exit(2);
}

const [cmd, ...args] = process.argv.slice(2);
const run = { links, refs, structure }[cmd];
if (!run) usage();
let res;
try {
  res = run(args);
} catch (e) {
  console.error(`doccheck: internal error: ${e.message}`);
  process.exit(2);
}
const errors = res.filter((r) => r.startsWith("ERROR")).length;
console.log(
  res.length
    ? `${res.join("\n")}\n${cmd}: ${errors} ERROR, ${res.length - errors} WARN`
    : `${cmd}: ok`,
);
process.exit(errors ? 1 : 0);
