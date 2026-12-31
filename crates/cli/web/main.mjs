import { reduce, render, statusText, title } from './app.mjs';

const page = document.querySelector('#report');
const hideKey = 'multi-link.web.hidePrompts';
const openKey = 'multi-link.web.open';
let hidePrompts = false;
let open = new Set();
let state = {};
try { hidePrompts = localStorage.getItem(hideKey) === '1'; } catch { /* Storage can be disabled. */ }
try {
  const paths = JSON.parse(localStorage.getItem(openKey) || '[]');
  if (Array.isArray(paths)) open = new Set(paths.filter(path => typeof path === 'string'));
} catch { /* Invalid or unavailable storage uses the default collapsed view. */ }

// Saved one at a time: opening a card must never write this tab's old Hide prompts over another tab's.
function saveHidePrompts() {
  try {
    if (hidePrompts) localStorage.setItem(hideKey, '1');
    else localStorage.removeItem(hideKey);
  } catch { /* Preferences still work for this tab. */ }
}
function saveOpen() {
  try { localStorage.setItem(openKey, JSON.stringify([...open])); } catch { /* As above. */ }
}

function draw() {
  const focused = document.activeElement;
  const focusKey = focused?.dataset.repo;
  const focusSwitch = focused?.id === 'hide-prompts';
  const padding = getComputedStyle(page);
  const width = page.clientWidth - parseFloat(padding.paddingLeft) - parseFloat(padding.paddingRight);
  const columns = Math.max(1, Math.floor(width / 320));
  page.innerHTML = render(state, { open, hidePrompts, columns, now: Date.now() });
  // CSP forbids style attributes in generated HTML; CSSOM writes are permitted.
  page.querySelector('.b-grid')?.style.setProperty('--n', columns);
  document.title = title(state);
  if (focusSwitch) page.querySelector('#hide-prompts')?.focus();
  else if (focusKey != null) {
    [...page.querySelectorAll('[data-repo]')].find(button => button.dataset.repo === focusKey)?.focus();
  }
}

const fallback = document.querySelector('#copy-fallback');
const copyText = document.querySelector('#copy-text');
async function copyId(button) {
  const id = button.dataset.copy;
  try {
    await navigator.clipboard.writeText(id);
    button.textContent = 'Copied';
    setTimeout(() => { button.textContent = 'Copy id'; }, 1200);
  } catch {
    fallback.hidden = false;
    copyText.value = id;
    copyText.focus();
    copyText.select();
  }
}

page.addEventListener('click', event => {
  const button = event.target.closest('button');
  if (!button) return;
  if (button.dataset.copy != null) {
    void copyId(button);
    return;
  }
  if (button.id === 'hide-prompts') {
    hidePrompts = !hidePrompts;
    saveHidePrompts();
  } else if (button.dataset.repo != null) {
    const path = button.dataset.repo;
    if (open.has(path)) open.delete(path);
    else open.add(path);
    saveOpen();
  } else return;
  draw();
});
// `storage` fires only in the other tabs; a null key means storage was cleared.
window.addEventListener('storage', event => {
  if (event.key !== hideKey && event.key !== null) return;
  hidePrompts = event.key === hideKey && event.newValue === '1';
  draw();
});
document.querySelector('#close-copy').addEventListener('click', () => {
  fallback.hidden = true;
  page.querySelector('[data-copy]')?.focus();
});
window.addEventListener('resize', draw);
setInterval(() => {
  const text = page.querySelector('#status-text');
  if (text) text.textContent = statusText(state, Date.now());
}, 1000);

const events = new EventSource('/api/events');
events.addEventListener('message', event => {
  state = reduce(state, JSON.parse(event.data), Date.now());
  draw();
});
events.addEventListener('error', () => {
  state = reduce(state, { reconnecting: true });
  draw();
});
draw();
