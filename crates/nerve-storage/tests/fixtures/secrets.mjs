// Writes the Node side of the secret format fixtures, or reads files that Rust wrote.
// `node secrets.mjs write <dir>` / `node secrets.mjs read <dir>`
import { createCipheriv, createDecipheriv } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [command, directory] = process.argv.slice(2);
const file = (name) => join(directory, name);
const key = () =>
  Buffer.from(readFileSync(file("master.key"), "utf8").trim(), "base64");
const values = { b: "two", "A:ü": "\u2028\ud83d\ude00", "10": "" };

function encrypt(iv, aad, plaintext) {
  const cipher = createCipheriv("aes-256-gcm", key(), iv);
  if (aad) cipher.setAAD(Buffer.from(aad, "utf8"));
  const data = Buffer.concat([cipher.update(plaintext, "utf8"), cipher.final()]);
  return { iv, tag: cipher.getAuthTag(), data };
}

function decrypt(iv, aad, tag, data) {
  const decipher = createDecipheriv("aes-256-gcm", key(), iv);
  if (aad) decipher.setAAD(Buffer.from(aad, "utf8"));
  decipher.setAuthTag(tag);
  return Buffer.concat([decipher.update(data), decipher.final()]).toString();
}

if (command === "write") {
  writeFileSync(file("master.key"), Buffer.alloc(32, 7).toString("base64"));
  const store = encrypt(Buffer.alloc(12, 1), null, JSON.stringify(values));
  const envelope = {
    version: 1,
    algorithm: "A256GCM",
    iv: store.iv.toString("base64"),
    tag: store.tag.toString("base64"),
    data: store.data.toString("base64"),
  };
  writeFileSync(file("credentials.enc"), `${JSON.stringify(envelope, null, 2)}\n`);
  // The account vault's blob: version | iv | tag | ciphertext, account id as data.
  const blob = encrypt(Buffer.alloc(12, 2), "account_1", '{"v":1,"secrets":{}}');
  writeFileSync(
    file("account.blob"),
    Buffer.concat([Buffer.from([1]), blob.iv, blob.tag, blob.data]),
  );
} else {
  const envelope = JSON.parse(readFileSync(file("credentials.enc"), "utf8"));
  const bytes = (name) => Buffer.from(envelope[name], "base64");
  const blob = readFileSync(file("account.blob"));
  process.stdout.write(
    JSON.stringify({
      store: JSON.parse(
        decrypt(bytes("iv"), null, bytes("tag"), bytes("data")),
      ),
      account: decrypt(
        blob.subarray(1, 13),
        "account_1",
        blob.subarray(13, 29),
        blob.subarray(29),
      ),
    }),
  );
}
