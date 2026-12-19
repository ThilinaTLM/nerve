import assert from "node:assert/strict";
import test from "node:test";
import {
  describeToolArgumentErrors,
  normalizeToolArguments,
  requireToolDefinition,
} from "../../src/catalog/index.js";

const normalized = (name: string, args: unknown) => {
  const definition = requireToolDefinition(name);
  const value = normalizeToolArguments(definition, args);
  return { value, errors: describeToolArgumentErrors(definition, value) };
};

test("ask_user legacy single-question shape becomes questions[]", () => {
  const { value, errors } = normalized("ask_user", {
    question: "Which?",
    options: [{ label: "A" }],
  });
  assert.deepEqual(value, {
    questions: [
      { question: "Which?", options: [{ label: "A" }], id: "answer" },
    ],
  });
  assert.equal(errors, undefined);
  assert.deepEqual(
    normalizeToolArguments(requireToolDefinition("ask_user"), value),
    value,
  );
});

test("ask_user questions[] passes through unchanged", () => {
  const args = { questions: [{ question: "Which?" }] };
  assert.deepEqual(normalized("ask_user", args).value, args);
});

const askUserQuestion = (options?: number) => ({
  question: "Which?",
  ...(options === undefined
    ? {}
    : {
        options: Array.from({ length: options }, (_, i) => ({
          label: `o${i}`,
        })),
      }),
});

test("ask_user over the question cap says to split, not drop", () => {
  const questions = Array.from({ length: 23 }, () => askUserQuestion());
  assert.equal(
    normalized("ask_user", { questions }).errors,
    "Too many questions: 23 given, limit 20 per call. Nothing was shown to the user. Split them across several calls, most important first, and keep every question.",
  );
  assert.equal(
    normalized("ask_user", { questions: questions.slice(0, 20) }).errors,
    undefined,
  );
});

test("ask_user over the option cap names the question and says to merge", () => {
  const questions = [
    askUserQuestion(10),
    askUserQuestion(2),
    askUserQuestion(12),
  ];
  assert.equal(
    normalized("ask_user", { questions }).errors,
    "Question 3 has 12 options, limit 10. Nothing was shown to the user. Merge similar options; the user can write free text for anything unlisted.",
  );
});

test("ask_user other schema errors keep the generic text", () => {
  assert.equal(
    normalized("ask_user", { questions: [] }).errors,
    'ask_user: "questions": must not have fewer than 1 items.',
  );
});

test("normalization does not loosen the schema (nulls stay invalid)", () => {
  assert.ok(normalized("grep", { pattern: "x", path: null }).errors);
});

test("empty edit arguments report field-level errors", () => {
  assert.match(normalized("edit", {}).errors ?? "", /missing required "path"/);
});
