// Pure report presentation. The browser supplies clock time and persisted preferences.
const esc = value => String(value ?? '').replace(/[&<>"']/g, character => ({
  '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
}[character]));
const active = row => ['busy', 'waiting', 'stale'].includes(row.state) || pinned(row) || row.status === 'working' || row.subagents_running != null || (row.children || []).some(child => child.status != null && active(child));
const pinned = row => ['needs_you', 'your_turn', 'stuck'].includes(row.status);
const statuses = ['needs_you', 'stuck', 'your_turn', 'working', 'idle', 'unknown', 'ended'];
const presentationStatus = row => row.status == null ? null : statuses.includes(row.status) ? row.status : 'unknown';
const statusMark = { needs_you: '◆', your_turn: '✓', idle: '◌', working: '●', stuck: '!', ended: '○', unknown: '?' };
const statusWord = { needs_you: 'needs you', your_turn: 'done', idle: 'idle', working: 'working', stuck: 'stuck', ended: 'ended', unknown: 'unknown' };

function cardStatus(rows) {
  return statuses.find(status => rows.some(row => presentationStatus(row) === status)) ?? null;
}
// Rust counts the full box list, including folded idle sessions but excluding folded runs.
function statusCounts(counts) {
  return ['needs_you', 'working', 'your_turn', 'idle', 'stuck', 'ended', 'unknown']
    .filter(status => counts[status] > 0)
    .map(status => `<span class="status-count s-${status}">${statusMark[status]} ${esc(counts[status])} ${statusWord[status]}</span>`).join('');
}

// Old reports used the previous completion wording in their generated phrase.
function phrase(row) {
  return String(row.phrase ?? '').replace(/done · your turn/g, 'done').replace(/\byour turn\b/g, 'done');
}

function statusSymbol(status) {
  return `<span class="sym s-${status}" aria-hidden="true">${statusMark[status]}</span>`;
}

export function reduce(state, line, receivedAt = state.receivedAt) {
  if (Array.isArray(line.repos)) {
    return { ...line, receivedAt, connection: 'live', error: null };
  }
  if (line.reconnecting) return { ...state, connection: 'reconnecting' };
  if (line.tick) {
    return { ...state, now: line.tick, receivedAt, connection: 'live', error: null };
  }
  if (line.error != null || line.starting) {
    const error = line.starting ? 'starting' : line.error;
    return { ...state, receivedAt, error, connection: error === 'starting' ? 'starting' : 'error' };
  }
  return state;
}

export function title(report) {
  const waiting = report.statuses?.needs_you ?? report.waiting;
  return waiting > 0 ? `(${waiting}) multi-link` : 'multi-link';
}

export function statusText(state, now = state.receivedAt) {
  if (state.connection === 'reconnecting') return 'reconnecting…';
  if (state.connection === 'error') return state.error;
  if (!state.repos || state.connection === 'starting') return 'starting…';
  return `checked ${Math.max(0, Math.floor((now - state.receivedAt) / 1000)) || 0}s ago`;
}

// Greedy shortest-column placement, preserving report order within each column.
export function place(heights, n) {
  const columns = Array.from({ length: n }, () => []);
  const used = new Array(n).fill(0);
  heights.forEach((height, index) => {
    const column = used.indexOf(Math.min(...used));
    columns[column].push(index);
    used[column] += height;
  });
  return columns;
}

function symbol(state, harness) {
  const mark = { busy: '●', waiting: '◆', stale: '◆', idle: '○', finished: '✓' }[state] || '·';
  const tint = state === 'busy' ? (harness === 'claude' ? 'claude' : 'codex')
    : ({ waiting: 'warn', stale: 'stale', finished: 'ok' }[state] || 'dim');
  return `<span class="sym t-${tint}" aria-hidden="true">${mark}</span>`;
}

function stepText(step) {
  return step ? `step ${esc(step.id)}${step.title ? ` ${esc(step.title)}` : ''}${step.more ? ` +${step.more}` : ''}` : '';
}

function visibleLabel(row, hidePrompts) {
  return hidePrompts && /^“[\s\S]*”$/.test(row.label ?? '') ? 'prompt hidden' : row.label;
}

function rowHtml(row, child, hidePrompts, depth = row.depth ?? 0, ancestry = '') {
  const status = presentationStatus(row);
  const tool = `<span class="h-${row.harness === 'claude' ? 'claude' : row.harness === 'codex' ? 'codex' : 'unknown'}">${esc(row.harness)}</span>`;
  const detail = !hidePrompts && status != null && row.detail ? `<span class="detail">“${esc(row.detail)}”</span>` : '';
  const label = child && status == null ? `└ ${tool} · ${esc(row.match === 'heuristic' ? 'likely' : row.match)}`
    : child && ['heuristic', 'likely'].includes(row.match)
      ? `<span class="cut">${tool} · ${esc(visibleLabel(row, hidePrompts))}</span><span class="likely"> · likely</span>`
      : `${tool} · ${esc(visibleLabel(row, hidePrompts))}`;
  const prompt = hidePrompts ? '' : row.harness === 'codex' && row.said != null
    ? `<span class="said">said: ${esc(row.said)}</span>`
    : `<span class="ask">“${esc(row.asked)}”</span>`;
  const nested = depth > 0 ? ` nest-${Math.min(3, depth)}` : '';
  const description = [row.harness, visibleLabel(row, hidePrompts), phrase(row), hidePrompts ? null : row.detail, ancestry].filter(Boolean).join(', ');
  const context = ancestry ? ` role="group" title="${esc(description)}" aria-label="${esc(description)}"` : '';
  return `<div class="b-row${child ? ' child' : ''}${status == null ? '' : ` s-${status}`}${nested}" data-id="${esc(row.id)}"${context}>${depth > 0 && (!child || status != null) ? '<span class="ancestry" aria-hidden="true">└</span>' : ''}${status == null ? symbol(row.state, row.harness) : statusSymbol(status)}<span class="lab${child && status == null ? ' t-dim' : ''}">${label}</span><button type="button" class="copy" data-copy="${esc(row.id)}" title="${esc(row.id)}">Copy id</button><span class="ph">${esc(phrase(row))}</span>${detail}${prompt}</div>`;
}

// One line about the session above it, not a session: no id, copy button or count.
function subagentsHtml(row, now, hidePrompts) {
  const running = row.subagents_running;
  if (running == null) return '';
  const minutes = Math.max(1, Math.floor((Date.parse(now) - Date.parse(running.since)) / 60000) || 1);
  const words = `${running.count} subagent${running.count === 1 ? '' : 's'}`;
  const age = `working · ${minutes >= 60 ? `${Math.floor(minutes / 60)} h` : `${minutes} min`}`;
  const description = `${words}, ${age}, started by ${visibleLabel(row, hidePrompts)}`;
  return `<div class="b-row agents s-working nest-${Math.min(3, (row.depth ?? 0) + 1)}" role="group" title="${esc(description)}" aria-label="${esc(description)}"><span class="ancestry" aria-hidden="true">└</span>${statusSymbol('working')}<span class="lab">${esc(words)}</span><span class="ph">${esc(age)}</span></div>`;
}

function card(repo, open, hidePrompts, now) {
  const isOpen = open.has(repo.repo);
  const status = repo.status == null ? cardStatus(repo.rows) : presentationStatus(repo);
  const counts = repo.statuses == null ? '' : `<span class="tier repo-counts">${statusCounts(repo.statuses)}</span>`;
  const appearance = status == null ? null : `s-${status}`;
  const hasActive = repo.rows.some(active);
  const toggle = `data-repo="${esc(repo.repo)}" aria-expanded="${isOpen}"`;
  if (!hasActive && !isOpen) {
    const count = repo.rows.length;
    return { lines: 1, html: `<section class="b-card ${appearance ?? 'other'} quiet" data-card="${esc(repo.repo)}"><button type="button" class="qhead" ${toggle}><span class="chev">▸</span><span class="repo-name">${status == null ? '' : statusSymbol(status) + ' '}${esc(repo.name)}</span><span class="stp">${count} ${count === 1 ? 'session' : 'sessions'} · ${esc(phrase(repo.rows[0] ?? {}))}</span>${counts}</button></section>` };
  }
  const working = repo.rows.filter(row => row.state === 'busy');
  const kept = new Set(working.slice(0, 2));
  // The wire supplies preorder and depth. Retain the preceding ancestor stack
  // when a collapsed card shows a descendant; never sort or build a tree here.
  const selected = new Set(repo.rows.filter(row => (row.status != null && row.status !== 'ended' ? row.folded !== true : row.state === 'waiting' || row.state === 'stale' || pinned(row) || kept.has(row) || (row.children || []).some(child => child.status != null && active(child)))));
  const ancestors = [];
  for (const row of repo.rows) {
    ancestors.length = Math.min(ancestors.length, row.depth ?? 0);
    if (selected.has(row)) for (const ancestor of ancestors) selected.add(ancestor);
    ancestors.push(row);
  }
  // `selected` is the closed card; an open one shows every row.
  const shown = isOpen ? repo.rows : repo.rows.filter(row => selected.has(row));
  const moreWorking = working.filter(row => !selected.has(row)).length;
  const hidden = repo.rows.filter(row => row.folded !== true && !active(row) && !selected.has(row));
  const ended = hidden.filter(row => row.status === 'ended' || (row.status == null && row.state === 'finished')).length;
  const other = hidden.length - ended;
  const label = [moreWorking ? `+${moreWorking} more working` : '', ended ? `${ended} ended` : '', other ? `${other} other` : ''].filter(Boolean).join(' · ');
  const idleCount = isOpen ? 0 : repo.rows.filter(row => row.folded === true).length;
  const idleFold = idleCount ? `<div class="idle-fold">${idleCount} more idle</div>` : '';
  const button = !hasActive ? '' : isOpen
    ? repo.rows.length === selected.size ? '' : `<button type="button" class="more" ${toggle}>Show less</button>`
    : label || idleCount ? `<button type="button" class="more${moreWorking ? ' running' : ''}" ${toggle}>${moreWorking ? (status == null ? symbol('busy', 'claude') : statusSymbol('working')) : ''}${label || 'Show all'}</button>` : '';
  const tier = repo.statuses != null ? counts : status != null ? `<span class="tier s-${status}">${statusWord[status]}</span>` : repo.tier === 'waiting' ? '<span class="tier t-warn">◆ waiting</span>'
    : !working.length && repo.rows.some(row => row.state === 'stale')
      ? '<span class="tier t-stale">◆ stale</span>'
      : '<span class="tier t-dim">working</span>';
  const header = hasActive ? `<h3><span class="repo-name">${status == null ? '' : statusSymbol(status) + ' '}${esc(repo.name)}</span><span class="stp">${stepText(repo.step)}</span>${tier}</h3>`
    : `<button type="button" class="qhead" ${toggle}><span class="chev">▾</span><span class="repo-name">${status == null ? '' : statusSymbol(status) + ' '}${esc(repo.name)}</span>${counts}</button>`;
  let lines = 1 + (button ? 1 : 0) + (idleFold ? 1 : 0);
  const rows = shown.map(row => {
    const finished = (row.children || []).filter(child => child.status === 'ended' && child.harness === 'codex');
    const children = (row.children || []).filter(child => !finished.includes(child));
    const latest = finished.length === 1 ? finished[0] : finished.every(child => child.status_since != null)
      ? finished.reduce((a, b) => a.status_since > b.status_since ? a : b, finished[0]) : null;
    const clock = /^done ([1-9]|1[0-2]):[0-5][0-9](am|pm)$/.test(latest?.phrase ?? '') ? `, last ${latest.phrase.slice(5)}` : '';
    const likely = finished.filter(child => ['heuristic', 'likely'].includes(child.match)).length;
    const fold = finished.length ? `<div class="hand${row.depth > 0 ? ` nest-${Math.min(3, row.depth)}` : ''}">${finished.length} codex run${finished.length === 1 ? '' : 's'} finished${likely ? ` (${likely} likely)` : ''}${clock}</div>` : '';
    const handoffs = row.handoffs || [];
    const agents = subagentsHtml(row, now, hidePrompts);
    lines += (fold ? 1 : 0) + (agents ? 1 : 0) + (1 + children.length) * (hidePrompts ? 2 : 3) + handoffs.length
      + (hidePrompts ? 0 : [row, ...children].filter(item => presentationStatus(item) != null && item.detail).length);
    const parent = repo.rows.find(parent => parent.id === row.started_by);
    const ancestry = parent ? `started by ${visibleLabel(parent, hidePrompts)}` : '';
    return rowHtml(row, false, hidePrompts, row.depth ?? 0, ancestry) + agents + children.map(child => rowHtml(child, true, hidePrompts, (child.status != null || row.depth > 0) ? (row.depth ?? 0) + 1 : 0)).join('') + fold
      + handoffs.map(hand => `<div class="hand${row.depth > 0 ? ` nest-${Math.min(3, row.depth)}` : ''}">⚠ hand-off: ${esc(hand.outcome)}</div>`).join('');
  }).join('');
  const tierClass = repo.tier === 'waiting' ? 'waiting' : hasActive ? 'busy' : 'other';
  return { lines, html: `<section class="b-card ${appearance ?? tierClass}" data-card="${esc(repo.repo)}">${header}${rows}${idleFold}${button}</section>` };
}

export function render(report, { open = new Set(), hidePrompts = false, columns = 1, now = report.receivedAt } = {}) {
  const repos = report.repos || [];
  const cards = repos.map(repo => card(repo, open, hidePrompts, report.now));
  const grid = `<div class="b-grid">${place(cards.map(card => card.lines), columns).map(column => `<div class="b-col">${column.map(index => cards[index].html).join('')}</div>`).join('')}</div>`;
  const connection = report.connection === 'reconnecting' ? 'recon' : report.connection === 'error' ? 'err' : '';
  const banner = connection === 'recon' ? '<div class="banner recon">Lost the connection to multi-link web. Retrying… The rows below are from before.</div>'
    : connection === 'err' ? `<div class="banner">${esc(report.error)} · Showing the last good data.</div>` : '';
  const body = cards.length ? grid : report.repos
    ? '<div class="empty"><b>No recent sessions</b>Finished ones hide after 60 minutes. Ones that need you or are working stay.</div>'
    : '<div class="empty">Starting…</div>';
  return `<header class="top"><h1 class="brand">multi-link</h1>${report.statuses != null ? statusCounts(report.statuses)
    : `${report.waiting ? `<span class="pill warn">${esc(report.waiting)} waiting</span>` : ''}<span class="pill ${report.running ? 'run' : 't-dim'}">${report.running ? 'running' : 'nothing running'}</span>`}<button type="button" class="sw" id="hide-prompts" role="switch" aria-checked="${hidePrompts}"><span class="knob" aria-hidden="true"></span>Hide prompts</button><span class="status ${connection}" role="status"><span class="dot" aria-hidden="true"></span><span id="status-text">${esc(statusText(report, now))}</span></span></header>${banner}${body}<footer class="footer"><span>${repos.length} repos · finished sessions hide after 60 min</span><span>read-only</span></footer>`;
}
