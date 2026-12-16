// End-to-end translation matrix for every language in the app menu.
// Run: node scripts/check-translations.mjs
// Reads src-tauri/tests/data/languages.json and asks the public Google
// endpoint (same one the app uses) to translate each language into Russian,
// Russian into every language, every language into English, plus cross pairs.
// Prints every translation and fails when a reply is empty, unchanged or
// written in the wrong script.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const data = JSON.parse(
  fs.readFileSync(path.join(root, "src-tauri/tests/data/languages.json"), "utf8")
);
const byCode = Object.fromEntries(data.map((item) => [item.code, item]));

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function translate(text, source, target) {
  const url =
    "https://translate.googleapis.com/translate_a/single?client=gtx" +
    `&sl=${encodeURIComponent(source)}&tl=${encodeURIComponent(target)}&dt=t` +
    `&q=${encodeURIComponent(text)}`;
  for (let attempt = 0; attempt < 3; attempt++) {
    const res = await fetch(url, {
      headers: { "User-Agent": "Mozilla/5.0 ScreenGlass translation check" },
    });
    if (res.status === 429) {
      await wait(1200 * (attempt + 1));
      continue;
    }
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const json = await res.json();
    const out = (json[0] || []).map((part) => (part ? part[0] : "")).join("");
    return { text: out, detected: json[2] || source };
  }
  throw new Error("rate limited");
}

function scriptOf(text) {
  let latin = 0;
  let cyrillic = 0;
  let han = 0;
  let kana = 0;
  let hangul = 0;
  for (const ch of text) {
    const c = ch.codePointAt(0);
    if (/[A-Za-zÀ-ɏ]/.test(ch)) latin++;
    else if (c >= 0x0400 && c <= 0x052f) cyrillic++;
    else if (c >= 0x3040 && c <= 0x30ff) kana++;
    else if ((c >= 0x3400 && c <= 0x9fff) || (c >= 0xf900 && c <= 0xfaff)) han++;
    else if ((c >= 0xac00 && c <= 0xd7af) || (c >= 0x1100 && c <= 0x11ff)) hangul++;
  }
  const total = latin + cyrillic + han + kana + hangul;
  if (!total) return "other";
  if (kana > 0 && kana >= han) return "japanese";
  if (hangul > 0 && hangul >= han) return "korean";
  const ranked = [
    ["latin", latin],
    ["cyrillic", cyrillic],
    ["han", han],
  ].sort((a, b) => b[1] - a[1]);
  return ranked[0][0];
}

function expectedScript(code) {
  if (code === "ru" || code === "uk") return "cyrillic";
  if (code === "zh-CN" || code === "ja") return code === "ja" ? "japanese" : "han";
  if (code === "ko") return "korean";
  return "latin";
}

function scriptMatches(code, text) {
  const actual = scriptOf(text);
  const wanted = expectedScript(code);
  if (wanted === "han") return actual === "han" || actual === "japanese";
  return actual === wanted;
}

const sections = [];
let current = [];
let failures = 0;

function section(title) {
  if (current.length) sections.push(current);
  current = [`## ${title}`, ""];
}

async function check(label, text, source, target, original) {
  try {
    const result = await translate(text, source, target);
    const out = result.text.trim();
    let ok = out.length > 0;
    let reason = "";
    if (!ok) reason = "empty reply";
    else if (target !== source && out === original.trim()) {
      ok = false;
      reason = "text was not translated";
    } else if (!scriptMatches(target, out)) {
      ok = false;
      reason = `wrong script (${scriptOf(out)})`;
    }
    if (!ok) failures++;
    current.push(`### ${ok ? "PASS" : "FAIL"} · ${label}`);
    current.push("");
    current.push("```");
    current.push(out);
    current.push("```");
    if (reason) current.push(`_${reason}_`);
    current.push("");
  } catch (error) {
    failures++;
    current.push(`### FAIL · ${label}`);
    current.push("");
    current.push(`\`${error.message}\``);
    current.push("");
  }
  await wait(180);
}

// 1. Every menu language into Russian.
section("Every menu language → Russian");
for (const item of data) {
  await check(`${item.code} (${item.name}) → ru`, item.text, item.code, "ru", item.text);
}

// 2. Russian into every menu language.
section("Russian → every menu language");
for (const item of data) {
  if (item.code === "ru") continue;
  await check(`ru → ${item.code} (${item.name})`, byCode.ru.text, "ru", item.code, byCode.ru.text);
}

// 3. Every menu language into English.
section("Every menu language → English");
for (const item of data) {
  if (item.code === "en") continue;
  await check(`${item.code} (${item.name}) → en`, item.text, item.code, "en", item.text);
}

// 4. Cross-language pairs without English or Russian.
section("Cross-language pairs");
const crosses = [
  ["de", "fr"],
  ["fr", "es"],
  ["es", "it"],
  ["it", "pt"],
  ["pt", "pl"],
  ["pl", "tr"],
  ["tr", "de"],
  ["zh-CN", "ja"],
  ["ja", "ko"],
  ["ko", "zh-CN"],
  ["uk", "pl"],
  ["de", "tr"],
];
for (const [source, target] of crosses) {
  await check(
    `${source} (${byCode[source].name}) → ${target} (${byCode[target].name})`,
    byCode[source].text,
    source,
    target,
    byCode[source].text
  );
}
sections.push(current);

const total = sections.reduce(
  (sum, block) => sum + block.filter((line) => /^### (PASS|FAIL) /.test(line)).length,
  0
);
const report = [
  "# ScreenGlass translation matrix",
  "",
  `Languages in the menu: ${data.map((item) => `${item.code} (${item.name})`).join(", ")}.`,
  "",
  `Result: **${total - failures}/${total} passed**.`,
  "",
  ...sections.flat(),
].join("\n");

const outFile = path.join(root, "qa", "translation-test-report.md");
fs.mkdirSync(path.dirname(outFile), { recursive: true });
fs.writeFileSync(outFile, report, "utf8");

console.log(report);
process.exit(failures ? 1 : 0);
