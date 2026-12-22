import assert from "node:assert/strict";
import { removeTree } from "@nervekit/test-kit";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import type { CoreStorage } from "@nervekit/conversation-core";
import type { TrustedResource } from "@nervekit/contracts/core";
import { projectMigrationTrust } from "./project-migration-trust.js";
const digest = (bytes: Buffer) =>
  `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
for (const kind of ["permissions", "capabilities"] as const)
  void test(`only exact same-file trusted bytes carry over; changed bindings and reset cannot grant trust (${kind})`, async (t) => {
    const approvalDigest = digest;
    const root = await mkdtemp(join(tmpdir(), "migration-trust-"));
    t.after(() => removeTree(root));
    const path = join(root, "config.json");
    const target = path;
    const other = join(root, "other.json");
    const source = Buffer.from("old trusted bytes"),
      output = Buffer.from("new bytes");
    await writeFile(path, source);
    await writeFile(other, output);
    let record: TrustedResource | undefined = {
      id: "trust_one",
      kind,
      projectId: "proj_one",
      resourceKey: path,
      name: "config.json",
      grants: null,
      contentDigest: approvalDigest(source),
      status: "trusted",
      createdAt: "2026-10-30T00:00:00.000Z",
      updatedAt: "2026-10-30T00:00:00.000Z",
    };
    const storage = {
      transaction: (fn: () => void) => fn(),
      trustedResources: {
        find: (_kind: string, _projectId: string, query: string) =>
          record?.resourceKey === query ? { ...record } : null,
        update: (_id: string, patch: Partial<TrustedResource>) => {
          record = { ...record!, ...patch };
        },
        delete: () => {
          record = undefined;
        },
      },
    } as unknown as CoreStorage;
    const trust = projectMigrationTrust(() => storage, {
      permissions: kind,
    });
    const input = { type: "permissions", projectId: "proj_one", path, source };
    assert.equal(
      await trust.capture({ ...input, source: Buffer.from("edited") }),
      undefined,
    );
    const revoked = (await trust.capture(input))!;
    await revoked(other, output);
    assert.equal(record?.contentDigest, approvalDigest(source));
    record.status = "rejected";
    await writeFile(path, output);
    await revoked(target, output);
    assert.equal(record?.contentDigest, approvalDigest(source));
    assert.equal(await trust.capture(input), undefined);
    record.status = "trusted";
    await writeFile(path, source);
    const carry = (await trust.capture(input))!;
    await writeFile(target, "external edit");
    await carry(target, output);
    assert.equal(record?.resourceKey, path);
    await writeFile(target, output);
    await carry(target, await readFile(target));
    assert.equal(record?.resourceKey, target);
    assert.equal(record?.contentDigest, approvalDigest(output));
    await trust.revoke!({
      type: "permissions",
      projectId: "proj_one",
      paths: [path, target],
    });
    assert.equal(record, undefined);
  });

void test("a file created through Nerve is trusted unless the binding changed", async (t) => {
  const root = await mkdtemp(join(tmpdir(), "migration-trust-"));
  t.after(() => removeTree(root));
  const path = join(root, "extensions.json");
  const output = Buffer.from("created bytes");
  let record: TrustedResource | undefined;
  const storage = {
    transaction: (fn: () => void) => fn(),
    trustedResources: {
      find: () => (record ? { ...record } : null),
      insert: (value: TrustedResource) => {
        record = value;
      },
    },
  } as unknown as CoreStorage;
  const trust = projectMigrationTrust(() => storage, {
    extensions: "capabilities",
    "prompt-suggestion": "prompt_suggestion",
  });
  const input = { projectId: "proj_one", path, source: undefined };
  const create = (await trust.capture({ ...input, type: "extensions" }))!;
  await writeFile(path, output);
  await create(path, output);
  assert.equal(record?.status, "trusted");
  assert.equal(record?.contentDigest, digest(output));
  // A declined path stays declined when the file is created again.
  const existing = record;
  record = { ...existing, status: "rejected" };
  assert.equal(
    await trust.capture({ ...input, type: "extensions" }),
    undefined,
  );
  // A decision recorded while the write was in flight wins.
  record = undefined;
  const stale = (await trust.capture({ ...input, type: "extensions" }))!;
  record = { ...existing, status: "rejected" };
  await stale(path, output);
  assert.equal(record?.status, "rejected");
});
