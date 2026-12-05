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

void test("a near miss within the allowed distance is replaced", () => {
  assert.equal(
    correctVocabulary("Use kubernetis here.", ["Kubernetes"]),
    "Use Kubernetes here.",
  );
});

void test("the allowed distance scales with the term's length", () => {
  // Short terms need an exact match; a long term tolerates two edits.
  assert.equal(correctVocabulary("the mat is wet", ["Matt"]), "the mat is wet");
  assert.equal(
    correctVocabulary("an anthropeck model", ["Anthropic"]),
    "an anthropeck model",
  );
  assert.equal(
    correctVocabulary("an anthropik model", ["Anthropic"]),
    "an Anthropic model",
  );
  assert.equal(
    correctVocabulary("with kubernets", ["Kubernetes"]),
    "with Kubernetes",
  );
  assert.equal(
    correctVocabulary("with kubernetties", ["Kubernetes"]),
    "with Kubernetes",
  );
});

void test("a near miss must keep its first letter", () => {
  assert.equal(
    correctVocabulary("a lubernetes", ["Kubernetes"]),
    "a lubernetes",
  );
});

void test("two different terms equally close: no change", () => {
  assert.equal(
    correctVocabulary("meet Jonas today", ["Jonah", "Jonan"]),
    "meet Jonas today",
  );
});

void test("a closer term wins over a farther one", () => {
  assert.equal(
    correctVocabulary("meet Jonah today", ["Jonan", "Jonah"]),
    "meet Jonah today",
  );
  assert.equal(
    correctVocabulary("meet jonahh today", ["Jonan", "Jonah"]),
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
    correctVocabulary("nerve kit uses kubernets", ["NerveKit", "Kubernetes"]),
    "NerveKit uses Kubernetes",
  );
});

void test("terms shorter than three letters are ignored", () => {
  assert.equal(correctVocabulary("go to ai", ["AI", "Go"]), "go to ai");
});
