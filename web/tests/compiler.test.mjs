// Every lesson, track and playground example, through the native compiler and the page's own
// wasm32 compiler in web/dist; web/check.sh does the work.
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import test from 'node:test';
import assert from 'node:assert/strict';

const web = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const root = path.dirname(web);

test('site programs do what the site says', () => {
  const compiler = process.env.EVG_COMPILER ?? path.join(root, 'build/stage2');
  const result = spawnSync(path.join(web, 'check.sh'), [compiler, path.join(web, 'dist')], { encoding: 'utf8' });
  assert.equal(result.status, 0, result.stdout + result.stderr);
});
