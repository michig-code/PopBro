// Copies the files the Android UI shares with the Windows UI (icons,
// themes, logo) into mobile/src/shared/. Run before building or previewing:
//   node mobile/sync-shared.mjs
import { copyFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '..');
const out = join(here, 'src', 'shared');
mkdirSync(out, { recursive: true });
for (const [from, to] of [
  ['src/js/icons.js', 'icons.js'],
  ['src/js/icons-extra.js', 'icons-extra.js'],
  ['src/js/themes.js', 'themes.js'],
  ['src/css/themes/themes.css', 'themes.css'],
  ['src/img/logo.svg', 'logo.svg'],
]) {
  copyFileSync(join(root, from), join(out, to));
}
console.log('shared files copied to', out);
