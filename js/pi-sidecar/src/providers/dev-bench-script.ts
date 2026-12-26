/**
 * Deterministic turn scripts for the dev-only "Scripted Bench" model. The
 * default script mimics a real coding run (thinking + text + one tool call per
 * turn, ~12 calls); the burst script issues parallel tool calls that complete
 * together. Both keep UI streaming benchmarks repeatable without a real model.
 * Pure data: the provider in `dev-bench-provider.ts` streams it.
 */

export interface DevBenchToolCall {
  name: string;
  args: Record<string, unknown>;
}

export interface DevBenchTurn {
  thinking: string;
  text: string;
  /** Issued together in one assistant message, so they run in parallel. */
  tools: DevBenchToolCall[];
}

export const DEV_BENCH_DEFAULT_DIR = "qa-sandbox-bench-scripted";
/** A scratch folder with this prefix in the prompt selects the burst script. */
export const DEV_BENCH_BURST_PREFIX = "qa-sandbox-burst-";
/** This prefix selects the interactive script (questions, then a command). */
export const DEV_BENCH_ASK_PREFIX = "qa-sandbox-ask-";

const FILLER = [
  "Let me think about how the pieces fit together before changing anything.",
  "The storage format should stay trivial so the tests remain easy to reason about.",
  "Keeping each step small makes the progress easy to follow and easy to verify.",
  "I will prefer the standard library only, so there is nothing to install.",
  "Each command needs a clear exit status and a readable error message.",
  "It is worth double checking edge cases such as an empty list or a missing id.",
];

/** Grows `base` with fixed filler sentences to at least `length` characters. */
function pad(base: string, length: number, seed: number): string {
  let text = base;
  for (let index = seed; text.length < length; index += 1) {
    text += ` ${FILLER[index % FILLER.length]}`;
  }
  return text;
}

const TODO_PY = `"""Tiny JSON-backed todo list."""
import argparse
import json
import os
import sys

DEFAULT_PATH = "todos.json"


def load(path=DEFAULT_PATH):
    if not os.path.exists(path):
        return []
    with open(path, "r", encoding="utf-8") as handle:
        return json.load(handle)


def save(items, path=DEFAULT_PATH):
    with open(path, "w", encoding="utf-8") as handle:
        json.dump(items, handle, indent=2)


def add(items, title):
    next_id = max((item["id"] for item in items), default=0) + 1
    items.append({"id": next_id, "title": title, "done": False})
    return items[-1]


def mark_done(items, item_id):
    for item in items:
        if item["id"] == item_id:
            item["done"] = True
            return item
    raise KeyError(item_id)


def remove(items, item_id):
    for index, item in enumerate(items):
        if item["id"] == item_id:
            return items.pop(index)
    raise KeyError(item_id)


def render(items):
    return "\\n".join(
        "[{}] {} {}".format("x" if item["done"] else " ", item["id"], item["title"])
        for item in items
    )


def main(argv=None):
    parser = argparse.ArgumentParser(description="Manage a todo list")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("list")
    sub.add_parser("add").add_argument("title")
    sub.add_parser("done").add_argument("id", type=int)
    sub.add_parser("remove").add_argument("id", type=int)
    args = parser.parse_args(argv)
    items = load()
    try:
        if args.command == "add":
            add(items, args.title)
        elif args.command == "done":
            mark_done(items, args.id)
        elif args.command == "remove":
            remove(items, args.id)
        else:
            print(render(items))
            return 0
    except KeyError:
        print("no such todo", file=sys.stderr)
        return 1
    save(items)
    return 0


if __name__ == "__main__":
    sys.exit(main())
`;

const TEST_PY = `import unittest

import todo


class TodoTests(unittest.TestCase):
    def test_add_assigns_incrementing_ids(self):
        items = []
        first = todo.add(items, "write code")
        second = todo.add(items, "write tests")
        self.assertEqual((first["id"], second["id"]), (1, 2))

    def test_done_marks_item(self):
        items = []
        todo.add(items, "ship it")
        self.assertTrue(todo.mark_done(items, 1)["done"])

    def test_remove_missing_raises(self):
        with self.assertRaises(KeyError):
            todo.remove([], 7)

    def test_render_shows_state(self):
        items = []
        todo.add(items, "a")
        todo.mark_done(items, 1)
        self.assertEqual(todo.render(items), "[x] 1 a")


if __name__ == "__main__":
    unittest.main()
`;

const README = `# Todo CLI

A tiny JSON-backed todo list.

    python3 todo.py add "buy milk"
    python3 todo.py list
    python3 todo.py done 1
    python3 todo.py remove 1

Run the tests with \`python3 -m unittest\`.
`;

/** The ordered turns for a run whose scratch folder is `dir`. */
export function buildDevBenchScript(dir: string): DevBenchTurn[] {
  const turn = (
    thinking: string,
    text: string,
    tool: DevBenchToolCall | undefined,
    index: number,
  ): DevBenchTurn => ({
    thinking: pad(thinking, 2200, index),
    text,
    tools: tool ? [tool] : [],
  });
  const streamCommand =
    'for i in 1 2 3 4 5 6 7 8 9 10 11 12; do echo "check $i: ok"; sleep 0.4; done';
  const turns: [string, string, DevBenchToolCall?][] = [
    [
      "The task is a small Python todo CLI in a scratch folder; first the folder itself.",
      `Creating ${dir}.`,
      { name: "bash", args: { command: `mkdir -p ${dir}` } },
    ],
    [
      "The main module comes first, with load, save and the four commands.",
      "Writing todo.py with add, list, done and remove.",
      { name: "write", args: { path: `${dir}/todo.py`, content: TODO_PY } },
    ],
    [
      "Documentation is short; it only needs the usage lines.",
      "Adding a README.",
      { name: "write", args: { path: `${dir}/README.md`, content: README } },
    ],
    [
      "The tests should exercise the pure helpers, not the filesystem.",
      "Adding unit tests.",
      {
        name: "write",
        args: { path: `${dir}/test_todo.py`, content: TEST_PY },
      },
    ],
    [
      "Run the suite once to see where things stand.",
      "Running the tests.",
      {
        name: "bash",
        args: { command: "python3 -m unittest -v", cwd: dir },
      },
    ],
    [
      "A short command with streaming output exercises live tool output.",
      "Running a few sanity checks that print as they go.",
      { name: "bash", args: { command: streamCommand, cwd: dir } },
    ],
    [
      "The data file location should be configurable for scripting.",
      "Making the storage path configurable through TODO_FILE.",
      {
        name: "edit",
        args: {
          path: `${dir}/todo.py`,
          edits: [
            {
              oldText: 'DEFAULT_PATH = "todos.json"',
              newText:
                'DEFAULT_PATH = os.environ.get("TODO_FILE", "todos.json")',
            },
          ],
        },
      },
    ],
    [
      "Re-run the tests after the edit.",
      "Re-running the tests.",
      { name: "bash", args: { command: "python3 -m unittest", cwd: dir } },
    ],
    [
      "Now review: first find where each command is handled.",
      "Searching for the command handlers.",
      { name: "grep", args: { pattern: "def ", path: dir } },
    ],
    [
      "Read the module once more in full.",
      "Reading todo.py.",
      { name: "read", args: { path: `${dir}/todo.py` } },
    ],
    [
      "And the tests.",
      "Reading test_todo.py.",
      { name: "read", args: { path: `${dir}/test_todo.py` } },
    ],
    [
      "A last look at what the folder contains.",
      "Listing the final files.",
      { name: "bash", args: { command: "ls -la", cwd: dir } },
    ],
  ];
  const script = turns.map(([thinking, text, tool], index) =>
    turn(thinking, text, tool, index),
  );
  script.push({
    thinking: pad("Time to summarize the work.", 500, 3),
    tools: [],
    text: `The todo CLI is ready in ${dir}.\n\n- todo.py: add, list, done and remove commands backed by a JSON file (path configurable with TODO_FILE).\n- README.md: usage examples.\n- test_todo.py: four unit tests that pass under python3 -m unittest.\n\nI reviewed the code with grep and read, and every step of the plan is complete.`,
  });
  return script;
}

export const DEV_BENCH_BURST_FILES = 8;

/**
 * Parallel-tool bursts: set up eight modules, then twice read all of them plus
 * one grep in a single assistant message, so nine results land together.
 */
export function buildDevBurstScript(dir: string): DevBenchTurn[] {
  const files = Array.from(
    { length: DEV_BENCH_BURST_FILES },
    (_, index) => `${dir}/module_${index + 1}.py`,
  );
  const burst = (pattern: string): DevBenchToolCall[] => [
    ...files.map((path) => ({ name: "read", args: { path } })),
    { name: "grep", args: { pattern, path: dir } },
  ];
  return [
    {
      thinking: pad("Set up a folder with a module to copy.", 600, 0),
      text: `Creating ${dir}.`,
      tools: [
        { name: "bash", args: { command: `mkdir -p ${dir}` } },
        { name: "write", args: { path: files[0], content: TODO_PY } },
      ],
    },
    {
      thinking: pad("Copy it so there are several files to read.", 600, 1),
      text: "Copying the module.",
      tools: [
        {
          name: "bash",
          args: {
            command: files
              .slice(1)
              .map((path) => `cp ${files[0]} ${path}`)
              .join(" && "),
          },
        },
      ],
    },
    {
      thinking: pad("Read every module and search them at once.", 600, 2),
      text: "Reading all modules in parallel.",
      tools: burst("def "),
    },
    {
      thinking: pad("Once more with a different search.", 600, 3),
      text: "Reading them again.",
      tools: burst("import"),
    },
    {
      thinking: pad("Time to summarize.", 300, 4),
      text: `Read ${DEV_BENCH_BURST_FILES} modules twice in ${dir}.`,
      tools: [],
    },
  ];
}

/**
 * Interaction QA: a two-question ask_user (options, context, recommendation
 * and free text), a single-question one with options, then a command that
 * needs approval under an asking permission set.
 */
export function buildDevAskScript(dir: string): DevBenchTurn[] {
  return [
    {
      thinking: pad("A few decisions are the user's to make.", 300, 0),
      text: "Two questions before I start.",
      tools: [
        {
          name: "ask_user",
          args: {
            questions: [
              {
                id: "storage",
                question: "Where should the todo list be **stored**?",
                context:
                  "The CLI keeps its items between runs. A JSON file is simplest; SQLite handles concurrent writers.",
                recommendation: "JSON, since one user runs it at a time.",
                options: [
                  {
                    label: "JSON file",
                    description: "One file next to the script.",
                    recommended: true,
                  },
                  { label: "SQLite", description: "A small database file." },
                ],
              },
              {
                id: "name",
                question: "What should the command be called?",
              },
            ],
          },
        },
      ],
    },
    {
      thinking: pad("One more choice, with options only.", 300, 1),
      text: "And one more.",
      tools: [
        {
          name: "ask_user",
          args: {
            questions: [
              {
                id: "tests",
                question: "Should I add unit tests?",
                options: [{ label: "Yes" }, { label: "No" }],
              },
            ],
          },
        },
      ],
    },
    {
      thinking: pad("Create the folder; this command needs approval.", 300, 2),
      text: `Creating ${dir}.`,
      tools: [{ name: "bash", args: { command: `mkdir -p /tmp/${dir}` } }],
    },
    {
      thinking: pad("Done.", 200, 3),
      text: "All questions answered and the folder exists.",
      tools: [],
    },
  ];
}

/** The script a run follows, chosen by the scratch folder named in its prompt. */
export function buildDevScript(dir: string): DevBenchTurn[] {
  if (dir.startsWith(DEV_BENCH_ASK_PREFIX)) return buildDevAskScript(dir);
  return dir.startsWith(DEV_BENCH_BURST_PREFIX)
    ? buildDevBurstScript(dir)
    : buildDevBenchScript(dir);
}

export const DEV_BENCH_PROVIDER = "nerve-dev-scripted";
export const DEV_BENCH_MODEL = "scripted-bench";
export const DEV_BENCH_MODEL_NAME = "Scripted Bench";

/** Streaming shape: 16 tokens/delta (64 chars) every ~30 ms. */
export const DEV_BENCH_TOKEN_SIZE = 16;
export const DEV_BENCH_TOKENS_PER_SECOND = 533;
/** Simulated time-to-first-token before each turn. */
export const DEV_BENCH_FIRST_TOKEN_MS = 900;
