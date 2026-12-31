/**
 * Runtime values for Ling.
 * Geometry is wrapped so the evaluator can give precise type errors
 * ("您给了截面，但这里需要实体") and keep the language independent of the
 * kernel's JavaScript classes.
 */
export class Solid {
  constructor(manifold) {
    this.kind = 'solid';
    this.manifold = manifold;
  }
}

export class Section {
  constructor(crossSection) {
    this.kind = 'section';
    this.crossSection = crossSection;
  }
}

export class Component {
  constructor({ name, params, body, closure, file, loc }) {
    this.kind = 'component';
    this.name = name;
    this.params = params;
    this.body = body;
    this.closure = closure;
    this.file = file;
    this.loc = loc;
  }
}

export function describeValue(value) {
  if (value === null || value === undefined) return '空值';
  if (typeof value === 'number') return `数字 ${formatNumber(value)}`;
  if (typeof value === 'boolean') return `布尔值 ${value}`;
  if (typeof value === 'string') return `字符串 ${JSON.stringify(value)}`;
  if (Array.isArray(value)) return `${value.length} 维向量 [${value.map(formatNumber).join(' ')}]`;
  if (value && value.kind === 'solid') return '三维实体';
  if (value && value.kind === 'section') return '二维截面';
  if (value && value.kind === 'component') return `组件 ${value.name}`;
  return typeof value;
}

export function formatNumber(n) {
  if (typeof n !== 'number') return String(n);
  if (!Number.isFinite(n)) return String(n);
  const rounded = Math.round(n * 1e6) / 1e6;
  return Object.is(rounded, -0) ? '0' : String(rounded);
}

/** Deep-clone numbers/vectors for JSON output. */
export function serializableValue(value) {
  if (value === null || value === undefined) return null;
  if (typeof value === 'number' || typeof value === 'boolean' || typeof value === 'string') {
    return value;
  }
  if (Array.isArray(value)) return value.map(serializableValue);
  if (value.kind === 'solid') return '<solid>';
  if (value.kind === 'section') return '<section>';
  if (value.kind === 'component') return `<component ${value.name}>`;
  return String(value);
}
