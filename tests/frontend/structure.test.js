// Static structure checks for the shared frontend.
// They run in plain Node (no browser) and guard the contracts between the
// HTML documents and the JavaScript that drives them.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "..", "..");
const read = (name) => fs.readFileSync(path.join(root, name), "utf8");

const pages = [
  { html: "src/index.html", js: "src/panel.js" },
  { html: "src/overlay.html", js: "src/overlay.js" },
];

function domIds(html) {
  const ids = new Set();
  for (const match of html.matchAll(/id="([^"]+)"/g)) ids.add(match[1]);
  return ids;
}

function referencedIds(js) {
  const ids = new Set();
  for (const match of js.matchAll(/\$\("([^"]+)"\)/g)) ids.add(match[1]);
  for (const match of js.matchAll(/getElementById\("([^"]+)"\)/g)) ids.add(match[1]);
  return ids;
}

for (const page of pages) {
  test(`${page.html}: every element accessed by ${path.basename(page.js)} exists`, () => {
    const ids = domIds(read(page.html));
    const missing = [...referencedIds(read(page.js))].filter((id) => !ids.has(id));
    assert.deepEqual(missing, [], `missing ids: ${missing.join(", ")}`);
  });

  test(`${page.html}: declares a strict CSP and loads local assets only`, () => {
    const html = read(page.html);
    assert.match(html, /Content-Security-Policy/);
    assert.doesNotMatch(html, /(?:src|href)="https?:\/\//);
  });

  test(`${page.html}: has no replacement characters`, () => {
    assert.ok(!read(page.html).includes("\uFFFD"));
  });
}

test("vendored fonts are present for Cyrillic and Latin", () => {
  const css = read("src/assets/fonts/fonts.css");
  assert.match(css, /pixelify-sans-cyrillic\.woff2/);
  assert.match(css, /pixelify-sans-latin\.woff2/);
  assert.ok(fs.existsSync(path.join(root, "src/assets/fonts/pixelify-sans-cyrillic.woff2")));
});

test("language list uses native autonyms", () => {
  const js = read("src/panel.js");
  for (const label of ["English", "Русский", "Українська", "Deutsch", "中文", "日本語"]) {
    assert.ok(js.includes(label), `missing language label ${label}`);
  }
});

test("translation cover keeps the side panel intact", () => {
  const js = read("src/overlay.js");
  assert.match(js, /function buildCover/);
  assert.match(js, /side-panel/);
  assert.match(js, /btn-cover/);
});

test("tauri configuration keeps identical command surface", () => {
  const config = JSON.parse(read("src-tauri/tauri.conf.json"));
  assert.equal(config.identifier, "com.screenglass.app");
  assert.equal(config.productName, "ScreenGlass");
  const labels = config.app.windows.map((w) => w.label).sort();
  assert.deepEqual(labels, ["overlay", "panel"]);
  for (const window of config.app.windows) {
    assert.equal(window.transparent, true);
    assert.equal(window.decorations, false);
  }
});
