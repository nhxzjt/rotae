import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '../..');
const read = (file) => fs.readFileSync(path.join(root, file), 'utf8');

function engineActions() {
  const text = read('src-tauri/src/engines/mod.rs').replace(/\/\/.*|#\[[^\]]*\]/g, '');
  const start = text.indexOf('{', text.indexOf('pub enum Action'));
  let depth = 0;
  let top = '';
  for (const c of text.slice(start)) {
    if (c === '}' || c === ')') depth -= 1;
    if (depth === 1) top += c;
    if (c === '{' || c === '(') depth += 1;
    if (depth === 0) break;
  }
  return new Set([...top.matchAll(/[A-Z][A-Za-z0-9]*/g)].map((m) => m[0].replace(/(?<=[a-z0-9])([A-Z])/g, '_$1').toLowerCase()));
}

test('the Mac menu offers only what the engine can do', () => {
  const known = engineActions();
  assert.ok(known.has('compress') && known.has('virus_total') && known.size > 50, `read ${known.size} actions`);
  const offered = new Set([...read('mac/Sources/SDCore/Menu.swift').matchAll(/\bact\("([a-z_0-9]+)"/g)].map((m) => m[1]));
  assert.ok(offered.size > 40, `read ${offered.size} menu actions`);
  assert.deepEqual([...offered].filter((op) => !known.has(op)), []);
});
