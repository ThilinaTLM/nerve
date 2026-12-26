import type {
  Credential,
  CredentialStore,
  ModelsStore,
  ModelsStoreEntry,
} from "@earendil-works/pi-ai";
import type { Peer } from "./rpc.js";

/**
 * pi's credential store over the wire. Only the auth registry uses it. The
 * server holds a per-provider lease from `cred.lock` until `cred.commit`, so a
 * refresh reads and writes without another writer in between.
 */
export class BridgeCredentialStore implements CredentialStore {
  #active = new Set<Promise<unknown>>();

  constructor(private readonly peer: () => Peer) {}

  async read(providerId: string): Promise<Credential | undefined> {
    const result = (await this.peer().request("cred.read", {
      provider: providerId,
    })) as { credential: Credential | null };
    return result.credential ?? undefined;
  }

  async list() {
    const items = (await this.peer().request("cred.list", {})) as {
      provider: string;
      type: Credential["type"];
    }[];
    return items.map(({ provider, type }) => ({ providerId: provider, type }));
  }

  modify(
    providerId: string,
    fn: (current: Credential | undefined) => Promise<Credential | undefined>,
    options?: { signal?: AbortSignal },
  ): Promise<Credential | undefined> {
    return this.#track(this.#modify(providerId, fn, options?.signal));
  }

  async delete(providerId: string): Promise<void> {
    await this.#track(
      this.peer().request("cred.delete", { provider: providerId }),
    );
  }

  /** Resolves when no write or refresh is running. */
  async idle(): Promise<void> {
    while (this.#active.size > 0) await Promise.allSettled(this.#active);
  }

  #track<T>(operation: Promise<T>): Promise<T> {
    this.#active.add(operation);
    const done = () => this.#active.delete(operation);
    void operation.then(done, done);
    return operation;
  }

  async #modify(
    providerId: string,
    fn: (current: Credential | undefined) => Promise<Credential | undefined>,
    signal?: AbortSignal,
  ): Promise<Credential | undefined> {
    signal?.throwIfAborted();
    const locked = (await this.peer().request(
      "cred.lock",
      { provider: providerId },
      signal,
    )) as { lease: string; credential: Credential | null };
    const current = locked.credential ?? undefined;
    const commit = async (credential: Credential | null) => {
      const result = (await this.peer().request("cred.commit", {
        lease: locked.lease,
        credential,
      })) as { credential: Credential | null };
      return result.credential ?? undefined;
    };
    let next: Credential | undefined;
    try {
      // The lease can arrive after the caller gave up.
      signal?.throwIfAborted();
      next = await fn(current);
    } catch (error) {
      await commit(null);
      throw error;
    }
    return commit(next && next !== current ? next : null);
  }
}

/** pi's dynamic catalog cache; the server owns the file. */
export class BridgeModelsStore implements ModelsStore {
  constructor(private readonly peer: () => Peer) {}

  async read(providerId: string): Promise<ModelsStoreEntry | undefined> {
    const result = (await this.peer().request("models.read", {
      provider: providerId,
    })) as { entry?: ModelsStoreEntry | null };
    return result.entry ?? undefined;
  }

  async write(providerId: string, entry: ModelsStoreEntry): Promise<void> {
    await this.peer().request("models.write", { provider: providerId, entry });
  }

  async delete(providerId: string): Promise<void> {
    await this.peer().request("models.delete", { provider: providerId });
  }
}
