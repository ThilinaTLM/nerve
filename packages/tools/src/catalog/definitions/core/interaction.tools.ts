import { Type, type Static } from "typebox";
import {
  USER_INPUT_MAX_OPTIONS as MAX_OPTIONS,
  USER_INPUT_MAX_QUESTIONS as MAX_QUESTIONS,
} from "@nervekit/contracts/core";
import type { ToolDefinition } from "../../contracts.js";

const askUserParameters = Type.Object(
  {
    questions: Type.Array(
      Type.Object(
        {
          id: Type.Optional(
            Type.String({
              minLength: 1,
              maxLength: 40,
              pattern: "^[a-z0-9_-]+$",
            }),
          ),
          question: Type.String({
            description: "The decision to make, in one or two sentences.",
          }),
          context: Type.Optional(
            Type.String({
              description:
                "What the user needs to decide: findings, the plan, affected items, trade-offs. Markdown; use a list for several items.",
            }),
          ),
          recommendation: Type.Optional(
            Type.String({
              description:
                "One line: what you recommend and why. With options, also mark that option `recommended`.",
            }),
          ),
          options: Type.Optional(
            Type.Array(
              Type.Object(
                {
                  label: Type.String({
                    minLength: 1,
                    maxLength: 200,
                  }),
                  description: Type.Optional(
                    Type.String({
                      description:
                        "A few words on what this choice means or costs.",
                    }),
                  ),
                  recommended: Type.Optional(
                    Type.Boolean({
                      description:
                        "Marks the option you recommend. Set it on at most one option per question.",
                    }),
                  ),
                },
                { additionalProperties: false },
              ),
              {
                maxItems: MAX_OPTIONS,
                description:
                  "Offer when the choices are clear; the user can always write free text instead.",
              },
            ),
          ),
        },
        { additionalProperties: false },
      ),
      { minItems: 1, maxItems: MAX_QUESTIONS },
    ),
  },
  { additionalProperties: false },
);

/** Replaces the generic schema text when a call goes over the question or option cap. */
function describeAskUserArgumentErrors(args: unknown): string | undefined {
  if (typeof args !== "object" || args === null) return undefined;
  const questions = (args as { questions?: unknown }).questions;
  if (!Array.isArray(questions)) return undefined;
  if (questions.length > MAX_QUESTIONS)
    return `Too many questions: ${questions.length} given, limit ${MAX_QUESTIONS} per call. Nothing was shown to the user. Split them across several calls, most important first, and keep every question.`;
  for (const [index, question] of questions.entries()) {
    const options = (question as { options?: unknown } | null)?.options;
    if (Array.isArray(options) && options.length > MAX_OPTIONS)
      return `Question ${index + 1} has ${options.length} options, limit ${MAX_OPTIONS}. Nothing was shown to the user. Merge similar options; the user can write free text for anything unlisted.`;
  }
  return undefined;
}

/** Legacy single-question form `{question, ...}` becomes `{questions: [{id: "answer", ...}]}`. */
function normalizeAskUserArguments(
  args: unknown,
): Static<typeof askUserParameters> {
  if (typeof args === "object" && args !== null && !Array.isArray(args)) {
    const request = args as Record<string, unknown>;
    if (!("questions" in request) && typeof request.question === "string")
      return { questions: [{ ...request, id: "answer" }] } as Static<
        typeof askUserParameters
      >;
  }
  return args as Static<typeof askUserParameters>;
}

export const interactionToolDefinitions = [
  {
    name: "ask_user",
    group: "input",
    baseRisk: "interaction",
    traits: ["suspending"],
    executionKind: "host",
    label: "Ask User",
    description:
      "Get answers from the user. Use it whenever you want one, whether you are stuck mid-task or finishing with open questions or decisions for them: choosing from options is faster for them than answering prose. When finishing, write your report, then ask here as your last step; the questions wait, so this also fits when the user will review later. Decide what you can yourself and say in your reply what you chose; remarks and offers that need no answer stay there too. Send all your questions in one call, most important first, and ask again only about what the answers newly raise, because round after round tires the user. Users can pick an option, write free text, or both, and attach images (returned as paths).",
    parameters: askUserParameters,
    normalizeArguments: normalizeAskUserArguments,
    describeArgumentErrors: describeAskUserArgumentErrors,
    executionMode: "sequential",
  },
] satisfies ToolDefinition[];
