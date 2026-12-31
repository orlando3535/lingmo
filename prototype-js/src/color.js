const NAMED = {
  black: '#000000',
  white: '#ffffff',
  red: '#ef4444',
  orange: '#f97316',
  yellow: '#eab308',
  lime: '#84cc16',
  green: '#22c55e',
  teal: '#14b8a6',
  cyan: '#06b6d4',
  blue: '#3b82f6',
  indigo: '#6366f1',
  purple: '#a855f7',
  pink: '#ec4899',
  rose: '#f43f5e',
  brown: '#92400e',
  gray: '#6b7280',
  grey: '#6b7280',
  silver: '#c0c0c0',
  gold: '#d4af37',
  navy: '#1e3a8a',
  coral: '#ff7f50',
  ivory: '#fffff0',
};

export const DEFAULT_COLOR = '#5b8def';
export const DEFAULT_BACKGROUND = '#f4f6fb';

export function normalizeColor(input) {
  if (input === null || input === undefined) return null;
  const s = String(input).trim().toLowerCase();
  if (Object.prototype.hasOwnProperty.call(NAMED, s)) return NAMED[s];
  if (/^#([0-9a-f]{3})$/.test(s)) {
    return '#' + s[1] + s[1] + s[2] + s[2] + s[3] + s[3];
  }
  if (/^#[0-9a-f]{6}$/.test(s)) return s;
  return null;
}

export function hexToRgb(input) {
  const hex = normalizeColor(input) || DEFAULT_COLOR;
  return [
    parseInt(hex.slice(1, 3), 16),
    parseInt(hex.slice(3, 5), 16),
    parseInt(hex.slice(5, 7), 16),
  ];
}

export function colorNames() {
  return Object.keys(NAMED);
}
