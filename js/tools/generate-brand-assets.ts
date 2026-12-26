import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import sharp from "sharp";

// Brand assets from the SVG sources in `assets/brand`: the window icon of the
// native client, the browser client's install icons and the website's favicons.
//   pnpm --filter @nervekit/tools-js exec tsx generate-brand-assets.ts
const repoRoot = join(dirname(fileURLToPath(import.meta.url)), "../..");
const brandDir = join(repoRoot, "assets", "brand");
/** The window icon the native client compiles in. */
const appIconFile = join(repoRoot, "assets", "app-icon", "256x256.png");
/** What installing the browser client needs. */
const webIconsDir = join(repoRoot, "assets", "web-icons");
const websiteDir = join(repoRoot, "website", "public");

const appIconSvg = await readFile(join(brandDir, "nerve-app-icon.svg"));
const fullMarkSvg = await readFile(join(brandDir, "nerve-mark.svg"), "utf8");
await writePng(appIconSvg, appIconFile, 256);
await generateBrowserAssets();

async function generateBrowserAssets() {
  const faviconSvg = Buffer.from(themeAwareFavicon(fullMarkSvg));
  const favicon32 = await renderPng(
    Buffer.from(setMarkColor(fullMarkSvg, "#0c0a09")),
    32,
  );
  const appleTouchIcon = await renderPng(appIconSvg, 180, true);

  await Promise.all([
    writeFile(join(websiteDir, "favicon.svg"), faviconSvg),
    writeFile(join(websiteDir, "favicon-32.png"), favicon32),
    writeFile(join(websiteDir, "apple-touch-icon.png"), appleTouchIcon),
    writeFile(join(webIconsDir, "apple-touch-icon.png"), appleTouchIcon),
  ]);
  await Promise.all([
    writePng(appIconSvg, join(webIconsDir, "pwa-192x192.png"), 192),
    writePng(appIconSvg, join(webIconsDir, "pwa-512x512.png"), 512),
    writePng(
      appIconSvg,
      join(webIconsDir, "pwa-maskable-512x512.png"),
      512,
      true,
    ),
  ]);
}

function setMarkColor(svg: string, color: string) {
  return svg.replaceAll("currentColor", color);
}

function themeAwareFavicon(svg: string) {
  return svg.replace(
    /(<svg[^>]*>)/,
    `$1
  <style>
    :root { color: #0c0a09; }
    @media (prefers-color-scheme: dark) {
      :root { color: #fbfaf9; }
    }
  </style>`,
  );
}

async function writePng(
  source: Buffer,
  destination: string,
  size: number,
  flatten = false,
) {
  await mkdir(dirname(destination), { recursive: true });
  await render(source, size, flatten).toFile(destination);
}

async function renderPng(source: Buffer, size: number, flatten = false) {
  return render(source, size, flatten).toBuffer();
}

function render(source: Buffer, size: number, flatten: boolean) {
  let pipeline = sharp(source).resize(size, size, { fit: "contain" });
  if (flatten) pipeline = pipeline.flatten({ background: "#0c0a09" });
  return pipeline.png({ compressionLevel: 9 });
}
