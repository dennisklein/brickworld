/**
 * Joins docs/features.json with docs/status/*.json and docs/deviations/*.json.
 *
 *   node scripts/status.mjs                 prints the status and examines the files
 *   node scripts/status.mjs --html <file>   also writes the status page
 *
 * It stops with an error for an unknown feature id, module or status. CI runs it.
 * CLAUDE.md describes the file formats.
 */
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const STATUSES = ['open', 'partial', 'done', 'verified'];

const readJson = (path) => JSON.parse(readFileSync(path, 'utf8'));
const readDir = (dir) =>
  readdirSync(dir)
    .filter((name) => name.endsWith('.json'))
    .sort()
    .map((name) => ({ module: name.slice(0, -5), data: readJson(join(dir, name)) }));

/** Returns { items, deviations, problems }. Each item has `status` and `notes`. */
export const collect = (docs) => {
  const problems = [];
  const items = readJson(join(docs, 'features.json')).items.map((item) => ({
    ...item,
    status: 'open',
    notes: [],
  }));
  const byId = new Map(items.map((item) => [item.id, item]));
  const modules = new Set([...items.map((item) => item.owner), 'qa']);

  const reports = readDir(join(docs, 'status'));
  for (const { module, data } of reports) {
    if (!modules.has(module)) problems.push(`status/${module}.json: unknown module`);
    for (const [id, entry] of Object.entries(data.items ?? {})) {
      const item = byId.get(id);
      if (!item) problems.push(`status/${module}.json: unknown id ${id}`);
      else if (!STATUSES.includes(entry.status)) {
        problems.push(`status/${module}.json: ${id} has the unknown status "${entry.status}"`);
      } else item.notes.push({ module, ...entry });
    }
  }
  for (const item of items) {
    // The owner sets the status. Only the test thread ("qa") can set "verified".
    const own = item.notes.find((note) => note.module === item.owner);
    const qa = item.notes.find((note) => note.module === 'qa');
    item.status = (qa ?? own)?.status ?? 'open';
    for (const note of item.notes) {
      if (note.status === 'verified' && note.module !== 'qa') {
        problems.push(`status/${note.module}.json: ${item.id}: only qa.json can use "verified"`);
      }
    }
  }

  const deviations = [];
  for (const { module, data } of readDir(join(docs, 'deviations'))) {
    for (const [index, deviation] of (data.deviations ?? []).entries()) {
      const where = `deviations/${module}.json #${index + 1}`;
      for (const key of ['what', 'why']) {
        if (typeof deviation[key] !== 'string' || !deviation[key]) {
          problems.push(`${where}: "${key}" is empty`);
        }
      }
      if (!Array.isArray(deviation.ids) || deviation.ids.length === 0) {
        problems.push(`${where}: "ids" is empty`);
      }
      for (const id of deviation.ids ?? []) {
        if (!byId.has(id)) problems.push(`${where}: unknown id ${id}`);
      }
      deviations.push({ module, ...deviation });
    }
  }
  return { items, deviations, problems };
};

const escapeHtml = (text) =>
  String(text).replace(
    /[&<>"]/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c],
  );

export const renderHtml = ({ items, deviations }) => {
  const count = (status) => items.filter((item) => item.status === status).length;
  const groups = [...new Set(items.map((item) => item.group))];
  const row = (item) => `<tr id="${item.id}">
<td><span class="stud ${item.status}"></span> ${item.id}</td>
<td><b>${escapeHtml(item.title)}</b><br>${escapeHtml(item.text)}${item.notes
    .filter((note) => note.note)
    .map((note) => `<br><i>${escapeHtml(note.module)}: ${escapeHtml(note.note)}</i>`)
    .join('')}</td>
<td>${escapeHtml(item.owner)}</td><td>${item.status}</td></tr>`;
  return `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Brickgame feature status</title>
<style>
:root{color-scheme:light dark;--open:#b9b4a6;--partial:#fac80a;--done:#58ab41;--verified:#1e5aa8}
body{font:16px/1.5 system-ui,sans-serif;max-width:1100px;margin:auto;padding:24px}
table{border-collapse:collapse;width:100%}td,th{text-align:left;vertical-align:top;padding:8px 12px 8px 0;border-bottom:1px solid #8884}
td:first-child{white-space:nowrap;font-weight:600}
.stud{display:inline-block;width:14px;height:14px;border-radius:50%;border:2px solid #0006;vertical-align:-2px}
.open{background:var(--open)}.partial{background:var(--partial)}.done{background:var(--done)}.verified{background:var(--verified)}
.wall{display:flex;flex-wrap:wrap;gap:4px;margin:16px 0}.wall a{line-height:0}
.sum{display:flex;gap:24px;flex-wrap:wrap}.sum b{font-size:28px;display:block}
</style></head><body>
<h1>Brickgame feature status</h1>
<p>Each stud is one feature or solution of the feature list. The owner module sets the status. The test thread sets "verified".</p>
<div class="sum">${STATUSES.map((status) => `<div><b>${count(status)}</b><span class="stud ${status}"></span> ${status}</div>`).join('')}<div><b>${items.length}</b>total</div></div>
<div class="wall">${items.map((item) => `<a href="#${item.id}" title="${item.id} ${escapeHtml(item.title)}: ${item.status}"><span class="stud ${item.status}"></span></a>`).join('')}</div>
<h2>Deviations from the feature list</h2>
${
  deviations.length
    ? `<table><tr><th>Items</th><th>What is different</th><th>Reason</th><th>Module</th></tr>${deviations
        .map(
          (d) =>
            `<tr><td>${d.ids.map((id) => `<a href="#${id}">${id}</a>`).join(' ')}</td><td>${escapeHtml(d.what)}</td><td>${escapeHtml(d.why)}</td><td>${escapeHtml(d.module)}</td></tr>`,
        )
        .join('')}</table>`
    : '<p>None.</p>'
}
${groups
  .map(
    (group) =>
      `<h2>${escapeHtml(group)}</h2><table><tr><th>Id</th><th>Item</th><th>Module</th><th>Status</th></tr>${items
        .filter((item) => item.group === group)
        .map(row)
        .join('')}</table>`,
  )
  .join('')}
</body></html>
`;
};

const main = () => {
  const docs = join(dirname(fileURLToPath(import.meta.url)), '..', 'docs');
  const result = collect(docs);
  for (const status of STATUSES) {
    const count = result.items.filter((item) => item.status === status).length;
    console.log(`${status.padEnd(9)}${String(count).padStart(4)}`);
  }
  console.log(`deviations${String(result.deviations.length).padStart(3)}`);
  const htmlAt = process.argv.indexOf('--html');
  if (htmlAt >= 0) {
    const file = process.argv[htmlAt + 1];
    if (!file) throw new Error('--html needs a file name');
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, renderHtml(result));
    console.log(`wrote ${file}`);
  }
  if (result.problems.length) {
    console.error(result.problems.join('\n'));
    process.exitCode = 1;
  }
};

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
