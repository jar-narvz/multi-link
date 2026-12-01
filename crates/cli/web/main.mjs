import { reduce, render } from './app.mjs';
let state = {};
const events = new EventSource('/api/events');
events.onmessage = event => {
  state = reduce(state, JSON.parse(event.data));
  document.querySelector('#report').textContent = render(state);
};
