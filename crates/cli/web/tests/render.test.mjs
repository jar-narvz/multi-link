import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { setImmediate } from 'node:timers/promises';
import { render, reduce, place, title, statusText } from '../app.mjs';
const load = name => JSON.parse(readFileSync(new URL(`../../../../fixtures/expected/menubar/${name}.json`, import.meta.url)));
const multi = load('multi-repo');
const allOpen = report => new Set(report.repos.map(r => r.repo));

for (const name of ['multi-repo', 'open-actions', 'phase9-early', 'phase9-noon', 'waiting-quiet']) {
  test(`${name}: report order, rows, steps and children`, () => {
    const report = load(name);
    const html = render(report, { open: allOpen(report) });
    let previous = -1;
    for (const repo of report.repos) {
      const position = html.indexOf(`data-card="${repo.repo}"`);
      assert.ok(position > previous); previous = position;
      for (const row of repo.rows) {
        assert.ok(html.includes(`data-id="${row.id}"`));
        for (const child of row.children) {
          assert.ok(html.includes(`data-id="${child.id}"`));
          assert.ok(html.includes(`└ ${child.harness} · ${child.match}`));
        }
      }
      if (repo.step) assert.ok(html.includes(`step ${repo.step.id}${repo.step.title ? ` ${repo.step.title}` : ''}${repo.step.more ? ` +${repo.step.more}` : ''}`));
    }
    assert.equal(title(report), report.waiting ? `(${report.waiting}) multi-link` : 'multi-link');
  });
}
test('W-B quiet headers and capped working rows', () => {
  const html = render(multi);
  assert.match(html, /3 sessions ·/); assert.match(html, /1 session ·/);
  assert.match(html, /\+1 more working · 2 recent/);
  for (const name of ['repo-r', 'repo-s']) {
    const repo = multi.repos.find(r => r.name === name);
    for (const row of repo.rows) assert.ok(!html.includes(`data-id="${row.id}"`));
  }
  const m = multi.repos.find(r => r.name === 'repo-m');
  assert.ok(html.includes(`data-id="${m.rows[0].id}"`));
  assert.ok(html.includes(`data-id="${m.rows[1].id}"`));
  assert.ok(!html.includes(`data-id="${m.rows[2].id}"`));
  const n = multi.repos.find(r => r.name === 'repo-n');
  assert.ok(html.includes(`data-id="${n.rows[0].id}"`));
  assert.match(render(multi, { open: allOpen(multi) }), /Show less/);
});
test('waiting and stale are never capped, expansion uses paths', () => {
  const repo = structuredClone(multi.repos[0]);
  repo.rows = [0, 1, 2, 3].map(i => ({ ...repo.rows[0], id: `wait-${i}`, state: i === 3 ? 'stale' : 'waiting' }));
  assert.equal((render({ ...multi, repos: [repo] }).match(/data-id="wait-/g) || []).length, 4);
  const quiet = structuredClone(multi.repos.at(-1));
  const twin = { ...quiet, repo: '/another/path' };
  const html = render({ ...multi, repos: [quiet, twin] }, { open: new Set([twin.repo]) });
  assert.equal((html.match(/data-id=/g) || []).length, 1);
});
test('real said wins for Codex only, hidden prompts omitted and HTML escaped', () => {
  const report = structuredClone(multi);
  const row = report.repos[0].rows[0];
  row.label = '<script>"&'; row.said = 'Claude response'; row.asked = 'Claude question';
  row.children[0].said = 'Codex response'; row.children[0].asked = 'Codex question';
  let html = render(report);
  assert.match(html, /&lt;script&gt;&quot;&amp;/); assert.ok(!html.includes('<script>'));
  assert.match(html, /Claude question/); assert.ok(!html.includes('Claude response'));
  assert.match(html, /said: Codex response/); assert.ok(!html.includes('Codex question'));
  row.children[0].said = ''; assert.match(render(report), /said: <\/span>/);
  row.children[0].said = null; assert.match(render(report), /Codex question/);
  html = render(report, { hidePrompts: true });
  assert.ok(!html.includes('Claude question')); assert.ok(!html.includes('Codex question'));
  assert.ok(!/\s(?:style|onclick)=/.test(html));
});
test('empty report', () => assert.match(render({ repos: [], waiting: 0 }), /No sessions in the last 2 hours/));
test('shortest columns and leftmost ties', () => {
  assert.deepEqual(place([3, 9, 1, 4, 1, 1], 3), [[0, 4, 5], [1], [2, 3]]);
  assert.deepEqual(place([2, 2, 2], 2), [[0, 2], [1]]);
  assert.deepEqual(place([3, 9, 1], 1), [[0, 1, 2]]);
});
test('report, tick, error, disconnect and recovery retain rows and update status/title', () => {
  let state = reduce({}, multi, 1000);
  assert.equal(statusText(state, 3500), 'checked 2s ago');
  state = reduce(state, { tick: 'later' }, 4000);
  assert.equal(state.now, 'later'); assert.equal(state.repos, multi.repos);
  assert.equal(statusText(state, 5000), 'checked 1s ago');
  state = reduce(state, { error: 'scan failed <denied>' }, 6000);
  assert.equal(statusText(state, 7000), 'scan failed <denied>'); assert.equal(state.repos, multi.repos);
  assert.match(render(state), /scan failed &lt;denied&gt;/); assert.equal(title(state), '(1) multi-link');
  state = reduce(state, { reconnecting: true });
  assert.equal(statusText(state), 'reconnecting…'); assert.equal(state.repos, multi.repos);
  state = reduce(state, { ...multi, waiting: 0 }, 9000);
  assert.equal(statusText(state, 9000), 'checked 0s ago'); assert.equal(title(state), 'multi-link');
  assert.ok(!render(state).includes('scan failed'));
  assert.equal(statusText(reduce({}, { starting: true }, 0)), 'starting…');
});

test('placement uses visible rows, children, notes and hidden prompt heights', () => {
  const html = render(multi, { columns: 3 });
  const names = html.split('<div class="b-col">').slice(1).map(column => [...column.matchAll(/data-card="[^"]*\/([^"/]+)"/g)].map(match => match[1]));
  assert.deepEqual(names, [['repo-n', 'repo-r', 'repo-s'], ['repo-m'], ['repo-q', 'repo-p']]);
  assert.equal((html.match(/class="hand"/g) || []).length, 0);
  const report = structuredClone(multi);
  report.repos[0].rows[0].handoffs = [{ outcome: '<no run>' }];
  assert.match(render(report), /⚠ hand-off: &lt;no run&gt;/);
});

test('Codex top-level said is escaped and waiting count clears on an empty recovery', () => {
  const report = structuredClone(multi);
  const row = report.repos.find(repo => repo.name === 'repo-q').rows[0];
  row.said = '<response> & "done"'; row.asked = 'unused prompt';
  assert.match(render(report), /said: &lt;response&gt; &amp; &quot;done&quot;/);
  assert.ok(!render(report).includes('unused prompt'));
  assert.ok(!render(report, { hidePrompts: true }).includes('&lt;response&gt;'));
  const before = JSON.stringify(report);
  const state = reduce(reduce({}, report, 0), { error: 'failed' }, 1000);
  const recovered = reduce(state, { repos: [], waiting: 0, running: false }, 2000);
  assert.equal(title(recovered), 'multi-link');
  assert.match(render(recovered), /No sessions in the last 2 hours/);
  assert.equal(JSON.stringify(report), before);
  assert.equal(statusText(reduce({}, { error: 'starting' }, 0)), 'starting…');
});

// Browser boundary doubles let Node execute main.mjs without a DOM dependency.
// Presentation is still the real renderer; only browser APIs are supplied here.
import { runInNewContext } from 'node:vm';
function browser({ stored = [], storageBlocked = false, clipboard } = {}) {
  const storage = new Map(stored);
  const listeners = {};
  const timers = [];
  const css = new Map();
  const status = { textContent: '' };
  const fallback = { hidden: true };
  const text = { value: '', focus() {}, select() { this.selected = true; } };
  const close = { addEventListener(type, fn) { listeners.close = fn; } };
  const page = {
    clientWidth: 1000, innerHTML: '',
    addEventListener(type, fn) { listeners.click = fn; },
    querySelector(selector) {
      if (selector === '.b-grid' && this.innerHTML.includes('b-grid')) return { style: { setProperty: (key, value) => css.set(key, value) } };
      if (selector === '#status-text') return status;
      return null;
    },
    querySelectorAll() { return []; },
  };
  const document = {
    title: '', activeElement: null,
    querySelector: selector => ({ '#report': page, '#copy-fallback': fallback, '#copy-text': text, '#close-copy': close }[selector]),
  };
  let clock = 1000;
  const context = {
    reduce, render, statusText, title, document, navigator: { clipboard },
    localStorage: {
      getItem(key) { if (storageBlocked) throw Error('disabled'); return storage.get(key) ?? null; },
      setItem(key, value) { if (storageBlocked) throw Error('disabled'); storage.set(key, value); },
      removeItem(key) { if (storageBlocked) throw Error('disabled'); storage.delete(key); },
    },
    window: { addEventListener(type, fn) { listeners[type] = fn; } },
    getComputedStyle: () => ({ paddingLeft: '22px', paddingRight: '22px' }),
    Date: { now: () => clock },
    setInterval(fn) { timers.push(fn); }, setTimeout(fn) { timers.push(fn); },
    EventSource: class {
      constructor(url) { assert.equal(url, '/api/events'); }
      addEventListener(type, fn) { listeners[type] = fn; }
    },
  };
  const source = readFileSync(new URL('../main.mjs', import.meta.url), 'utf8');
  runInNewContext(source.replace(/^import .*;\n/, ''), context);
  return {
    page, document, storage, css, status, fallback, text, listeners, timers,
    time(value) { clock = value; },
    message(line) { listeners.message({ data: JSON.stringify(line) }); },
    click(button) { listeners.click({ target: { closest: () => button } }); },
  };
}

test('browser receives live lines, ages checks, reconnects and preserves path preferences', () => {
  const b = browser({ stored: [['multi-link.web.open', '["/home/dev/repo-r"]']] });
  b.message(multi);
  assert.equal(b.document.title, '(1) multi-link');
  assert.match(b.page.innerHTML, /data-id="142e0000/);
  assert.equal(b.css.get('--n'), 2);
  b.time(4500); b.timers[0]();
  assert.equal(b.status.textContent, 'checked 3s ago');
  b.message({ tick: 'later' }); b.time(5500); b.timers[0]();
  assert.equal(b.status.textContent, 'checked 1s ago');
  b.listeners.error(); assert.match(b.page.innerHTML, /reconnecting…/);
  assert.match(b.page.innerHTML, /data-id="142e0000/);
  b.message({ error: 'permission denied' });
  assert.match(b.page.innerHTML, /permission denied/);
  assert.match(b.page.innerHTML, /data-id="142e0000/);
  b.click({ id: 'hide-prompts', dataset: {} });
  assert.equal(b.storage.get('multi-link.web.hidePrompts'), '1');
  assert.ok(!b.page.innerHTML.includes('class="said"'));
  b.message(multi); assert.match(b.page.innerHTML, /aria-checked="true"/);
  b.click({ dataset: { repo: '/home/dev/repo-s' } });
  assert.equal(b.storage.get('multi-link.web.open'), '["/home/dev/repo-r","/home/dev/repo-s"]');
  b.page.clientWidth = 375; b.listeners.resize();
  assert.equal(b.css.get('--n'), 1);
  b.message({ repos: [], waiting: 0, running: false });
  assert.equal(b.document.title, 'multi-link');
  assert.match(b.page.innerHTML, /No sessions in the last 2 hours/);
});

test('browser survives blocked/corrupt storage and copies or selects the real id', async () => {
  const b = browser({ storageBlocked: true });
  b.message(multi);
  b.click({ id: 'hide-prompts', dataset: {} });
  assert.match(b.page.innerHTML, /aria-checked="true"/);
  b.click({ id: 'hide-prompts', dataset: {} });
  assert.match(b.page.innerHTML, /aria-checked="false"/);
  const button = { dataset: { copy: 'real-session-id' }, textContent: 'Copy id' };
  b.click(button);
  await setImmediate();
  assert.equal(b.fallback.hidden, false);
  assert.equal(b.text.value, 'real-session-id'); assert.equal(b.text.selected, true);
  assert.equal(button.textContent, 'Copy id');
  b.listeners.close(); assert.equal(b.fallback.hidden, true);
  const copied = [];
  const good = browser({ stored: [['multi-link.web.open', '{bad json']], clipboard: { async writeText(id) { copied.push(id); } } });
  good.message(multi); good.click(button); await setImmediate();
  assert.deepEqual(copied, ['real-session-id']); assert.equal(button.textContent, 'Copied');
  assert.equal(good.fallback.hidden, true);
  const rejected = browser({ clipboard: { async writeText() { throw Error('denied'); } } });
  rejected.click(button); await setImmediate();
  assert.equal(rejected.fallback.hidden, false); assert.equal(rejected.text.selected, true);
});

test('hiding prompts recalculates placement with hand-off line overhead', () => {
  const row = { ...multi.repos[0].rows[0], children: [], handoffs: [] };
  const repo = (name, rows) => ({ ...multi.repos[0], name, repo: `/${name}`, rows });
  const report = { repos: [
    repo('a', [{ ...row, handoffs: Array.from({ length: 5 }, () => ({ outcome: 'pending' })) }]),
    repo('b', [row, { ...row, id: 'second' }]),
    ...['c', 'd', 'e'].map(name => repo(name, [{ ...row, state: 'idle' }])),
  ] };
  const order = hidePrompts => render(report, { columns: 2, hidePrompts })
    .split('<div class="b-col">').slice(1)
    .map(column => [...column.matchAll(/data-card="\/([a-e])"/g)].map(match => match[1]));
  assert.deepEqual(order(false), [['a', 'e'], ['b', 'c', 'd']]);
  assert.deepEqual(order(true), [['a'], ['b', 'c', 'd', 'e']]);
});

test('stale-only repo header says stale, while a busy row keeps working', () => {
  const row = { ...multi.repos[0].rows[0], state: 'stale', children: [], handoffs: [] };
  const repo = { ...multi.repos[0], tier: 'other', rows: [row] };
  const header = () => render({ repos: [repo] }).match(/<h3>(.*?)<\/h3>/s)[1];
  assert.match(header(), /<span class="tier t-stale">◆ stale<\/span>/);
  assert.ok(!header().includes('working'));
  repo.rows.push({ ...row, id: 'busy-session', state: 'busy' });
  assert.match(header(), /<span class="tier t-dim">working<\/span>/);
  assert.ok(!header().includes('◆ stale'));
});
