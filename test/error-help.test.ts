// Where "What do I do?" on an error toast leads (gpui/app/src/toast_help.rs, issue #424): every section it
// can name is one the guide has, in both languages.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

import { docs } from '../site/src/i18n/docs.ts';

test('every anchor the app can give is a section the guide has', () => {
  const rust = fs.readFileSync(path.join(import.meta.dirname, '..', 'gpui', 'app', 'src', 'toast_help.rs'), 'utf8').replace(/\r\n/g, '\n');
  assert.ok(rust.includes('docs/troubleshooting/'), 'the app sends people to another page now');
  const table = /const SECTIONS:[^=]+= &\[\n([\s\S]*?)\n\];/.exec(rust)?.[1] ?? '';
  const anchors = [...table.matchAll(/^ {4}\("([\w-]+)", &\[/gm)].map((m) => m[1]);
  assert.ok(anchors.length >= 5, 'the table of sections got away from this test');
  assert.equal(anchors[0], 'workshop-tools', 'its steps come before any other section');
  for (const lang of ['en', 'ru'] as const) {
    const ids = new Set(docs[lang].troubleshooting.blocks.map((b) => ('id' in b ? b.id : undefined)));
    for (const anchor of anchors) assert.ok(ids.has(anchor), `${lang}: the guide has no #${anchor}`);
  }
});
