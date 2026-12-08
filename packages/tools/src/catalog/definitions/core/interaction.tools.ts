import { Type, type Static } from "typebox";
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
                  recommended: Type.Optional(Type.Boolean()),
                },
                { additionalProperties: false },
              ),
              {
                maxItems: 6,
              },
            ),
          ),
        },
        { additionalProperties: false },
      ),
      { minItems: 1, maxItems: 5 },
    ),
  },
  { additionalProperties: false },
);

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
      "Ask the user when progress depends on their decision. Batch related questions in one call. Keep `question` to the decision itself and put what the user needs to decide in `context`. Offer options for clear choices and mark at most one `recommended`. Users can pick an option, write free text, or both, and attach images (returned as paths).",
    parameters: askUserParameters,
    normalizeArguments: normalizeAskUserArguments,
    executionMode: "sequential",
  },
] satisfies ToolDefinition[];
