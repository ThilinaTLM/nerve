import assert from "node:assert/strict";
import { test } from "node:test";
import { correctVocabulary } from "./vocabulary-correction.js";

void test("no vocabulary, no change", () => {
  assert.equal(correctVocabulary("Open nerve kit.", []), "Open nerve kit.");
});

void test("split words become the joined term", () => {
  assert.equal(
    correctVocabulary("Ask nerve kit to build it.", ["NerveKit"]),
    "Ask NerveKit to build it.",
  );
});

void test("a joined word becomes the split term", () => {
  assert.equal(
    correctVocabulary("The nervekit docs.", ["Nerve Kit"]),
    "The Nerve Kit docs.",
  );
});

void test("punctuation and following words are kept around a replacement", () => {
  assert.equal(
    correctVocabulary("Is it nerve kit, or something else?", ["NerveKit"]),
    "Is it NerveKit, or something else?",
  );
});

void test("words split by punctuation are not joined", () => {
  assert.equal(
    correctVocabulary("It was nerve. Kit came later.", ["NerveKit"]),
    "It was nerve. Kit came later.",
  );
});

void test("a near miss across joined or split words is replaced", () => {
  assert.equal(
    correctVocabulary("use kuber netes here", ["Kubernetes"]),
    "use Kubernetes here",
  );
  assert.equal(
    correctVocabulary("the sub agent runs", ["Subagent"]),
    "the Subagent runs",
  );
  assert.equal(correctVocabulary("nerve kitt", ["NerveKit"]), "NerveKit");
});

void test("a single word needs an exact match after normalization", () => {
  assert.equal(
    correctVocabulary("a sub-agent runs", ["Subagent"]),
    "a Subagent runs",
  );
  assert.equal(
    correctVocabulary("Use kubernetis here.", ["Kubernetes"]),
    "Use kubernetis here.",
  );
});

void test("ordinary words close to a term are not rewritten", () => {
  assert.equal(
    correctVocabulary("I reach for it", ["React"]),
    "I reach for it",
  );
  assert.equal(
    correctVocabulary("it reacts fast", ["React"]),
    "it reacts fast",
  );
  assert.equal(correctVocabulary("my nerves", ["Nerve"]), "my nerves");
  assert.equal(correctVocabulary("two configs", ["Config"]), "two configs");
});

void test("the allowed distance across words scales with the term's length", () => {
  assert.equal(
    correctVocabulary("the ma t is wet", ["Matt"]),
    "the ma t is wet",
  );
  assert.equal(
    correctVocabulary("an anthro pick model", ["Anthropic"]),
    "an Anthropic model",
  );
  assert.equal(
    correctVocabulary("an anth rope model", ["Anthropic"]),
    "an anth rope model",
  );
});

void test("a near miss must keep its first letter", () => {
  assert.equal(
    correctVocabulary("a lu bernetes", ["Kubernetes"]),
    "a lu bernetes",
  );
});

void test("two different terms equally close: no change", () => {
  assert.equal(
    correctVocabulary("meet jo nas today", ["Jonah", "Jonan"]),
    "meet jo nas today",
  );
});

void test("a closer term wins over a farther one", () => {
  assert.equal(
    correctVocabulary("meet Jonah today", ["Jonan", "Jonah"]),
    "meet Jonah today",
  );
  assert.equal(
    correctVocabulary("meet jon ahh today", ["Jonan", "Jonah"]),
    "meet Jonah today",
  );
});

void test("a case-only difference on a single word is never rewritten", () => {
  assert.equal(
    correctVocabulary("the nerve is here", ["Nerve"]),
    "the nerve is here",
  );
  assert.equal(correctVocabulary("nervekit", ["NerveKit"]), "nervekit");
});

void test("a case-only difference across several words is rewritten", () => {
  assert.equal(correctVocabulary("nerve kit", ["NerveKit"]), "NerveKit");
});

void test("text that already matches the term is unchanged", () => {
  assert.equal(
    correctVocabulary("NerveKit and Nerve Kit", ["NerveKit", "Nerve Kit"]),
    "NerveKit and Nerve Kit",
  );
});

void test("terms with symbols match their spoken letters", () => {
  assert.equal(
    correctVocabulary("run node js now", ["Node.js"]),
    "run Node.js now",
  );
});

void test("several terms in one transcript", () => {
  assert.equal(
    correctVocabulary("nerve kit uses kuber netes", ["NerveKit", "Kubernetes"]),
    "NerveKit uses Kubernetes",
  );
});

void test("terms shorter than three letters are ignored", () => {
  assert.equal(correctVocabulary("go to ai", ["AI", "Go"]), "go to ai");
});
