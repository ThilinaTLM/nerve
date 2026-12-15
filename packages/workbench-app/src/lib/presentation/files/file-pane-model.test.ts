import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import { resolveFilePaneModel } from "./file-pane-model";

function view(path: string, line?: number) {
  return {
    path,
    line,
    loading: false,
    content: {
      path,
      relativePath: path,
      name: path.split("/").at(-1) ?? path,
      size: 10,
      type: "text" as const,
      text: "content",
    },
  };
}

describe("resolveFilePaneModel", () => {
  it("defaults renderable text files to preview", () => {
    const markdown = resolveFilePaneModel(view("README.md"));
    assert.equal(markdown.renderKind, "markdown");
    assert.equal(markdown.displayMode, "rendered");

    const mermaid = resolveFilePaneModel(view("architecture.mmd"));
    assert.equal(mermaid.renderKind, "mermaid");
    assert.equal(mermaid.displayMode, "rendered");
  });

  it("defaults HTML to code while preserving explicit preview and targeted lines", () => {
    for (const path of ["mock.html", "MOCK.HTM"]) {
      const html = resolveFilePaneModel(view(path));
      assert.equal(html.renderKind, "html");
      assert.equal(html.displayMode, "raw");
      assert.equal(
        resolveFilePaneModel({ ...view(path), displayMode: "rendered" })
          .displayMode,
        "rendered",
      );
      assert.equal(resolveFilePaneModel(view(path, 4)).displayMode, "raw");
      assert.equal(
        resolveFilePaneModel({ ...view(path, 4), displayMode: "rendered" })
          .displayMode,
        "rendered",
      );
    }
  });

  it("resolves Markdown links from the loaded file directory", () => {
    assert.equal(
      resolveFilePaneModel(view("/repo/docs/guide.md")).linkBasePath,
      "/repo/docs",
    );
    assert.equal(
      resolveFilePaneModel(view("C:\\repo\\docs\\guide.md")).linkBasePath,
      "C:\\repo\\docs",
    );
  });

  it("keeps ordinary and line-targeted files in code view", () => {
    const text = resolveFilePaneModel(view("notes.txt"));
    assert.equal(text.renderKind, undefined);
    assert.equal(text.displayMode, "raw");

    const targeted = resolveFilePaneModel(view("architecture.mermaid", 4));
    assert.equal(targeted.renderKind, "mermaid");
    assert.equal(targeted.displayMode, "raw");
  });

  it("honors an explicit display mode", () => {
    assert.equal(
      resolveFilePaneModel({ ...view("README.md"), displayMode: "raw" })
        .displayMode,
      "raw",
    );
  });

  it("streams video and audio from the media URL, versioned by mtime", () => {
    const media = (type: "video" | "audio", path: string) => ({
      path,
      loading: false,
      content: {
        path: `/repo/${path}`,
        relativePath: path,
        name: path,
        size: 1024,
        mtimeMs: 42,
        type,
      },
    });
    const mediaUrl = (path: string, mtimeMs?: number) =>
      `media:${path}@${mtimeMs}`;

    const video = resolveFilePaneModel(media("video", "clip.mp4"), {
      mediaUrl,
    });
    assert.equal(video.mediaKind, "video");
    assert.equal(video.mediaSrc, "media:/repo/clip.mp4@42");
    assert.equal(video.imageSrc, undefined);

    const audio = resolveFilePaneModel(media("audio", "voice.mp3"), {
      mediaUrl,
    });
    assert.equal(audio.mediaKind, "audio");
    assert.equal(audio.mediaSrc, "media:/repo/voice.mp3@42");

    assert.equal(
      resolveFilePaneModel(view("notes.txt"), { mediaUrl }).mediaSrc,
      undefined,
    );
    assert.equal(
      resolveFilePaneModel(media("video", "clip.mp4")).mediaSrc,
      undefined,
    );
  });
});
