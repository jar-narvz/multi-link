export function reduce(state, line) {
  if (line.repos) return line;
  if (line.tick) return { ...state, now: line.tick };
  return { ...state, error: line.error };
}
export function render(report) { return JSON.stringify(report, null, 2); }
