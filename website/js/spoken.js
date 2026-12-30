import { lang, say, onLang } from "./lang.js";
import { SAY, sayRules } from "./i18n-say.js";

const $ = (id) => document.getElementById(id);
const box = $("sentence"), steps = $("steps"), doubt = $("doubt"), line = $("spoken-line"), tries = $("tries");

const FILES = {
  "holiday.jpg": [["1600 wide, webp, under 300 KB", "rộng 1600, webp, dưới 300 KB"], ["remove the location, then zip", "xoá vị trí rồi nén zip"], ["cut out the background, make it a png", "xoá nền, sang png"]],
  "talk.mp4": [["skip the first 10 seconds, 720p, under 10 MB", "bỏ 10 giây đầu, 720p, dưới 10 MB"], ["just the sound, as mp3", "tách tiếng ra mp3"], ["twice as fast, without sound", "nhanh gấp đôi, tắt tiếng"]],
  "contract.pdf": [["keep pages 1-3, then set a password", "giữ trang 1-3 rồi đặt mật khẩu"], ["get it under 2 MB", "nén dưới 2 MB"], ["drop the last page, add page numbers", "bỏ trang cuối, đánh số trang"]],
};
let file = "holiday.jpg", typed = false, reader = null, starting = null;

const words = (s) => {
  if (lang() !== "vi") return s;
  if (SAY[s]) return SAY[s];
  for (const [pattern, to] of sayRules(words)) if (pattern.test(s)) return s.replace(pattern, to);
  return s;
};

function start() {
  starting ??= WebAssembly.instantiateStreaming(fetch("js/say.wasm")).then(({ instance }) => { reader = instance.exports; show(); }).catch(() => { $("spoken-try").hidden = true; });
}

function plan(text) {
  const asked = new TextEncoder().encode(`${file}\n${text}`);
  const room = reader.room(asked.length);
  new Uint8Array(reader.memory.buffer, room, asked.length).set(asked);
  const length = reader.plan(), answer = reader.answer();
  return JSON.parse(new TextDecoder().decode(new Uint8Array(reader.memory.buffer, answer, length)));
}

function show() {
  const text = box.value.trim();
  line.textContent = `rotae do "${text.replaceAll('"', "'")}" ${file}`;
  if (!reader) return;
  const p = text ? plan(text) : { steps: [], unknown: [], problems: [] };
  steps.replaceChildren(...p.steps.map((s) => Object.assign(document.createElement("li"), { textContent: words(s.label) })));
  const said = p.unknown.map((w) => `${words("Not understood:")} “${w}”`).concat(p.problems.map(words));
  doubt.textContent = said.length || p.steps.length || !text ? said.join(". ") : say("No job found in these words yet.", "Chưa thấy việc nào trong câu này.");
}

function choose(name) {
  file = name;
  for (const b of $("spoken-files").children) b.setAttribute("aria-pressed", String(b.textContent === name));
  if (!typed) box.value = FILES[file][0][lang() === "vi" ? 1 : 0];
  tries.replaceChildren(...FILES[file].map((pair) => {
    const b = Object.assign(document.createElement("button"), { type: "button", textContent: pair[lang() === "vi" ? 1 : 0] });
    b.addEventListener("click", () => { typed = false; box.value = b.textContent; start(); show(); });
    return b;
  }));
  show();
}

for (const b of $("spoken-files").children) b.addEventListener("click", () => { typed = false; choose(b.textContent); });
box.addEventListener("input", () => { typed = true; start(); show(); });
box.addEventListener("keydown", (e) => { if (e.key === "Enter") e.preventDefault(); });
onLang(() => choose(file));
new IntersectionObserver((seen, watch) => { if (seen.some((s) => s.isIntersecting)) { watch.disconnect(); start(); } }, { rootMargin: "600px" }).observe($("spoken"));
