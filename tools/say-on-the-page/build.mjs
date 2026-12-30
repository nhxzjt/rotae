import { spawnSync } from 'node:child_process';
import { copyFileSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const home = homedir();
const hidden = [join(home, '.cargo'), join(home, '.rustup'), root, home].map((p, i) => `--remap-path-prefix=${p}=${['cargo', 'rustup', 'rotae', 'home'][i]}`);
const built = spawnSync('cargo', ['build', '--release', '--locked', '--target', 'wasm32-unknown-unknown'], { cwd: here, stdio: 'inherit', env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: hidden.join('\x1f') } });
if (built.status !== 0) process.exit(1);
copyFileSync(join(here, 'target/wasm32-unknown-unknown/release/say_on_the_page.wasm'), join(root, 'website/js/say.wasm'));
writeFileSync(join(root, 'website/js/i18n-say.js'), readFileSync(join(root, 'src/i18n-say.js'), 'utf8').replaceAll('\r\n', '\n'));
