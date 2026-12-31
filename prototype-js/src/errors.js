/**
 * Structured errors are a first-class part of LingMo.
 * Every error carries a stable machine code, a human message, an optional
 * repair hint and a source location. LLM agents can therefore self-correct
 * without parsing prose.
 */
export class LingError extends Error {
  constructor({ code = 'LING_ERROR', message, hint, loc, phase = 'eval', details } = {}) {
    super(message || code);
    this.name = 'LingError';
    this.code = code;
    this.hint = hint || null;
    this.loc = loc || null;
    this.phase = phase;
    this.details = details || null;
  }

  toJSON() {
    return {
      code: this.code,
      message: this.message,
      ...(this.hint ? { hint: this.hint } : {}),
      phase: this.phase,
      ...(this.loc
        ? {
            file: this.loc.file || null,
            line: this.loc.line,
            col: this.loc.col,
          }
        : {}),
      ...(this.details ? { details: this.details } : {}),
    };
  }
}

export function locOf(node) {
  if (!node || !node.loc) return null;
  return node.loc;
}

export function levenshtein(a, b) {
  a = String(a);
  b = String(b);
  const m = a.length;
  const n = b.length;
  if (m === 0) return n;
  if (n === 0) return m;
  let prev = new Array(n + 1);
  let curr = new Array(n + 1);
  for (let j = 0; j <= n; j++) prev[j] = j;
  for (let i = 1; i <= m; i++) {
    curr[0] = i;
    const ca = a.charCodeAt(i - 1);
    for (let j = 1; j <= n; j++) {
      const cost = ca === b.charCodeAt(j - 1) ? 0 : 1;
      curr[j] = Math.min(prev[j] + 1, curr[j - 1] + 1, prev[j - 1] + cost);
    }
    [prev, curr] = [curr, prev];
  }
  return prev[n];
}

/**
 * Return the most likely intended symbol, or null.
 */
export function suggest(name, candidates) {
  const near = [];
  const lower = String(name).toLowerCase();
  const seen = new Set();
  for (const cand of candidates) {
    if (!cand || seen.has(cand)) continue;
    seen.add(cand);
    if (cand === name) continue;
    const d = levenshtein(lower, String(cand).toLowerCase());
    if (d <= Math.max(2, Math.floor(Math.max(lower.length, String(cand).length) / 3))) {
      near.push({ cand, d });
    }
  }
  near.sort((a, b) => a.d - b.d || a.cand.localeCompare(b.cand));
  return near.length ? near[0].cand : null;
}

export function snippetFor(source, line, context = 1) {
  if (!source || !line) return '';
  const lines = String(source).split(/\r?\n/);
  const idx = Math.max(0, Math.min(lines.length - 1, line - 1));
  const from = Math.max(0, idx - context);
  const to = Math.min(lines.length - 1, idx + context);
  const width = String(to + 1).length;
  const out = [];
  for (let i = from; i <= to; i++) {
    const marker = i === idx ? '>' : ' ';
    out.push(`${marker} ${String(i + 1).padStart(width)} | ${lines[i]}`);
  }
  return out.join('\n');
}
