import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

globalThis.document = { documentElement: {}, body: { querySelectorAll: () => [] }, createTreeWalker: () => ({ nextNode: () => null }) };
globalThis.NodeFilter = { SHOW_TEXT: 4 };
globalThis.MutationObserver = class {
  observe() {}
};
Object.defineProperty(globalThis, 'navigator', { value: { language: 'en-US' }, configurable: true });

const { t, setLanguage } = await import('../../src/i18n.js');
const { fixFor } = await import('../../src/fixes.js');
const { describe, foundNote } = await import('../../src/boxes.js');
const { SAME_PICTURE, summaryOf, warningsOf, wordList, pageList } = await import('../../src/places.js');

const CLEAN = fileURLToPath(new URL('../../src-tauri/src/clean', import.meta.url));
const NEVER_SHOWN = ['cff.rs', 'fontcut.rs', 'fontall.rs', 'type1.rs', 'pixels.rs', 'ocr.rs', 'words.rs', 'rules.rs'];
const files = readdirSync(CLEAN, { recursive: true, withFileTypes: true }).filter((e) => e.isFile() && e.name.endsWith('.rs'));
const read = (e) => readFileSync(join(e.parentPath, e.name), 'utf8').replaceAll('\r\n', '\n');
const onlyTests = new Set(files.flatMap((e) => [...read(e).matchAll(/#\[cfg\(test\)\]\n(?:pub(?:\(\w+\))? )?mod (\w+);/g)].map((m) => m[1])));
const isTest = (e) => onlyTests.has(basename(e.name, '.rs')) || /[\\/]tests$/.test(e.parentPath);
const sources = files.filter((e) => !isTest(e) && !NEVER_SHOWN.includes(e.name)).map((e) => [e.name, read(e).split(/#\[cfg\(test\)\]\nmod \w+ \{/)[0]]);

const WINDOW_ONLY = /^(the search |this window |not a Clean action|expected one file)/;
const TEXT = String.raw`"((?:[^"\\]|\\.)*)"`;
const PLACES = [
  String.raw`(?:bail!|anyhow!)\(\s*${TEXT}`,
  String.raw`Err\(\s*${TEXT}`,
  String.raw`note\(\s*(?:&format!\(\s*)?${TEXT}`,
  String.raw`(?:const|static) \w+: &str =\s*${TEXT}`,
  String.raw`out\.push\(\s*(?:format!\(\s*)?${TEXT}`,
  String.raw`gone\.insert\(\s*${TEXT}`,
  String.raw`\(&self\.\w+, ${TEXT}`,
  String.raw`\bf\(\s*"\w+",\s*${TEXT}`,
];
const filled = (s) => s.replaceAll('\\"', '"').replace('{} (page(s) {}): {r}', 'Now a picture (page(s) 7): there is a box on it').replace(/\{(\w*)[^}]*\}/g, (_, name) => ({ reason: 'there is a box on it', what: 'the links are gone, because the page is a picture', LOOK_THERE: 'what you covered may still be seen here, so look at this page in the copy and cover it there too', why: 'the last look at the copy found a covered letter in it', names: 'Comments' })[name] || '7');
const sentences = sources.flatMap(([name, text]) => PLACES.flatMap((p) => [...text.matchAll(new RegExp(p, 'g'))].map((m) => [name, filled(m[1])]))).filter(([, s]) => /^[A-Za-z0-9].* /.test(s) && !/^7( 7)*$/.test(s));

test('every sentence with which Clean refuses, or tells what became of a copy, has a Vietnamese form', () => {
  assert.ok(sentences.length > 120, `only ${sentences.length} sentences were found`);
  setLanguage('vi');
  const missing = [...new Set(sentences.filter(([, s]) => t(s) === s).map(([name, s]) => `${name}: ${s}`))];
  setLanguage('en');
  assert.deepEqual(missing, []);
});

test('a refusal says in the notice that nothing was written and that the file is untouched', () => {
  const thrown = sources.flatMap(([, text]) => [...text.matchAll(new RegExp(PLACES[0], 'g'))].map((m) => filled(m[1])));
  const refusals = [...thrown, ...sentences.map(([, s]) => s).filter((s) => /(no copy was (made|written)|none was written|it was not kept)$/.test(s))].filter((s) => / .* /.test(s) && !WINDOW_ONLY.test(s));
  assert.ok(refusals.length > 60, `only ${refusals.length}`);
  assert.deepEqual(refusals.filter((s) => fixFor(s).action?.kind === 'report'), []);
  assert.equal(fixFor('the copy could not be checked, so none was written').why, 'Rotae did not make a copy, and your file was not changed.');
});

test('what the window says about other places has a Vietnamese form', () => {
  const group = (rects) => ({ word: 'x', again: false, places: [{ page: 1, rects }] });
  const base = { words: ['x'], groups: [], pages: 3, read: 3, more: false, unread: [], in_name: null };
  const said = [
    summaryOf(base),
    summaryOf({ ...base, words: [] }),
    summaryOf({ ...base, read: 2 }),
    summaryOf({ ...base, groups: [group([1])] }),
    summaryOf({ ...base, groups: [group([1, 2])] }),
    ...warningsOf({ ...base, read: 2, unread: [2, 3], in_name: 'x' }),
    ...warningsOf({ ...base, read: 2, more: true }),
    wordList(['a', 'b'], 1).more,
    wordList(['a', 'b', 'c'], 1).more,
    SAME_PICTURE,
  ];
  assert.equal(new Set(said).size, 12);
  setLanguage('vi');
  const missing = said.filter((s) => t(s) === s);
  setLanguage('en');
  assert.deepEqual(missing, []);
});

test('every name of an area, and what is said about it, has a Vietnamese form', () => {
  const rules = read(files.find((e) => e.name === 'rules.rs')).split('#[cfg(test)]')[0];
  const found = [/kind: "([^"]+)"/g, /Some\("([^"]+ [^"]+)"\)/g, /^\s*\("[^"]+", \d+(?:usize)?, "([^"]+)"/gm, /\(\s*"([a-z][^"]+)",\s*&\[&\[/g];
  const kinds = [...new Set(found.flatMap((re) => [...rules.matchAll(re)].map((m) => m[1])))];
  assert.ok(kinds.length >= 18, `only ${kinds.length} kinds were found`);
  const capital = (s) => s[0].toUpperCase() + s.slice(1);
  const names = ['Face', 'Area added by hand', ...kinds, ...kinds.map(capital), ...kinds.map((k) => `Looks like ${/^[ae]/.test(k) ? 'an' : 'a'} ${k}`)];
  const said = [
    ...names.flatMap((n) => [n, `${n} on page 2`, `1. ${n}`, `12. ${n} on page 3`, `Remove area 2, ${n} on page 3`, describe(n, [0.1, 0.2, 0.3, 0.4])]),
    foundNote([], true),
    foundNote([{ kind: 'hand' }], false),
    foundNote([{ kind: 'face' }, { kind: 'text' }, { kind: 'text' }, { kind: 'code' }, { kind: 'hand' }], true),
  ];
  setLanguage('vi');
  const missing = said.filter((s) => t(s) === s);
  const mixed = said.map(t).filter((s) => /\b(and|area|text|page|found|looks)\b/i.test(s));
  setLanguage('en');
  assert.deepEqual([missing, mixed], [[], []]);
});

test('page numbers are written short', () => {
  assert.equal(pageList([4, 1, 2, 3, 9, 10, 3]), '1–4, 9, 10');
  assert.equal(pageList([]), '');
});

test('every step and every question about the typed words has a Vietnamese form', () => {
  const engines = new URL('../../src-tauri/src/engines/', import.meta.url);
  const source = (f) => readFileSync(new URL(f, engines), 'utf8').replaceAll('\r\n', '\n');
  const plan = source('say/mod.rs');
  const labels = plan.slice(plan.indexOf('pub fn label('));
  const found = (text, re) => [...text.matchAll(new RegExp(re, 'g'))].map((m) => m[1]);
  const spoken = [
    ...found(labels, TEXT).filter((s) => /^[A-Z{]/.test(s) && !/^\{:/.test(s)),
    ...found(plan, String.raw`(?:Err|push)\((?:format!\()?${TEXT}`),
    ...found(source('say/want.rs'), String.raw`(?:problem|push)\(${TEXT}`),
    ...found(source('say/want.rs'), String.raw`const [A-Z_]+: &str = ${TEXT}`),
    ...found(source('pdfsmall.rs'), String.raw`bail!\(${TEXT}`),
  ];
  const example = (s) => s.replaceAll('\\"', '"').replace(/\{(\w*)[^}]*\}/g, (_, n) => ({ what: 'Remove noise', label: '2 MB', text: 'Draft', to: 'JPG', from: 'PNG' })[n] || '7');
  const same = new Set(['Zip', 'Run', 'Watermark', '7 7', 'Keep pages', 'Remove pages']);
  const shown = [...new Set(spoken.map(example))].filter((s) => / |^[A-Z][a-z]+$/.test(s) && !same.has(s) && !s.startsWith("couldn't compress this PDF"));
  assert.ok(shown.length > 90, `only ${shown.length}`);
  setLanguage('vi');
  const missing = shown.filter((s) => t(s) === s);
  setLanguage('en');
  assert.deepEqual(missing, []);
});

test('the page of the site shows the steps with the same words as the app', () => {
  const words = (f) => readFileSync(new URL(`../../${f}`, import.meta.url), 'utf8').replaceAll('\r\n', '\n');
  assert.equal(words('website/js/i18n-say.js'), words('src/i18n-say.js'));
});
