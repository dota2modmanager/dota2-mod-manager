/* The site's own reader of d2mm links, held to the app's.
 *
 * The site and the preset bot write links the app opens, and their tests read them back with
 * site/test/helpers/app-links.mjs. That module is a second copy of the app's rules, so both are held to
 * one file: gpui/crates/mm-core/tests/fixtures/app-links.json is read here and by the tests of
 * deep_links.rs and preset_link.rs. Its links are out in chats: a change that has to edit one of them
 * breaks the links people already shared.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

import { decodePresetLink, encodePresetLink, modLinkUrl, parseModLink } from '../site/test/helpers/app-links.mjs';

const shared = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, '..', 'gpui', 'crates', 'mm-core', 'tests', 'fixtures', 'app-links.json'), 'utf8'));

test('a preset link names the same mods here and in the app', () => {
  assert.ok(shared.presets.length > 1);
  for (const { link, preset } of shared.presets) {
    assert.deepEqual(decodePresetLink(link), preset);
    const again = encodePresetLink(preset);
    for (const form of [again.code, again.web, again.direct]) assert.deepEqual(decodePresetLink(form), preset);
  }
  for (const bad of shared.refused) assert.throws(() => decodePresetLink(bad), `${bad} was read`);
});

test('a mod link names the same mod here and in the app', () => {
  assert.ok(shared.mods.length > 5);
  for (const { url, mod, canonical } of shared.mods) {
    assert.deepEqual(parseModLink(url), mod, url);
    if (canonical) assert.equal(modLinkUrl(mod), url);
  }
});
