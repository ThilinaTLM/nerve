import {
  createProvider,
  type OAuthCredential,
  type Provider,
} from "@earendil-works/pi-ai";
import { openAICompletionsApi } from "@earendil-works/pi-ai/api/openai-completions.lazy";

export const TEST_OAUTH_PROVIDER = "nerve-test-oauth";

/**
 * A sign-in against a fake server, for tests only: pi's own OAuth flows have
 * fixed endpoints. `NERVE_TEST_OAUTH_URL` is the fake server.
 */
export function testOAuthProvider(): Provider {
  const base = () => process.env.NERVE_TEST_OAUTH_URL ?? "http://127.0.0.1:1";
  const exchange = async (
    body: Record<string, string>,
    signal?: AbortSignal,
  ): Promise<OAuthCredential> => {
    const response = await fetch(`${base()}/oauth/token`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
      signal,
    });
    if (!response.ok)
      throw new Error(`Token request failed: ${response.status}`);
    const token = (await response.json()) as {
      access_token: string;
      refresh_token: string;
      expires_in: number;
    };
    return {
      type: "oauth",
      access: token.access_token,
      refresh: token.refresh_token,
      expires: Date.now() + token.expires_in * 1000,
    };
  };
  return createProvider({
    id: TEST_OAUTH_PROVIDER,
    name: "Nerve Test OAuth",
    auth: {
      oauth: {
        name: "Nerve Test OAuth",
        async login(interaction, options) {
          interaction.notify({
            type: "auth_url",
            url: `${base()}/oauth/authorize?device=${await options?.getDeviceId?.()}`,
          });
          const code = await interaction.prompt({
            type: "manual_code",
            message: "Paste the code",
          });
          return exchange({ grant_type: "code", code }, interaction.signal);
        },
        refresh: (credential, signal) =>
          exchange(
            { grant_type: "refresh_token", refresh_token: credential.refresh },
            signal,
          ),
        toAuth: async (credential) => ({ apiKey: credential.access }),
      },
    },
    models: [],
    api: openAICompletionsApi(),
  });
}
