import assert from "node:assert/strict";
import { test } from "node:test";
import {
  mediaKind,
  mediaMimeType,
} from "../../src/domains/filesystem/media.js";

void test("media kinds follow the extension, case-insensitively", () => {
  assert.equal(mediaKind("clips/demo.MP4"), "video");
  assert.equal(mediaKind("/abs/rec.mkv"), "video");
  assert.equal(mediaKind("C:\\audio\\voice.wav"), "audio");
  assert.equal(mediaKind("song.mp3?v=12"), "audio");
  assert.equal(mediaKind("shot.png"), "image");
  assert.equal(mediaMimeType("rec.mkv"), "video/x-matroska");
});

void test("PDFs are served as media but have no player kind", () => {
  assert.equal(mediaMimeType("docs/Spec.PDF"), "application/pdf");
  assert.equal(mediaKind("docs/Spec.PDF"), undefined);
});

void test("non-media, extensionless and dotfiles are not media", () => {
  for (const path of [
    "notes.md",
    "movie.avi",
    "README",
    ".mp4",
    "dir.mp4/x",
    undefined,
  ])
    assert.equal(mediaKind(path), undefined, String(path));
});
