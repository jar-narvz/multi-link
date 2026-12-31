import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { setImmediate } from 'node:timers/promises';
import { render, reduce, place, title, statusText } from '../app.mjs';
const current = name => JSON.parse(readFileSync(new URL(`../../../../fixtures/expected/menubar/${name}.json`, import.meta.url)));
// The W-B regression cases deliberately exercise old JSON without Phase 29 fields.
const load = name => JSON.parse(JSON.stringify(current(name), (key, value) =>
  ['status', 'statuses', 'needs', 'detail', 'status_since'].includes(key) ? undefined : value));
const multi = load('multi-repo');

test('a session kept working by a background command is drawn, whatever its own state says', () => {
  const report = structuredClone(current('multi-repo'));
  const repo = report.repos[0];
  repo.rows = [{ ...repo.rows[0], children: [], state: 'idle', status: 'working', phrase: 'background · 7 min' }];
  for (const open of [new Set(), new Set([repo.repo])]) {
    assert.match(render({ ...report, repos: [repo] }, { open }), /background · 7 min/);
  }
});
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
          assert.ok(html.includes(`└ <span class="h-${child.harness}">${child.harness}</span> · ${child.match}`));
        }
      }
      if (repo.step) assert.ok(html.includes(`step ${repo.step.id}${repo.step.title ? ` ${repo.step.title}` : ''}${repo.step.more ? ` +${repo.step.more}` : ''}`));
    }
    assert.equal(title(report), report.waiting ? `(${report.waiting}) multi-link` : 'multi-link');
  });
}
test('W-B quiet headers and capped working rows', () => {
  const html = render(multi);
  assert.match(html, /3 sessions ·/);
  assert.match(html, /\+1 more working · 2 other/);
  for (const name of ['repo-r']) {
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
  quiet.rows = quiet.rows.slice(0, 1);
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
test('empty report', () => assert.match(render({ repos: [], waiting: 0 }), /No recent sessions/));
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
  assert.deepEqual(names, [['repo-n', 'repo-r'], ['repo-m'], ['repo-q', 'repo-p']]);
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
  assert.match(render(recovered), /No recent sessions/);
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
  assert.match(b.page.innerHTML, /No recent sessions/);
});

test('a second tab keeps Hide prompts on and follows it', () => {
  const b = browser();
  b.message(multi);
  // Another tab turned it on; this tab only opens a card.
  b.storage.set('multi-link.web.hidePrompts', '1');
  b.click({ dataset: { repo: '/home/dev/repo-s' } });
  assert.equal(b.storage.get('multi-link.web.hidePrompts'), '1');
  b.listeners.storage({ key: 'multi-link.web.hidePrompts', newValue: '1' });
  assert.match(b.page.innerHTML, /aria-checked="true"/);
  b.listeners.storage({ key: 'other', newValue: null });
  assert.match(b.page.innerHTML, /aria-checked="true"/);
  b.listeners.storage({ key: 'multi-link.web.hidePrompts', newValue: null });
  assert.match(b.page.innerHTML, /aria-checked="false"/);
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

const statusReport = (status, extra = {}) => ({ repos: [{
  repo: '/example', name: 'example', tier: 'busy', rows: [{
    id: 'session', harness: 'claude', label: 'task', state: 'busy',
    status, needs: null, detail: null, status_since: null,
    phrase: 'Rust phrase · untouched', asked: 'original prompt', children: [], ...extra,
  }],
}] });

for (const [status, mark] of Object.entries({ working: '●', your_turn: '✓', idle: '◌', needs_you: '◆', stuck: '!', ended: '○', unknown: '?' })) {
  test(`quiet board: ${status} drives row and card independently of state`, () => {
    const html = render(statusReport(status));
    assert.match(html, new RegExp(`class="b-card s-${status}"`));
    assert.ok(html.includes(`<span class="sym s-${status}" aria-hidden="true">${mark}</span>`));
    assert.match(html, /<span class="ph">Rust phrase · untouched<\/span>/);
    assert.match(html, /<span class="h-claude">claude<\/span>/);
    assert.ok(!html.includes('null'));
  });
}
for (const needs of ['question', 'approve', null]) {
  test(`needs ${needs}: detail is escaped below the Rust phrase and follows Hide prompts`, () => {
    const report = statusReport('needs_you', { needs, detail: '<Which> & "why"?', phrase: `${needs ?? 'needs you'} · since 8:06pm` });
    for (const hidePrompts of [false, true]) {
      const html = render(report, { hidePrompts });
      if (hidePrompts) assert.ok(!html.includes('class="detail"'));
      else {
        assert.match(html, /<span class="detail">“&lt;Which&gt; &amp; &quot;why&quot;\?”<\/span>/);
        assert.ok(html.indexOf('class="detail"') > html.indexOf('class="ph"'));
      }
      assert.equal(html.includes('original prompt'), !hidePrompts);
    }
  });
}
test('your_turn remains visible in a folded otherwise quiet card without a time', () => {
  const html = render(statusReport('your_turn', { state: 'unknown', phrase: 'done · your turn' }));
  assert.match(html, /data-id="session"/);
  assert.match(html, /class="b-card s-your_turn"/);
  assert.match(html, /<span class="ph">done<\/span>/);
  assert.ok(!html.includes('your turn'));
  assert.ok(!html.includes('quiet"'));
});
test('status rank colours the card, without reordering or capping your_turn', () => {
  const report = statusReport('working');
  const base = report.repos[0].rows[0];
  report.repos[0].rows = ['working', 'your_turn', 'stuck', 'needs_you'].map((status, i) => ({ ...base, id: `row-${i}`, status, state: i ? 'unknown' : 'busy' }));
  const html = render(report);
  assert.match(html, /class="b-card s-needs_you"/);
  assert.match(html, /class="tier s-needs_you">needs you/);
  assert.ok(html.indexOf('data-id="row-0"') < html.indexOf('data-id="row-1"'));
  assert.match(html, /data-id="row-1"/);
});
test('missing status retains legacy status markup and no detail is invented', () => {
  const report = statusReport(undefined);
  const html = render(report);
  assert.match(html, /class="b-card busy"/);
  assert.match(html, /class="sym t-claude"/);
  assert.ok(!html.includes('class="detail"'));
  assert.match(html, /<span class="h-claude">claude<\/span>/);
});

test('current fixture rows preserve Rust phrases, child statuses and folded your_turn', () => {
  const report = current('multi-repo');
  const html = render(report, { open: allOpen(report) });
  for (const repo of report.repos) for (const row of repo.rows) {
    for (const item of [row, ...row.children]) {
      if (item !== row && item.status === 'ended') {
        assert.ok(!html.includes(`data-id="${item.id}"`));
      } else {
        assert.ok(html.includes(`s-${item.status}`));
        assert.ok(html.includes(item.phrase));
      }
    }
    if (row.status === 'your_turn') assert.ok(render(report).includes(`data-id="${row.id}"`));
  }
});

const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8');
const board = readFileSync(new URL('../../../../docs/boards/board27-mockup-t.html', import.meta.url), 'utf8');
test('shipped stylesheet is copied from the mockup excluding board controls', () => {
  assert.equal(css.trim(), board.split('<style>')[1].split('\n.bar {')[0].trim());
});
function luminance(hex) {
  const rgb = hex.slice(1).match(/../g).map(part => parseInt(part, 16) / 255)
    .map(value => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
  return rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722;
}
test('quiet board text roles meet 4.5:1 on every status card in both themes', () => {
  const blocks = [...css.matchAll(/(?:^|\n)(?::root\s*|:root\[data-theme="dark"\]\s*|@media[^\n]*:root:not\([^\n]*\)\s*)\{([^}]+)\}/g)];
  assert.equal(blocks.length, 3); // light, system dark, explicit dark
  for (const [, block] of blocks) {
    const tokens = Object.fromEntries([...block.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})/g)].map(([, key, value]) => [key, value]));
    const roles = ['fg', 'dim', 'claude', 'codex', 'working', 'your_turn', 'needs_you', 'stuck', 'idle', 'ended', 'warn', 'stale', 'ok', 'detail'];
    const backgrounds = ['bg', 'card', 'working-bg', 'your_turn-bg', 'needs_you-bg', 'stuck-bg', 'child', 'card-wait', 'card-busy'];
    for (const role of roles) for (const bg of backgrounds) {
      const values = [luminance(tokens[role]), luminance(tokens[bg])].sort((a, b) => a - b);
      const ratio = (values[1] + 0.05) / (values[0] + 0.05);
      assert.ok(ratio >= 4.5, `${role} ${tokens[role]} on ${bg} ${tokens[bg]}: ${ratio}`);
    }
  }
});

test('mockup renderer stays in sync with the live renderer', () => {
  const source = readFileSync(new URL('../app.mjs', import.meta.url), 'utf8').replaceAll('export function ', 'function ');
  assert.equal(board.split('<script type="module">\n')[1].split('\nconst SNAP =')[0].trim(), source.trim());
});
test('quiet board uses Q1 dark and shared BoardPalette light text colours', () => {
  const blocks = [...css.matchAll(/(?:^|\n)(?::root\s*|:root\[data-theme="dark"\]\s*|@media[^\n]*:root:not\([^\n]*\)\s*)\{([^}]+)\}/g)];
  const roles = ['working', 'your_turn', 'needs_you', 'stuck', 'idle', 'ended', 'claude', 'codex', 'outline'];
  const light = ['#945523', '#467451', '#79621f', '#994d49', '#626771', '#626771', '#925737', '#47658b', '#9398a1'];
  const dark = ['#cb7f45', '#76b08a', '#d4bb6a', '#d17f7a', '#8b9099', '#8b9099', '#d3a283', '#8fabcf', '#5b616b'];
  blocks.forEach(([, block], i) => roles.forEach((role, j) =>
    assert.ok(block.includes(`--${role}: ${(i ? dark : light)[j]};`), role)));
});

test('header uses report status counts in board order and keeps the waiting tab title', () => {
  const report = { ...statusReport('working'), waiting: 9, running: true,
    statuses: { needs_you: 4, your_turn: 3, working: 1, stuck: 1 } };
  const header = render(report).split('</header>')[0];
  const expected = [
    '<span class="status-count s-needs_you">◆ 4 needs you</span>',
    '<span class="status-count s-working">● 1 working</span>',
    '<span class="status-count s-your_turn">✓ 3 done</span>',
    '<span class="status-count s-stuck">! 1 stuck</span>',
  ];
  assert.ok(header.includes(expected.join('')));
  assert.ok(!header.includes('class="pill'));
  assert.equal(title(report), '(4) multi-link', 'the tab counts what the header calls needs you, not legacy waiting');
  assert.equal(title({ ...report, statuses: undefined }), '(9) multi-link');
  assert.match(css, /\.status-count \{ color: var\(--state-fg\); white-space: nowrap; \}/);
  assert.match(css, /\.status-count\.s-needs_you \{ font-weight: 700; \}/);
});
test('status header omits zero counts without falling back to legacy pills', () => {
  for (const statuses of [{ needs_you: 0, your_turn: 2, working: 0, stuck: 0 }, {}]) {
    const header = render({ repos: [], waiting: 4, running: true, statuses }).split('</header>')[0];
    assert.equal((header.match(/class="status-count /g) || []).length, statuses.your_turn ? 1 : 0);
    if (statuses.your_turn) assert.match(header, /✓ 2 done/);
    assert.ok(!header.includes('class="pill'));
  }
});
test('old JSON header keeps waiting and running pills when statuses is absent', () => {
  const header = render({ repos: [], waiting: 4, running: true }).split('</header>')[0];
  assert.match(header, /<span class="pill warn">4 waiting<\/span><span class="pill run">running<\/span>/);
  assert.ok(!header.includes('class="status-count'));
  assert.match(render({ repos: [], waiting: 0, running: false }), /<span class="pill t-dim">nothing running<\/span>/);
});

test('idle wire rows and additive repo ownership fields render without client changes', () => {
  const report = structuredClone(current('multi-repo'));
  const repo = report.repos[0];
  repo.status = 'idle';
  repo.statuses = { needs_you: 0, your_turn: 0, working: 0, stuck: 0, idle: 1 };
  repo.rows = [{ ...repo.rows[0], id: 'idle-compatibility', state: 'idle', status: 'idle', phrase: 'idle · 22 min', children: [] }];
  report.repos = [repo];
  const html = render(report, { open: new Set([repo.repo]) });
  assert.match(html, /data-id="idle-compatibility"/);
  assert.match(html, /idle · 22 min/);
  assert.ok(!html.includes('undefined'));
});

test('wire repo status owns the outline while counts retain their individual colours', () => {
  const report = statusReport('needs_you', { phrase: 'approve · 2 min' });
  const repo = report.repos[0];
  repo.status = 'working';
  // Deliberately differs from the displayed rows: wire counts include hidden rows and children.
  repo.statuses = { needs_you: 4, working: 2, your_turn: 3, idle: 5, stuck: 1, ended: 6, unknown: 0 };
  report.statuses = repo.statuses;
  const html = render(report);
  assert.match(html, /class="b-card s-working"/);
  assert.match(html, /class="b-row s-needs_you"/);
  const counts = '<span class="status-count s-needs_you">◆ 4 needs you</span>'
    + '<span class="status-count s-working">● 2 working</span>'
    + '<span class="status-count s-your_turn">✓ 3 done</span>'
    + '<span class="status-count s-idle">◌ 5 idle</span>'
    + '<span class="status-count s-stuck">! 1 stuck</span>'
    + '<span class="status-count s-ended">○ 6 ended</span>';
  assert.ok(html.split('</header>')[0].includes(counts));
  assert.ok(html.match(/<h3>(.*?)<\/h3>/s)[1].includes(counts));
  assert.ok(!html.includes('s-unknown'));
  repo.statuses = {};
  assert.ok(!render(report).match(/<h3>(.*?)<\/h3>/s)[1].includes('status-count'));
});

test('wire idle, ended and unknown override active rows even on collapsed headers', () => {
  for (const status of ['idle', 'ended', 'unknown', '<new-status>']) {
    const report = statusReport('your_turn', { state: 'unknown', phrase: 'done · 3 min' });
    const repo = report.repos[0];
    repo.status = status;
    repo.statuses = { idle: 2, working: 0 };
    assert.match(render(report), new RegExp(`class="b-card s-${status === '<new-status>' ? 'unknown' : status}"`));
    repo.rows[0] = { ...repo.rows[0], status: 'idle', phrase: 'idle · 22 min' };
    for (const open of [new Set(), new Set([repo.repo])]) {
      const html = render(report, { open });
      assert.match(html, /class="status-count s-idle">◌ 2 idle/);
      assert.ok(!html.includes('s-working'));
      assert.ok(!html.includes('<new-status>'));
    }
  }
});

test('missing or null repo status falls back to existing ranking and counts are not recounted', () => {
  const report = statusReport('needs_you');
  for (const status of [undefined, null]) {
    report.repos[0].status = status;
    const html = render(report);
    assert.match(html, /class="b-card s-needs_you"/);
    assert.ok(!html.includes('class="status-count'));
  }
});

test('wire family keeps ancestors in closed cards, depths and ended counts', () => {
  const report = structuredClone(multi);
  const repo = report.repos[0]; report.repos = [repo];
  const base = structuredClone(repo.rows[0]);
  const row = (id, state, depth, started_by) => ({ ...base, id, label: `Title ${id}`, state, status: state === 'busy' ? 'working' : 'ended', children: [], handoffs: [], depth, started_by });
  repo.rows = [row('p', 'finished'), row('c', 'finished', 1, 'p'), row('g', 'busy', 2, 'c'), row('other', 'finished')];
  const html = render(report);
  assert.ok(html.indexOf('data-id="p"') < html.indexOf('data-id="c"'));
  assert.ok(html.indexOf('data-id="c"') < html.indexOf('data-id="g"'));
  assert.match(html, /started by Title p/);
  assert.match(html, /role="group"/);
  assert.ok(html.includes(`aria-label="${base.harness}, Title c, ${base.phrase}, started by Title p"`));
  assert.match(html, /nest-2/);
  assert.doesNotMatch(html, /\sstyle\s*=/i);
  assert.match(html, /1 ended/);
  assert.ok(!html.includes('data-id="other"'));
});


test('family indentation caps at three without inline styles, including Codex runs and handoffs', () => {
  const report = structuredClone(multi); report.repos = [report.repos[0]];
  const repo = report.repos[0];
  const row = repo.rows[0]; row.depth = 12; row.started_by = 'p';
  row.children = [{ ...row.children[0], id: 'deep-run', harness: 'codex', phrase: 'working · 1 min', children: [] }];
  row.handoffs = [{ outcome: 'no run found' }];
  const html = render(report, { open: allOpen(report) });
  assert.doesNotMatch(html, /\sstyle\s*=/i);
  assert.match(html, /nest-3/);
  assert.doesNotMatch(html, /nest-(?:4|12|13)\b/);
  assert.match(html, /class="hand nest-3"/);
});

test('a shown descendant retains a working ancestor beyond the closed-card limit', () => {
  const report = structuredClone(multi); const repo = report.repos[0]; report.repos = [repo];
  const base = repo.rows[0];
  repo.rows = [0, 1, 2, 3].map(depth => ({ ...base, id: `d${depth}`, label: `Depth ${depth}`, depth,
    started_by: depth > 0 ? `d${depth - 1}` : undefined, state: depth === 3 ? 'waiting' : 'busy',
    status: depth === 3 ? 'needs_you' : 'working', children: [], handoffs: [] }));
  const html = render(report);
  for (let depth = 0; depth <= 3; depth++) assert.ok(html.includes(`data-id="d${depth}"`));
  assert.doesNotMatch(html, /more working/);
  assert.doesNotMatch(html, /recent/);
  assert.doesNotMatch(html, /\sstyle\s*=/i);
});

test('B7-B8 runs use nested session labels and idle runs fold without actions', () => {
  const report = structuredClone(current('multi-repo'));
  const repo = report.repos[0];
  const parent = repo.rows[0];
  parent.status = 'your_turn'; parent.state = 'idle'; parent.label = 'Parent done';
  parent.children = [
    { ...parent, id: 'working-run', harness: 'codex', label: 'step 29.11c', status: 'working', state: 'busy', phrase: 'working · 1 min', match: 'likely' },
    { ...parent, id: 'folded-run', harness: 'codex', status: 'ended', phrase: 'done 1:33am', match: 'exact', status_since: '2026-12-30T01:33:00Z' },
  ];
  repo.rows = [parent]; repo.status = 'working';
  repo.statuses = { working: 1, your_turn: 1 }; report.repos = [repo];
  const html = render(report);
  assert.match(html, /child s-working nest-1/);
  assert.match(html, /codex<\/span> · step 29\.11c<\/span><span class="likely"> · likely<\/span>/);
  assert.match(html, /1 codex run finished, last 1:33am/);
  assert.doesNotMatch(html, /data-id="folded-run"/);
  assert.match(html, /data-id="working-run"/);
});

test('Rust idle folds are consumed verbatim, last and non-actionable; open shows all', () => {
  const report = current('multi-repo');
  const repo = report.repos[0];
  report.repos = [repo];
  const base = repo.rows[0];
  repo.rows = Array.from({length: 8}, (_, i) => ({...base, id: `idle-${i}`, children: [], handoffs: [], status: 'idle', state: 'idle', folded: i >= 3 ? true : undefined}));
  const lead = {...base, id: 'lead', children: [], handoffs: [], status: 'working', state: 'busy'};
  repo.rows.unshift(lead);
  repo.status = 'working'; repo.statuses = {working: 1, idle: 8};
  const closed = render(report);
  for (let i = 0; i < 8; i++) assert.equal(closed.includes(`data-id="idle-${i}"`), i < 3);
  assert.match(closed, /class="idle-fold">5 more idle<\/div><button[^>]*>Show all<\/button><\/section>/);
  assert.match(closed, /8 idle/);
  assert.doesNotMatch(closed, /style=/);
  const opened = render(report, {open: allOpen(report)});
  for (let i = 0; i < 8; i++) assert.ok(opened.includes(`data-id="idle-${i}"`));
  assert.doesNotMatch(opened, /more idle/);
  // The renderer never re-picks, even if Rust marks a different set or none.
  repo.rows.forEach(row => { delete row.folded; });
  assert.equal((render(report).match(/data-id="idle-/g) || []).length, 8);
  for (const count of [0, 3, 4, 8]) {
    repo.rows = Array.from({length: count}, (_, i) => ({...base, id: `idle-${i}`, status: 'idle', state: 'idle', children: [], folded: i >= 3 ? true : undefined}));
    repo.rows.unshift(lead);
    const html = render(report);
    assert.equal((html.match(/data-id="idle-/g) || []).length, Math.min(3, count));
    assert.equal(html.includes('more idle'), count > 3);
  }
});

test('idle summary contributes one line to column placement and board renderer matches', () => {
  const report = current('multi-repo');
  const base = report.repos[0];
  const row = (id, extra) => ({...base.rows[0], id, children: [], handoffs: [], detail: null, ...extra});
  const make = (repo, count) => ({...base, repo, name: repo, status: 'working', statuses: {working: 1, idle: count}, rows: [
    row(`${repo}-lead`, {status: 'working', state: 'busy'}),
    ...Array.from({length: count}, (_, i) => row(`${repo}-${i}`, {status: 'idle', state: 'idle', folded: i >= 3 ? true : undefined})),
  ]});
  report.repos = [make('with-fold', 4), make('without-fold', 3), {...make('third', 0), status: null}];
  const columns = render(report, {columns: 2}).split('<div class="b-col">').slice(1);
  assert.ok(columns[0].includes('data-card="with-fold"'));
  assert.ok(!columns[0].includes('data-card="third"'));
  assert.ok(columns[1].includes('data-card="without-fold"'));
  assert.ok(columns[1].includes('data-card="third"'));
  const source = readFileSync(new URL('../app.mjs', import.meta.url), 'utf8').replaceAll('export ', '').trim();
  assert.ok(board.includes(source));
});

test('a repo with only idle sessions stays one closed line and opens to every row', () => {
  const report = current('multi-repo');
  const repo = report.repos[0];
  const base = repo.rows[0];
  report.repos = [repo];
  repo.status = 'idle'; repo.statuses = {idle: 4};
  repo.rows = Array.from({length: 4}, (_, i) => ({...base, id: `idle-${i}`, children: [], handoffs: [], status: 'idle', state: 'idle', folded: i >= 3 ? true : undefined}));
  const closed = render(report);
  assert.match(closed, /b-card s-idle quiet/);
  assert.match(closed, /aria-expanded="false"><span class="chev">▸/);
  assert.match(closed, /4 idle/);
  assert.doesNotMatch(closed, /data-id=|more idle/);
  const opened = render(report, {open: allOpen(report)});
  assert.equal((opened.match(/data-id="idle-/g) || []).length, 4);
});

test('the closed card names other hidden rows and Show less appears only when it hides something', () => {
  const report = current('multi-repo');
  const repo = report.repos[0];
  const base = repo.rows[0];
  const row = (id, status, state, extra) => ({...base, id, status, state, children: [], handoffs: [], ...extra});
  report.repos = [repo];
  repo.status = 'working'; repo.statuses = {working: 1, idle: 2};
  repo.rows = [row('w', 'working', 'busy'), row('i0', 'idle', 'idle'), row('i1', 'idle', 'idle')];
  assert.doesNotMatch(render(report), /class="more/);
  assert.doesNotMatch(render(report, {open: allOpen(report)}), /Show less/);
  repo.rows.push(row('i2', 'idle', 'idle'), row('i3', 'idle', 'idle', {folded: true}), row('e', 'ended', 'finished'));
  const closed = render(report);
  assert.match(closed, /1 more idle<\/div><button[^>]*>1 ended<\/button>/);
  assert.doesNotMatch(closed, /data-id="(i3|e)"/);
  assert.match(render(report, {open: allOpen(report)}), /Show less/);
});

test('running subagents are one quiet row under their session, above its runs, at every depth', () => {
  const report = structuredClone(current('multi-repo'));
  const repo = report.repos[0];
  const base = repo.rows[0];
  report.repos = [repo]; report.now = '2026-12-30T10:07:59.000Z';
  const run = id => ({ ...base, id, harness: 'codex', label: 'step 1.1', status: 'working', state: 'busy', match: 'exact' });
  const row = (id, extra) => ({ ...base, id, label: `Title ${id}`, status: 'working', state: 'idle', phrase: 'working · 7 min', handoffs: [], children: [run(`${id}-run`)], ...extra });
  repo.status = 'working'; repo.statuses = { working: 4 };
  repo.rows = [
    row('p', { subagents_running: { count: 4, since: '2026-12-30T10:00:30.000Z' } }),
    row('c', { depth: 1, started_by: 'p', subagents_running: { count: 1, since: '2026-12-30T08:07:59.000Z' } }),
    row('deep', { depth: 5, started_by: 'c', subagents_running: { count: 2, since: '2026-12-30T10:09:00.000Z' } }),
  ];
  for (const open of [new Set(), allOpen(report)]) {
    const html = render(report, { open });
    const order = ['data-id="p"', '4 subagents</span>', 'data-id="p-run"', 'data-id="c"', '1 subagent</span>', 'data-id="c-run"',
      'data-id="deep"', '2 subagents</span>', 'data-id="deep-run"'].map(text => html.indexOf(text));
    assert.ok(order.every((at, i) => at > (order[i - 1] ?? -1)), String(order));
    const agents = html.match(/<div class="b-row agents[^]*?<\/div>/g);
    assert.deepEqual(agents.map(item => item.match(/nest-\d/)[0]), ['nest-1', 'nest-2', 'nest-3']);
    // Same clock rule as every phrase: at least one minute, whole hours from 60.
    assert.deepEqual(agents.map(item => item.match(/class="ph">([^<]*)/)[1]), ['working · 7 min', 'working · 2 h', 'working · 1 min']);
    for (const item of agents) {
      assert.match(item, /s-working/);
      assert.doesNotMatch(item, /<button|data-id|data-copy|style=/);
    }
    assert.ok(agents[0].includes('role="group"'));
    assert.ok(agents[0].includes('aria-label="4 subagents, working · 7 min, started by Title p"'));
    assert.match(html, /● 4 working/); // the wire count, not the added rows
  }
});

test('a done session with subagents keeps its card, and the row costs one estimated line', () => {
  const report = structuredClone(current('multi-repo'));
  const base = report.repos[0];
  const make = (repo, agents) => ({ ...base, repo, name: repo, status: 'working', statuses: { working: 1 }, rows: [
    { ...base.rows[0], id: repo, status: 'working', state: 'idle', detail: null, children: [], handoffs: [],
      ...(agents ? { subagents_running: { count: 4, since: report.now } } : {}) }] });
  report.repos = [make('done', true)];
  const html = render(report);
  assert.match(html, /<section class="b-card s-working" /);
  assert.match(html, /data-id="done"/);
  const busy = { state: 'busy' };
  report.repos = [make('with', true), make('without', false), make('third', false)];
  report.repos.forEach(repo => Object.assign(repo.rows[0], busy));
  const columns = render(report, { columns: 2 }).split('<div class="b-col">').slice(1);
  assert.ok(columns[1].includes('data-card="without"') && columns[1].includes('data-card="third"'));
  // Older reports have no field and gain no row.
  assert.doesNotMatch(render(current('multi-repo')), /b-row agents/);
});

test('Hide prompts removes quoted labels and detail from visible and accessible ancestry', () => {
  const report = structuredClone(current('multi-repo'));
  const repo = report.repos[0]; report.repos = [repo];
  const base = repo.rows[0];
  repo.rows = [
    { ...base, id: 'parent', label: '“secret parent”', children: [], handoffs: [], status: 'working',
      detail: 'secret detail', subagents_running: { count: 1, since: report.now } },
    { ...base, id: 'nested', label: '“secret child”', children: [], handoffs: [], status: 'working',
      depth: 1, started_by: 'parent', detail: 'secret nested detail' },
    { ...base, id: 'title', label: 'Keep this title', children: [], handoffs: [], status: 'working' },
    { ...base, id: 'step', label: 'step 29.11g', children: [], handoffs: [], status: 'working' },
  ];
  const html = render(report, { hidePrompts: true, open: allOpen(report) });
  for (const secret of ['secret parent', 'secret child', 'secret detail', 'secret nested detail']) {
    assert.ok(!html.includes(secret), secret);
  }
  assert.match(html, /started by prompt hidden/);
  assert.match(html, /prompt hidden<\/span>/);
  assert.match(html, /Keep this title/);
  assert.match(html, /step 29.11g/);
  const visible = render(report, { open: allOpen(report) });
  assert.match(visible, /secret parent/);
  assert.match(visible, /secret nested detail/);
});

test('H9 fold names ended sessions and other legacy rows accurately', () => {
  const base = current('multi-repo');
  const repo = base.repos[0];
  const row = repo.rows[0];
  row.state = 'busy'; row.status = 'working'; row.children = [];
  repo.rows = [row, { ...row, id: 'ended', status: 'ended', state: 'finished' }];
  assert.match(render({ ...base, repos: [repo] }), />1 ended<\/button>/);
  repo.rows.push({ ...row, id: 'old-unknown', status: null, state: 'unknown' });
  assert.match(render({ ...base, repos: [repo] }), />1 ended · 1 other<\/button>/);
});
