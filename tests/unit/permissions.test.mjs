import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
const read = (...p) => readFileSync(join(ROOT, ...p), 'utf8');
const all = (text, re) => [...text.matchAll(re)].map((m) => m[1]);

const scriptsOf = (page) =>
  all(read('src', page), /<script[^>]*src="([^"]+)"/g)
    .map((s) => read('src', s))
    .join('\n');

const listed = all(read('src-tauri', 'build.rs'), /^\s+"(\w+)",/gm);
const allowed = (window) => {
  const granted = readdirSync(join(ROOT, 'src-tauri/capabilities'))
    .map((f) => JSON.parse(read('src-tauri', 'capabilities', f)))
    .filter((c) => c.windows.some((w) => w === '*' || w === window || w === `${window}-*`));
  return new Set(granted.flatMap((c) => c.permissions).filter((p) => typeof p === 'string' && p.startsWith('allow-')).map((p) => p.slice(6).replaceAll('-', '_')));
};

test('every command of the program can be allowed to a window', () => {
  const handled = all(read('src-tauri', 'src', 'lib.rs').split('generate_handler![')[1].split(']')[0], /(\w+)\s*(?:,|$)/g);
  assert.ok(handled.length > 40);
  assert.deepEqual(handled.filter((c) => !listed.includes(c)), []);
});

test('Clean may ask for the other places of a covered word', () => {
  assert.ok(scriptsOf('editor.html').includes("invoke('clean_elsewhere'"));
  assert.ok(allowed('editor').has('clean_elsewhere'));
});

for (const window of ['editor', 'hub', 'overlay', 'peek', 'shelf', 'toast']) {
  test(`the ${window} window is allowed every command its own script calls`, () => {
    const calls = new Set(all(scriptsOf(`${window}.html`), /\binvoke\('(\w+)'/g));
    assert.ok(calls.size > 0);
    const may = allowed(window);
    assert.deepEqual([...calls].filter((c) => !may.has(c)), []);
  });
}
