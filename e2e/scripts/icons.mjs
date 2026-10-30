// Draws the app icon: the wordmark's lowercase "e" (Encode Sans at 750, 80% width) in ink on
// paper, centred by its outline and well inside the maskable safe zone (a centred circle of
// 80%), so one drawing serves as both the plain and the maskable icon. Writes crates/web/icons.
// Run from e2e/:
//
//   nix develop .. -c node scripts/icons.mjs
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { chromium } from "playwright";

const icons = new URL("../../crates/web/icons/", import.meta.url);
const font = readFileSync(new URL("../fonts/encode-sans-latin.woff2", icons)).toString("base64");
// each icon's size, and the glyph's height as a share of it: the favicon is never masked, so its
// glyph can fill it
const sizes = {
  "icon-512.png": [512, 0.46],
  "icon-192.png": [192, 0.46],
  "apple-touch-icon.png": [180, 0.46],
  "icon-32.png": [32, 0.72],
};
// the size the glyph is measured at
const PROBE = 1000;

const browser = await chromium.launch();
const page = await browser.newPage();
await page.setContent(`<!doctype html><style>
  @font-face { font-family: "Encode Sans"; font-weight: 300 800; font-stretch: 75% 125%; src: url(data:font/woff2;base64,${font}) format("woff2"); }
  html, body { margin: 0; background: #fbfbf8; overflow: hidden; }
  span { position: absolute; left: 0; top: 0; font: 750 ${PROBE}px/1 "Encode Sans"; font-stretch: 80%; color: #17181b; }
  </style><span>e</span>`);
await page.evaluate(() => document.fonts.ready);

// where the ink is, in font sizes from the span's corner
await page.setViewportSize({ width: PROBE, height: PROBE });
const shot = (await page.screenshot()).toString("base64");
const box = await page.evaluate(async (png) => {
  const image = new Image();
  image.src = `data:image/png;base64,${png}`;
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.width = image.width;
  canvas.height = image.height;
  const ctx = canvas.getContext("2d");
  ctx.drawImage(image, 0, 0);
  const { data, width, height } = ctx.getImageData(0, 0, image.width, image.height);
  let [left, top, right, bottom] = [width, height, 0, 0];
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (data[(y * width + x) * 4] < 128) {
        left = Math.min(left, x);
        right = Math.max(right, x + 1);
        top = Math.min(top, y);
        bottom = Math.max(bottom, y + 1);
      }
    }
  }
  return { left: left / width, top: top / height, width: (right - left) / width, height: (bottom - top) / height };
}, shot);

for (const [name, [size, height]] of Object.entries(sizes)) {
  await page.setViewportSize({ width: size, height: size });
  const px = (size * height) / box.height;
  await page.evaluate(({ px, left, top }) => {
    const span = document.querySelector("span");
    span.style.fontSize = `${px}px`;
    span.style.left = `${left}px`;
    span.style.top = `${top}px`;
  }, {
    px,
    left: (size - box.width * px) / 2 - box.left * px,
    top: (size - box.height * px) / 2 - box.top * px,
  });
  await page.screenshot({ path: fileURLToPath(new URL(name, icons)) });
}
await browser.close();
