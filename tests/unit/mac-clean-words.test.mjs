import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';

const root = path.resolve(import.meta.dirname, '../..');
const read = (file) => fs.readFileSync(path.join(root, file), 'utf8').replaceAll('\r\n', '\n');
const swift = read('mac/Sources/SDCore/Clean.swift');

function table() {
  const files = [...swift.match(/static let files = \[([^\]]+)\]/)[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  const shared = files.flatMap((f) => read(`src/${f}.js`).split('\n')).filter((l) => !l.startsWith('import ')).map((l) => l.replace(/^export /, ''));
  const end = swift.match(/script \+= """\n([\s\S]*?)\n\s*"""/)[1];
  return vm.runInNewContext(`${shared.join('\n')}\n${end}`, {});
}

test('the Mac app can run the sentences of the Clean window without a browser', () => {
  const w = table();
  assert.equal(w.vietnamese('Found at 2 other places without an area.'), 'Còn 2 chỗ khác chưa che.');
  assert.equal(w.areas([['', true], ['Payment card number', false]]), '1 face and 1 text');
  const said = JSON.parse(w.places(JSON.stringify({ words: ['Keller'], groups: [{ word: 'Keller', again: false, places: [{ page: 1, rects: [[0, 0, 1, 1]] }] }], pages: 3, read: 3, more: false, unread: [], in_name: null })));
  assert.deepEqual(said, { summary: 'Found at 1 other place without an area.', words: 'Keller', more: '', warnings: [], groups: [{ count: 1, pages: '2' }] });
});

test('every text of the Mac Clean window has a Vietnamese form', () => {
  const w = table();
  const extra = new Set(read('mac/Resources/vi-extra.txt').split('\n').map((l) => l.split('=')[0]));
  const text = read('mac/Sources/Rotae/CleanEditor.swift');
  const said = [...text.matchAll(/(?:\bTC?|head|small|warning|option)\((?:[^"()]*\? )?"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);
  said.push(...[...text.matchAll(/^\s*[?:] "((?:[^"\\]|\\.)*)"/gm)].map((m) => m[1]));
  const plain = said.filter((s) => /[A-Za-z]{2}/.test(s) && !s.includes('\\(') && !s.endsWith(' '));
  assert.ok(plain.length > 30, `read ${plain.length} texts`);
  assert.deepEqual(plain.filter((s) => !extra.has(s) && w.vietnamese(s) === s), []);
});

test('the build puts the shared sentences into the app', () => {
  const build = read('mac/scripts/build-app.sh');
  for (const m of swift.match(/static let files = \[([^\]]+)\]/)[1].matchAll(/"([^"]+)"/g)) assert.match(build, new RegExp(`for f in [^;]*\\b${m[1]}\\b`));
});
