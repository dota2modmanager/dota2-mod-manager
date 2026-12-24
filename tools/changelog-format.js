/*
 * The shape of a release's section in CHANGELOG.md and CHANGELOG.ru.md (RELEASING.md, "Writing the
 * changelog"). The app's "What's new" window sizes each change by the heading it stands under, so a
 * section of another shape is shown wrong to everybody who updates.
 *
 * test/release-contract.test.js holds pull requests to it, tools/release-preflight.mjs a tag.
 */
const { changelogSection } = require('./release-state.js');

/** The first version written this way; the sections before it stay as they were. */
const SINCE = [6, 1, 0];
/** The headings, in the only order they may come in. */
const HEADINGS = {
  'CHANGELOG.md': ['Highlights', 'New', 'Fixed'],
  'CHANGELOG.ru.md': ['Главное', 'Новое', 'Исправлено'],
};
/** One large card and four small ones. */
const MOST_HIGHLIGHTS = 5;

function held(version) {
  const v = version.split('-')[0].split('.').map(Number);
  const at = SINCE.findIndex((n, i) => v[i] !== n);
  return at < 0 || v[at] > SINCE[at];
}

/** The section's headings with their items, each item on one line. */
function groupsOf(section) {
  const groups = [];
  let open = false;
  for (const line of section.split('\n')) {
    const heading = /^#{1,6}\s+(.*)$/.exec(line);
    if (heading) {
      groups.push({ title: line.startsWith('### ') ? heading[1].trim() : line.trim(), items: [] });
      open = false;
    } else if (/^[-*] /.test(line)) {
      if (!groups.length) groups.push({ title: '', items: [] });
      groups[groups.length - 1].items.push(line.slice(2).trim());
      open = true;
    } else if (open && /^\s+\S/.test(line)) {
      const items = groups[groups.length - 1].items;
      items[items.length - 1] += ` ${line.trim()}`;
    } else open = false;
  }
  return groups;
}

/** What is wrong with a version's section in one of the files, in words. */
function fileProblems(file, text, version) {
  const names = HEADINGS[file];
  const section = changelogSection(text, version);
  if (!section) return [`${file} has no section for ${version}`];
  const out = [];
  const say = (s) => out.push(`${file} ${version}: ${s}`);
  const groups = groupsOf(section);
  const titles = groups.map((g) => g.title);
  for (const t of titles) if (!names.includes(t)) say(`${t ? `heading "${t}"` : 'a list above the first heading'}; only ${names.map((n) => `### ${n}`).join(', ')}`);
  const known = titles.filter((t) => names.includes(t));
  if (known.join() !== names.filter((n) => known.includes(n)).join()) say(`each heading once, in the order ${names.join(', ')}`);
  if (!known.length) say('no headings');
  if (known.includes(names[1]) && !known.includes(names[0])) say(`"${names[1]}" without "${names[0]}": say what matters most`);
  for (const { title, items } of groups) {
    if (!items.length) say(`nothing under "${title}"`);
    if (title === names[0] && items.length > MOST_HIGHLIGHTS) say(`${items.length} items under "${title}", at most ${MOST_HIGHLIGHTS}`);
    for (const item of items) {
      const bold = /^\*\*([^*]+)\*\*(.*)$/.exec(item);
      if (!bold) say(`starts without **bold**: "${item.slice(0, 60)}"`);
      else if (title === names[0] && (!/[.!?]$/.test(bold[1]) || !bold[2].trim())) say(`under "${title}" an item is "**Title.** What it does.": "${item.slice(0, 60)}"`);
    }
  }
  return out;
}

/** What is wrong with a version in both files; `read` gives a file's text by its name. */
function changelogProblems(read, version) {
  if (!held(version)) return [];
  const files = Object.keys(HEADINGS);
  const out = files.flatMap((f) => fileProblems(f, read(f), version));
  if (out.length) return out;
  const [en, ru] = files.map((f) => groupsOf(changelogSection(read(f), version)).map((g) => [HEADINGS[f].indexOf(g.title), g.items.length]));
  if (JSON.stringify(en) !== JSON.stringify(ru)) {
    const told = (list) => list.map(([h, n]) => `${HEADINGS['CHANGELOG.md'][h]} ${n}`).join(', ');
    out.push(`${version}: the two files list different changes: English ${told(en)}; Russian ${told(ru)}`);
  }
  return out;
}

module.exports = { changelogProblems, held };
