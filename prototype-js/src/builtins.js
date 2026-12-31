import { LingError } from './errors.js';
import { Manifold, CrossSection, CIRCULAR_DEFAULT } from './kernel.js';
import { Solid, Section, describeValue } from './values.js';
import { normalizeColor, colorNames } from './color.js';

/* ------------------------------------------------------------------ *
 * Error / validation helpers
 * ------------------------------------------------------------------ */

function fail(code, message, hint) {
  throw new LingError({ code, message, hint });
}

function typeError(what, got, expected) {
  return new LingError({
    code: 'TYPE_ERROR',
    message: `${what} 的类型不对：需要${expected}，但得到${describeValue(got)}。`,
    hint: `请检查该参数，或查阅手册中 ${what} 的类型说明。`,
  });
}

function num(value, what, { min, max, exclusiveMin, exclusiveMax, integer } = {}) {
  if (typeof value !== 'number' || !Number.isFinite(value)) throw typeError(what, value, '有限数字');
  if (integer && !Number.isInteger(value)) {
    fail('VALUE_RANGE', `${what} 必须是整数，得到 ${value}。`, '请改成整数。');
  }
  if (exclusiveMin !== undefined && !(value > exclusiveMin)) {
    fail('VALUE_RANGE', `${what} 必须大于 ${exclusiveMin}，得到 ${value}。`, '请使用正数。');
  }
  if (min !== undefined && value < min) {
    fail('VALUE_RANGE', `${what} 不能小于 ${min}，得到 ${value}。`, '请调整该参数。');
  }
  if (exclusiveMax !== undefined && !(value < exclusiveMax)) {
    fail('VALUE_RANGE', `${what} 必须小于 ${exclusiveMax}，得到 ${value}。`, '请调整该参数。');
  }
  if (max !== undefined && value > max) {
    fail('VALUE_RANGE', `${what} 不能大于 ${max}，得到 ${value}。`, '请调整该参数。');
  }
  return value;
}

function bool(value, what) {
  if (typeof value !== 'boolean') throw typeError(what, value, '布尔值 true/false');
  return value;
}

function vec(value, dims, what) {
  if (!Array.isArray(value) || value.length !== dims) {
    fail(
      'TYPE_ERROR',
      `${what} 需要长度为 ${dims} 的向量，例如 [${Array.from({ length: dims }, (_, i) => (i === 0 ? 'x' : i === 1 ? 'y' : 'z')).join(' ')}]；得到${describeValue(value)}。`,
    );
  }
  value.forEach((n, i) => num(n, `${what}[${i}]`));
  return value;
}

function geometry(value, what) {
  if (!value || (value.kind !== 'solid' && value.kind !== 'section')) {
    throw typeError(what, value, '几何体（实体或截面）');
  }
  return value;
}

function solidOf(value, what) {
  if (!value || value.kind !== 'solid') throw typeError(what, value, '三维实体');
  return value;
}

function sectionOf(value, what) {
  if (!value || value.kind !== 'section') throw typeError(what, value, '二维截面（square/circle/poly）');
  return value;
}

function unknownKw(kw, allowed, op) {
  for (const key of kw.keys()) {
    if (!allowed.includes(key)) {
      fail(
        'UNKNOWN_KEYWORD',
        `${op} 不认识关键字 :${key}。`,
        allowed.length ? `可用关键字：${allowed.map((k) => ':' + k).join(' ')}。` : `${op} 不接受关键字参数。`,
      );
    }
  }
}

function pick(kw, aliases, fallback, op) {
  let hit = null;
  for (const name of aliases) {
    if (kw.has(name)) {
      if (hit !== null) {
        fail('DUPLICATE_ARG', `${op} 的参数重复：:${hit} 与 :${name} 含义相同。`, '只保留一个。');
      }
      hit = name;
    }
  }
  return hit === null ? fallback : kw.get(hit);
}

function sizeArg(args, dims, op) {
  const fromKw = pick(args.kw, ['size'], undefined, op);
  if (fromKw !== undefined) {
    if (args.pos.length) {
      fail('DUPLICATE_ARG', `${op} 同时给出了位置尺寸和 :size。`, '只保留一种写法。');
    }
    return vec(fromKw, dims, `${op} 的 size`);
  }
  if (args.pos.length === 1) return vec(args.pos[0], dims, `${op} 的 size`);
  if (args.pos.length === dims) {
    return args.pos.map((v, i) => num(v, `${op} 的 size[${i}]`));
  }
  fail(
    'ARG_COUNT',
    `${op} 需要尺寸：可以写成 (${op} [${Array.from({ length: dims }, (_, i) => (i === 0 ? 'x' : i === 1 ? 'y' : 'z')).join(' ')}])，或 ${dims} 个数字。`,
  );
}

function segArg(value, what, fallback = CIRCULAR_DEFAULT, min = 3, max = 512) {
  const n = value === undefined ? fallback : num(value, what, { integer: true, min, max });
  return n;
}

function vecOrNumberScale(value, dims, what) {
  if (typeof value === 'number') {
    const s = num(value, what, { exclusiveMin: 0 });
    return Array.from({ length: dims }, () => s);
  }
  const v = vec(value, dims, what);
  v.forEach((x, i) => num(x, `${what}[${i}]`, { exclusiveMin: 0 }));
  return v;
}

function boolOf(value, what, fallback = false) {
  return value === undefined ? fallback : bool(value, what);
}

const JOIN_TYPES = {
  round: 'Round',
  miter: 'Miter',
  bevel: 'Bevel',
  square: 'Square',
};

function joinArg(kw, fallback = 'Round') {
  const v = pick(kw, ['join'], undefined, 'offset');
  if (v === undefined) return fallback;
  if (typeof v !== 'string') throw typeError('offset 的 join', v, '字符串 round/miter/bevel/square');
  const type = JOIN_TYPES[v.toLowerCase()];
  if (!type) {
    fail('VALUE_RANGE', `offset 的 join 类型无效：'${v}'。`, '可用：round、miter、bevel、square。');
  }
  return type;
}

function divideByZero() {
  fail('DIVISION_BY_ZERO', '除数不能为 0。', '请检查分母表达式，或为参数加一个下限。');
}

function collectNumbers(values, op, minArgs = 1) {
  if (values.length < minArgs) fail('ARG_COUNT', `${op} 至少需要 ${minArgs} 个参数。`);
  for (const v of values) {
    if (typeof v !== 'number' || !Number.isFinite(v)) throw typeError(`${op} 的参数`, v, '有限数字');
  }
  return values;
}

/* ------------------------------------------------------------------ *
 * Registry
 * ------------------------------------------------------------------ */

const registry = new Map();

function add(name, group, sig, desc, fn, extra = {}) {
  registry.set(name, { name, group, sig, desc, fn, ...extra });
}

/* ------------------------------------------------------------------ *
 * Arithmetic & comparison
 * ------------------------------------------------------------------ */

function arithmeticVector(op, values) {
  const allNumbers = values.every((v) => typeof v === 'number');
  if (allNumbers) {
    for (const v of values) num(v, `${op} 的参数`);
    return null;
  }
  const allVectors = values.every((v) => Array.isArray(v));
  if (!allVectors) {
    fail('TYPE_ERROR', `${op} 不能混合数字和向量。`, '请让所有参数都是数字，或都是同维向量。');
  }
  const len = values[0].length;
  if (!values.every((v) => v.length === len)) {
    fail('TYPE_ERROR', `${op} 的向量维度不一致。`, '请使用相同维度的向量。');
  }
  return values;
}

function addFn(args) {
  const vals = collectNumbers(args.pos, '+', 1);
  const vecs = arithmeticVector('+', args.pos);
  if (vecs) {
    const len = vecs[0].length;
    const out = Array.from({ length: len }, (_, i) => vecs.reduce((s, v) => s + v[i], 0));
    return out;
  }
  return vals.reduce((s, v) => s + v, 0);
}

function subFn(args) {
  if (!args.pos.length) fail('ARG_COUNT', '- 至少需要 1 个参数。');
  const vecs = arithmeticVector('-', args.pos);
  if (vecs) {
    const len = vecs[0].length;
    if (vecs.length === 1) return vecs[0].map((x) => -x);
    return Array.from({ length: len }, (_, i) => vecs.slice(1).reduce((s, v) => s - v[i], vecs[0][i]));
  }
  collectNumbers(args.pos, '-', 1);
  if (args.pos.length === 1) return -args.pos[0];
  return args.pos.slice(1).reduce((s, v) => s - v, args.pos[0]);
}

function mulFn(args) {
  if (!args.pos.length) fail('ARG_COUNT', '* 至少需要 1 个参数。');
  let result = args.pos[0];
  for (let i = 1; i < args.pos.length; i++) {
    const b = args.pos[i];
    if (typeof result === 'number' && typeof b === 'number') {
      num(result, '* 的参数');
      num(b, '* 的参数');
      result = result * b;
    } else if (typeof result === 'number' && Array.isArray(b)) {
      num(result, '* 的参数');
      result = b.map((x, k) => {
        num(x, `* 的向量[${k}]`);
        return x * result;
      });
    } else if (Array.isArray(result) && typeof b === 'number') {
      num(b, '* 的参数');
      result = result.map((x, k) => {
        num(x, `* 的向量[${k}]`);
        return x * b;
      });
    } else if (Array.isArray(result) && Array.isArray(b)) {
      fail('TYPE_ERROR', '两个向量不能直接相乘。', '需要标量乘法用 (* 2 [x y z])；点积用 (dot a b)，叉积用 (cross a b)。');
    } else {
      throw typeError('* 的参数', b, '数字或向量');
    }
  }
  return result;
}

function divFn(args) {
  if (args.pos.length < 2) fail('ARG_COUNT', '/ 至少需要 2 个参数。');
  let result = args.pos[0];
  for (let i = 1; i < args.pos.length; i++) {
    const b = args.pos[i];
    if (typeof b === 'number' && b === 0) divideByZero();
    if (typeof result === 'number' && typeof b === 'number') {
      result = result / b;
    } else if (Array.isArray(result) && typeof b === 'number') {
      if (b === 0) divideByZero();
      result = result.map((x, k) => {
        num(x, `/ 的向量[${k}]`);
        return x / b;
      });
    } else {
      fail('TYPE_ERROR', '除法只支持数字/数字或向量/数字。', '例如 (/ w 2) 或 (/ [x y z] 2)。');
    }
  }
  return result;
}

function binaryNum(name, fn) {
  return (args) => {
    if (args.pos.length !== 2) fail('ARG_COUNT', `${name} 需要 2 个数字参数。`);
    const a = num(args.pos[0], `${name} 的第一个参数`);
    const b = num(args.pos[1], `${name} 的第二个参数`);
    return fn(a, b);
  };
}

function unaryNum(name, fn) {
  return (args) => {
    if (args.pos.length !== 1) fail('ARG_COUNT', `${name} 需要 1 个数字参数。`);
    return fn(num(args.pos[0], `${name} 的参数`));
  };
}

function compareFn(op, fn) {
  return (args) => {
    if (args.pos.length < 2) fail('ARG_COUNT', `${op} 至少需要 2 个值。`);
    if (args.pos.every((v) => typeof v === 'number')) {
      for (let i = 1; i < args.pos.length; i++) {
        if (!fn(args.pos[i - 1], args.pos[i])) return false;
      }
      return true;
    }
    if (args.pos.length !== 2) fail('TYPE_ERROR', `${op} 比较字符串或向量时只能接受两个参数。`);
    const [a, b] = args.pos;
    if (Array.isArray(a) && Array.isArray(b) && a.length === b.length) {
      return fn(a[0], b[0]) && fn(a[1], b[1]);
    }
    if (typeof a === 'number' && typeof b === 'number') return fn(a, b);
    fail('TYPE_ERROR', `${op} 不支持这些类型：${describeValue(a)} 与 ${describeValue(b)}。`);
  };
}

/* ------------------------------------------------------------------ *
 * Vectors
 * ------------------------------------------------------------------ */

function vectorArgs(args, op, dims) {
  if (args.pos.length !== 2) fail('ARG_COUNT', `${op} 需要 2 个向量。`);
  return [vec(args.pos[0], args.pos[0]?.length ?? dims, `${op} 的第一个参数`), vec(args.pos[1], args.pos[1]?.length ?? dims, `${op} 的第二个参数`)];
}

/* ------------------------------------------------------------------ *
 * Geometry basics
 * ------------------------------------------------------------------ */

add(
  'box',
  'shape',
  '(box [x y z] :center false)',
  '长方体。默认范围 0..x, 0..y, 0..z；:center true 时以原点为中心。',
  (args) => {
    unknownKw(args.kw, ['size', 'center'], 'box');
    const size = sizeArg(args, 3, 'box');
    size.forEach((v, i) => num(v, `box 的 size[${i}]`, { exclusiveMin: 0 }));
    const center = boolOf(pick(args.kw, ['center'], undefined, 'box'), 'box 的 center');
    return new Solid(Manifold.cube(size, center));
  },
);
registry.get('box').aliases = ['cube'];

add(
  'square',
  'profile',
  '(square [w h] :center false)',
  '二维矩形截面。默认从原点向 +X/+Y 展开；:center true 时居中。',
  (args) => {
    unknownKw(args.kw, ['size', 'center'], 'square');
    const size = sizeArg(args, 2, 'square');
    size.forEach((v, i) => num(v, `square 的 size[${i}]`, { exclusiveMin: 0 }));
    const center = boolOf(pick(args.kw, ['center'], undefined, 'square'), 'square 的 center');
    return new Section(CrossSection.square(size, center));
  },
);

add(
  'cylinder',
  'shape',
  '(cylinder h r :r2 r :seg 64 :center false) 或 (cylinder h r r2)',
  '圆柱/圆台，沿 +Z 轴，默认底面在 z=0。:r2 可指定顶部半径形成圆台。',
  (args) => {
    unknownKw(args.kw, ['h', 'height', 'r', 'radius', 'r1', 'r2', 'seg', 'center'], 'cylinder');
    let h;
    let r;
    let r2;
    let center = false;
    if (args.pos.length >= 1) h = args.pos[0];
    if (args.pos.length >= 2) r = args.pos[1];
    if (args.pos.length >= 3) r2 = args.pos[2];
    if (args.pos.length > 3) fail('ARG_COUNT', 'cylinder 最多接受 3 个位置参数：h, r, r2。', '用 :center true 设置居中，用 :seg 设置段数。');
    const kh = pick(args.kw, ['h', 'height'], undefined, 'cylinder');
    if (kh !== undefined) {
      if (args.pos.length >= 1) fail('DUPLICATE_ARG', 'cylinder 同时给出了位置高度和 :h。', '只保留一种写法。');
      h = kh;
    }
    const kr = pick(args.kw, ['r', 'radius'], undefined, 'cylinder');
    const kr1 = pick(args.kw, ['r1'], undefined, 'cylinder');
    if (kr !== undefined && kr1 !== undefined) fail('DUPLICATE_ARG', 'cylinder 同时给出了 :r 和 :r1。', '只保留一个。');
    const krUsed = kr !== undefined ? kr : kr1;
    if (krUsed !== undefined) {
      if (args.pos.length >= 2) fail('DUPLICATE_ARG', 'cylinder 同时给出了位置半径和 :r。', '只保留一种写法。');
      r = krUsed;
    }
    const kr2 = pick(args.kw, ['r2'], undefined, 'cylinder');
    if (kr2 !== undefined) {
      if (args.pos.length >= 3) fail('DUPLICATE_ARG', 'cylinder 同时给出了位置 r2 和 :r2。', '只保留一种写法。');
      r2 = kr2;
    }
    center = boolOf(pick(args.kw, ['center'], undefined, 'cylinder'), 'cylinder 的 center');
    h = num(h, 'cylinder 的 h', { exclusiveMin: 0 });
    r = num(r, 'cylinder 的 r', { exclusiveMin: 0 });
    if (r2 !== undefined) r2 = num(r2, 'cylinder 的 r2', { min: 0 });
    else r2 = r;
    if (r === 0 && r2 === 0) fail('VALUE_RANGE', 'cylinder 的底半径和顶半径不能同时为 0。');
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'cylinder'), 'cylinder 的 seg');
    return new Solid(Manifold.cylinder(h, r, r2, seg, center));
  },
);

add(
  'cone',
  'shape',
  '(cone h r1 r2 :seg 64 :center false)',
  '圆台：底半径 r1、顶半径 r2，沿 +Z 轴。等同于 cylinder 的两半径形式。',
  (args) => {
    unknownKw(args.kw, ['h', 'height', 'r', 'radius', 'r1', 'r2', 'seg', 'center'], 'cone');
    let h = args.pos[0];
    let r1 = args.pos[1];
    let r2 = args.pos[2];
    if (args.pos.length > 3) fail('ARG_COUNT', 'cone 最多接受 3 个位置参数：h, r1, r2。');
    const kh = pick(args.kw, ['h', 'height'], undefined, 'cone');
    if (kh !== undefined) {
      if (h !== undefined) fail('DUPLICATE_ARG', 'cone 同时给出了位置高度和 :h。');
      h = kh;
    }
    const kr1 = pick(args.kw, ['r1', 'r', 'radius'], undefined, 'cone');
    if (kr1 !== undefined) {
      if (r1 !== undefined) fail('DUPLICATE_ARG', 'cone 同时给出了位置 r1 和 :r1。');
      r1 = kr1;
    }
    const kr2 = pick(args.kw, ['r2'], undefined, 'cone');
    if (kr2 !== undefined) {
      if (r2 !== undefined) fail('DUPLICATE_ARG', 'cone 同时给出了位置 r2 和 :r2。');
      r2 = kr2;
    }
    h = num(h, 'cone 的 h', { exclusiveMin: 0 });
    r1 = num(r1, 'cone 的 r1', { min: 0 });
    r2 = num(r2 === undefined ? 0 : r2, 'cone 的 r2', { min: 0 });
    if (r1 === 0 && r2 === 0) fail('VALUE_RANGE', 'cone 的 r1 和 r2 不能同时为 0。');
    const center = boolOf(pick(args.kw, ['center'], undefined, 'cone'), 'cone 的 center');
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'cone'), 'cone 的 seg');
    return new Solid(Manifold.cylinder(h, r1, r2, seg, center));
  },
);

add(
  'sphere',
  'shape',
  '(sphere r :seg 64)',
  '球体，以原点为中心。seg 越大越圆滑，但计算/文件也越大。',
  (args) => {
    unknownKw(args.kw, ['r', 'radius', 'seg'], 'sphere');
    let r = args.pos[0];
    if (args.pos.length > 1) fail('ARG_COUNT', 'sphere 只需要 1 个位置参数：r。');
    const kr = pick(args.kw, ['r', 'radius'], undefined, 'sphere');
    if (kr !== undefined) {
      if (r !== undefined) fail('DUPLICATE_ARG', 'sphere 同时给出了位置 r 和 :r。');
      r = kr;
    }
    r = num(r, 'sphere 的 r', { exclusiveMin: 0 });
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'sphere'), 'sphere 的 seg');
    return new Solid(Manifold.sphere(r, seg));
  },
);

add(
  'torus',
  'shape',
  '(torus :r 20 :r2 4 :seg 64)',
  '圆环体（甜甜圈），位于 XY 平面，:r 为主半径，:r2 为管半径（必须小于 :r）。',
  (args) => {
    unknownKw(args.kw, ['r', 'r2', 'seg', 'center'], 'torus');
    if (args.pos.length) fail('ARG_COUNT', 'torus 请使用关键字参数：:r、:r2、:seg。');
    const r = num(pick(args.kw, ['r'], undefined, 'torus') ?? 20, 'torus 的 r', { exclusiveMin: 0 });
    const r2 = num(pick(args.kw, ['r2'], undefined, 'torus') ?? 4, 'torus 的 r2', { exclusiveMin: 0 });
    if (!(r > r2)) fail('VALUE_RANGE', 'torus 需要 r > r2，否则截面会穿过旋转轴。', '增大主半径或减小管半径。');
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'torus'), 'torus 的 seg');
    const profile = CrossSection.circle(r2, seg).translate([r, 0]);
    return new Solid(profile.revolve(seg, 360));
  },
);

add(
  'circle',
  'profile',
  '(circle r :seg 64)',
  '二维圆形截面，以原点为中心。通常配合 extrude 使用。',
  (args) => {
    unknownKw(args.kw, ['r', 'radius', 'seg'], 'circle');
    let r = args.pos[0];
    if (args.pos.length > 1) fail('ARG_COUNT', 'circle 只需要 1 个位置参数：r。');
    const kr = pick(args.kw, ['r', 'radius'], undefined, 'circle');
    if (kr !== undefined) {
      if (r !== undefined) fail('DUPLICATE_ARG', 'circle 同时给出了位置 r 和 :r。');
      r = kr;
    }
    r = num(r, 'circle 的 r', { exclusiveMin: 0 });
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'circle'), 'circle 的 seg');
    return new Section(CrossSection.circle(r, seg));
  },
);

function contourFrom(value) {
  if (!Array.isArray(value)) throw typeError('poly 的轮廓', value, '由 [x y] 组成的列表');
  const contour = value.map((p, i) => {
    if (!Array.isArray(p) || p.length !== 2) throw typeError(`poly 轮廓点 #${i}`, p, '[x y]');
    return [num(p[0], `poly 轮廓点 #${i} x`), num(p[1], `poly 轮廓点 #${i} y`)];
  });
  if (contour.length < 3) fail('VALUE_RANGE', 'poly 至少需要 3 个顶点。', '多边形轮廓需要闭合，请按顺序提供至少 3 个点。');
  return contour;
}

add(
  'poly',
  'profile',
  '(poly [[x y] [x y] ...])',
  '二维多边形截面。顶点按顺序给出，程序会自动闭合；多轮廓可用 union/subtract 组合。',
  (args) => {
    unknownKw(args.kw, [], 'poly');
    if (args.pos.length === 1) {
      const a = args.pos[0];
      if (!Array.isArray(a)) throw typeError('poly 的参数', a, '顶点列表');
      const isPoint = a.length === 2 && a.every((n) => typeof n === 'number');
      let contours;
      if (isPoint) {
        fail('VALUE_RANGE', 'poly 至少需要 3 个顶点。');
      } else if (a.length && Array.isArray(a[0]) && Array.isArray(a[0][0])) {
        contours = a.map(contourFrom);
      } else {
        contours = [contourFrom(a)];
      }
      return new Section(contours.length === 1 ? new CrossSection(contours[0]) : new CrossSection(contours));
    }
    if (args.pos.length >= 3 && args.pos.every((p) => Array.isArray(p) && p.length === 2 && p.every((n) => typeof n === 'number'))) {
      return new Section(new CrossSection(contourFrom(args.pos)));
    }
    if (args.pos.length >= 2 && args.pos.every((c) => Array.isArray(c) && c.length >= 3 && c.every((p) => Array.isArray(p) && p.length === 2))) {
      return new Section(new CrossSection(args.pos.map(contourFrom)));
    }
    fail('ARG_COUNT', 'poly 的写法应为 (poly [[x y] [x y] ...])。');
  },
);
registry.get('poly').aliases = ['polygon'];

/* ------------------------------------------------------------------ *
 * 2D -> 3D
 * ------------------------------------------------------------------ */

add(
  'extrude',
  'shape',
  '(extrude profile :h 10 :twist 0 :scale 1 :center false :div 0)',
  '把二维截面沿 +Z 轴挤出。:twist 为顶部相对底部的扭转角，:scale 为顶部缩放（数字或 [sx sy]），:div 为中间分层数。',
  (args) => {
    unknownKw(args.kw, ['h', 'height', 'twist', 'scale', 'center', 'div', 'divisions'], 'extrude');
    if (!args.pos.length) fail('ARG_COUNT', 'extrude 需要二维截面作为第一个参数。');
    const section = sectionOf(args.pos[0], 'extrude 的 profile');
    let h = args.pos[1];
    if (args.pos.length > 2) fail('ARG_COUNT', 'extrude 只接受 profile 和可选的 h 两个位置参数。');
    const kh = pick(args.kw, ['h', 'height'], undefined, 'extrude');
    if (kh !== undefined) {
      if (h !== undefined) fail('DUPLICATE_ARG', 'extrude 同时给出了位置高度和 :h。');
      h = kh;
    }
    h = num(h, 'extrude 的 h', { exclusiveMin: 0 });
    const twist = num(pick(args.kw, ['twist'], 0, 'extrude'), 'extrude 的 twist');
    const scale = pick(args.kw, ['scale'], 1, 'extrude');
    const scaleTop = vecOrNumberScale(scale, 2, 'extrude 的 scale');
    const center = boolOf(pick(args.kw, ['center'], undefined, 'extrude'), 'extrude 的 center');
    const div = num(pick(args.kw, ['div', 'divisions'], 0, 'extrude'), 'extrude 的 div', { integer: true, min: 0, max: 1000 });
    try {
      return new Solid(section.crossSection.extrude(h, div, twist, scaleTop, center));
    } catch (err) {
      if (err && err.name === 'ManifoldError') {
        fail('GEOMETRY_ERROR', `extrude 失败：${err.message}`, '检查高度、缩放和截面是否有效（截面不能为负尺寸或自相交）。');
      }
      throw err;
    }
  },
);

add(
  'revolve',
  'shape',
  '(revolve profile :angle 360 :seg 64)',
  '把二维截面绕 Y 轴旋转，结果以 Z 为高度轴：截面 x 是半径、y 是高度。:angle 可小于 360 做部分旋转。',
  (args) => {
    unknownKw(args.kw, ['angle', 'a', 'seg'], 'revolve');
    if (!args.pos.length) fail('ARG_COUNT', 'revolve 需要二维截面作为第一个参数。');
    const section = sectionOf(args.pos[0], 'revolve 的 profile');
    let angle = args.pos[1];
    if (args.pos.length > 2) fail('ARG_COUNT', 'revolve 只接受 profile 和可选的 angle 两个位置参数。');
    const ka = pick(args.kw, ['angle', 'a'], undefined, 'revolve');
    if (ka !== undefined) {
      if (angle !== undefined) fail('DUPLICATE_ARG', 'revolve 同时给出了位置角度和 :angle。');
      angle = ka;
    }
    angle = num(angle === undefined ? 360 : angle, 'revolve 的 angle');
    if (angle === 0) fail('VALUE_RANGE', 'revolve 的 angle 不能为 0。', '请给它一个非零角度，例如 360 或 180。');
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'revolve'), 'revolve 的 seg');
    try {
      return new Solid(section.crossSection.revolve(seg, angle));
    } catch (err) {
      if (err && err.name === 'ManifoldError') {
        fail('GEOMETRY_ERROR', `revolve 失败：${err.message}`, '检查截面是否在 Y 轴右侧（x >= 0），以及角度、段数是否有效。');
      }
      throw err;
    }
  },
);

/* ------------------------------------------------------------------ *
 * Boolean & transforms
 * ------------------------------------------------------------------ */

function geometryList(args, op, minArgs) {
  if (args.pos.length < minArgs) {
    fail('ARG_COUNT', `${op} 至少需要 ${minArgs} 个几何体参数。`);
  }
  unknownKw(args.kw, [], op);
  const geos = args.pos.map((g, i) => geometry(g, `${op} 的参数 #${i + 1}`));
  for (const g of geos) {
    if (geos.some((h) => h.kind !== g.kind)) {
      fail('TYPE_ERROR', `${op} 不能混用实体和截面。`, '对二维截面使用二维布尔运算，对三维实体使用三维布尔运算，类型必须一致。');
    }
  }
  return geos;
}

function booleanOp(op, binary, statics) {
  add(
    op,
    'boolean',
    `(${op} a b ...)`,
    `${op === 'union' ? '并集' : op === 'subtract' ? '差集' : '交集'}，从左到右依次运算。支持三维实体；同类型二维截面也可以。`,
    (args) => {
      const geos = geometryList(args, op, op === 'union' ? 1 : 2);
      if (op === 'union' && geos.length === 1) return geos[0];
      if (geos[0].kind === 'solid') {
        const shapes = geos.map((g) => g.manifold);
        const res = Manifold[statics](shapes);
        return new Solid(res);
      }
      const sections = geos.map((g) => g.crossSection);
      const res = CrossSection[statics](sections);
      return new Section(res);
    },
  );
}
booleanOp('union', 'union', 'union');
booleanOp('subtract', 'difference', 'difference');
booleanOp('intersect', 'intersection', 'intersection');
registry.get('subtract').aliases = ['difference', 'cut'];
registry.get('intersect').aliases = ['intersection'];

function transformArgs(args, op) {
  if (args.pos.length !== 2) fail('ARG_COUNT', `${op} 需要 2 个参数：几何体和一个向量/数字。`);
  let geo;
  let other;
  if (args.pos[0] && (args.pos[0].kind === 'solid' || args.pos[0].kind === 'section')) {
    geo = args.pos[0];
    other = args.pos[1];
  } else if (args.pos[1] && (args.pos[1].kind === 'solid' || args.pos[1].kind === 'section')) {
    geo = args.pos[1];
    other = args.pos[0];
  } else {
    throw typeError(`${op} 的参数`, args.pos[0], '几何体');
  }
  return { geo, other };
}

add(
  'move',
  'transform',
  '(move [dx dy dz] geometry)',
  '平移几何体。参数顺序可交换：几何体在前或在后都可以。截面的向量为二维。',
  (args) => {
    unknownKw(args.kw, [], 'move');
    const { geo, other } = transformArgs(args, 'move');
    if (geo.kind === 'solid') {
      const v = vec(other, 3, 'move 的位移');
      return new Solid(geo.manifold.translate(v));
    }
    const v = vec(other, 2, 'move 的二维位移');
    return new Section(geo.crossSection.translate(v));
  },
);

add(
  'rotate',
  'transform',
  '(rotate [rx ry rz] geometry)',
  '旋转（角度制）。实体按 X/Y/Z 欧拉角；截面只需一个角度（绕 Z 轴）。参数顺序可交换。',
  (args) => {
    unknownKw(args.kw, [], 'rotate');
    const { geo, other } = transformArgs(args, 'rotate');
    if (geo.kind === 'solid') {
      const angles = typeof other === 'number' ? [0, 0, num(other, 'rotate 的角度')] : vec(other, 3, 'rotate 的角度');
      return new Solid(geo.manifold.rotate(angles));
    }
    const angle = Array.isArray(other) ? num(other.length === 1 ? other[0] : NaN, 'rotate 的角度') : num(other, 'rotate 的角度');
    return new Section(geo.crossSection.rotate(angle));
  },
);

add(
  'scale',
  'transform',
  '(scale s geometry)',
  '缩放。s 可以是正数，或对应维度的向量（实体 [sx sy sz]，截面 [sx sy]）。参数顺序可交换。',
  (args) => {
    unknownKw(args.kw, [], 'scale');
    const { geo, other } = transformArgs(args, 'scale');
    if (geo.kind === 'solid') {
      const s = vecOrNumberScale(other, 3, 'scale 的比例');
      return new Solid(geo.manifold.scale(s));
    }
    const s = vecOrNumberScale(other, 2, 'scale 的比例');
    return new Section(geo.crossSection.scale(s));
  },
);

add(
  'mirror',
  'transform',
  '(mirror [nx ny nz] geometry)',
  '关于过原点的平面镜像，向量是平面法线（例如 [1 0 0] 表示关于 YZ 平面镜像）。参数顺序可交换。',
  (args) => {
    unknownKw(args.kw, [], 'mirror');
    const { geo, other } = transformArgs(args, 'mirror');
    if (geo.kind === 'solid') {
      return new Solid(geo.manifold.mirror(vec(other, 3, 'mirror 的法线')));
    }
    return new Section(geo.crossSection.mirror(vec(other, 2, 'mirror 的法线')));
  },
);

add(
  'pattern',
  'transform',
  '(pattern geometry :count 3 :step [20 0 0])',
  '线性阵列：把几何体复制 count 份，相邻副本平移 step，再求并集。支持实体与截面。',
  (args) => {
    unknownKw(args.kw, ['count', 'step'], 'pattern');
    if (!args.pos.length) fail('ARG_COUNT', 'pattern 需要几何体作为参数。');
    if (args.pos.length > 3) fail('ARG_COUNT', 'pattern 最多接受 3 个位置参数：geometry、count、step。');
    const geo = geometry(args.pos[0], 'pattern 的 geometry');
    let count = args.pos[1];
    let step = args.pos[2];
    const kc = pick(args.kw, ['count'], undefined, 'pattern');
    if (kc !== undefined) {
      if (count !== undefined) fail('DUPLICATE_ARG', 'pattern 同时给出了位置 count 和 :count。');
      count = kc;
    }
    const ks = pick(args.kw, ['step'], undefined, 'pattern');
    if (ks !== undefined) {
      if (step !== undefined) fail('DUPLICATE_ARG', 'pattern 同时给出了位置 step 和 :step。');
      step = ks;
    }
    count = num(count === undefined ? 2 : count, 'pattern 的 count', { integer: true, min: 1, max: 200 });
    if (geo.kind === 'solid') {
      const s = vec(step === undefined ? [10, 0, 0] : step, 3, 'pattern 的 step');
      const shape = geo.manifold;
      const copies = [];
      for (let i = 0; i < count; i++) copies.push(shape.translate([s[0] * i, s[1] * i, s[2] * i]));
      return new Solid(count === 1 ? shape : Manifold.union(copies));
    }
    const s = vec(step === undefined ? [10, 0] : step, 2, 'pattern 的 step');
    const shape = geo.crossSection;
    const copies = [];
    for (let i = 0; i < count; i++) copies.push(shape.translate([s[0] * i, s[1] * i]));
    return new Section(count === 1 ? shape : CrossSection.union(copies));
  },
);

add(
  'ring',
  'transform',
  '(ring geometry :count 6 :radius 20 :angle 360)',
  '圆周阵列：在 XY 平面内绕原点均匀分布 count 份，副本中心位于半径 radius 的圆上。支持实体与截面。',
  (args) => {
    unknownKw(args.kw, ['count', 'radius', 'angle'], 'ring');
    if (!args.pos.length) fail('ARG_COUNT', 'ring 需要几何体作为参数。');
    const geo = geometry(args.pos[0], 'ring 的 geometry');
    if (args.pos.length > 1) fail('ARG_COUNT', 'ring 只接受 1 个位置参数（几何体），其余用关键字。');
    const count = num(pick(args.kw, ['count'], 6, 'ring'), 'ring 的 count', { integer: true, min: 1, max: 200 });
    const radius = num(pick(args.kw, ['radius'], 20, 'ring'), 'ring 的 radius', { min: 0 });
    const total = num(pick(args.kw, ['angle'], 360, 'ring'), 'ring 的 angle');
    const copies = [];
    for (let i = 0; i < count; i++) {
      const deg = (total * i) / count;
      if (geo.kind === 'solid') {
        copies.push(geo.manifold.translate([radius, 0, 0]).rotate([0, 0, deg]));
      } else {
        copies.push(geo.crossSection.translate([radius, 0]).rotate(deg));
      }
    }
    if (geo.kind === 'solid') return new Solid(count === 1 ? copies[0] : Manifold.union(copies));
    return new Section(count === 1 ? copies[0] : CrossSection.union(copies));
  },
);

/* ------------------------------------------------------------------ *
 * 2D <-> 3D / hull / models of repair
 * ------------------------------------------------------------------ */

add(
  'hull',
  'boolean',
  '(hull a b ...)',
  '凸包：合并多个实体的所有顶点做凸包，或对二维截面做凸包。',
  (args) => {
    unknownKw(args.kw, [], 'hull');
    const geos = geometryList(args, 'hull', 1);
    if (geos[0].kind === 'solid') return new Solid(Manifold.hull(geos.map((g) => g.manifold)));
    return new Section(CrossSection.hull(geos.map((g) => g.crossSection)));
  },
);

add(
  'slice',
  'boolean',
  '(slice solid :z 0)',
  '在高度 z 处水平切一刀，返回二维截面。可用于检查内部结构或得到投影轮廓。',
  (args) => {
    unknownKw(args.kw, ['z'], 'slice');
    if (!args.pos.length) fail('ARG_COUNT', 'slice 需要三维实体。');
    if (args.pos.length > 2) fail('ARG_COUNT', 'slice 最多接受 2 个位置参数：solid、z。');
    const geo = solidOf(args.pos[0], 'slice 的 solid');
    let z = args.pos[1];
    const kz = pick(args.kw, ['z'], undefined, 'slice');
    if (kz !== undefined) {
      if (z !== undefined) fail('DUPLICATE_ARG', 'slice 同时给出了位置 z 和关键字 :z。');
      z = kz;
    }
    z = num(z === undefined ? 0 : z, 'slice 的 z');
    return new Section(geo.manifold.slice(z));
  },
);

add(
  'project',
  'boolean',
  '(project solid)',
  '返回实体向 XY 平面的投影轮廓（二维截面）。',
  (args) => {
    unknownKw(args.kw, [], 'project');
    if (args.pos.length !== 1) fail('ARG_COUNT', 'project 需要 1 个三维实体。');
    const geo = solidOf(args.pos[0], 'project 的 solid');
    return new Section(geo.manifold.project());
  },
);

/* ------------------------------------------------------------------ *
 * Edge treatments (morphological opening) & shell
 * ------------------------------------------------------------------ */

function edgeRadius(args, op, { aliasNames = ['r'], defaultSeg = 24 } = {}) {
  let radius = args.pos[1];
  const kr = pick(args.kw, aliasNames, undefined, op);
  if (kr !== undefined) {
    const hasPos = args.pos.length >= 2;
    if (hasPos && radius !== undefined) fail('DUPLICATE_ARG', `${op} 同时给出了位置参数和关键字 :${aliasNames[0]}。`);
    radius = kr;
  }
  const seg = segArg(pick(args.kw, ['seg'], undefined, op), `${op} 的 seg`, defaultSeg, 8, 256);
  return { radius, seg };
}

add(
  'fillet',
  'refine',
  '(fillet geometry :r 2 :seg 24)',
  '凸边/凸角倒圆（形态学开运算）。只对凸边、凸角生效，凹边保持尖锐；半径过大时可能报错。',
  (args) => {
    unknownKw(args.kw, ['r', 'radius', 'seg'], 'fillet');
    if (!args.pos.length) fail('ARG_COUNT', 'fillet 需要几何体。');
    if (args.pos.length > 2) fail('ARG_COUNT', 'fillet 最多接受 2 个位置参数：geometry、r。');
    const geo = geometry(args.pos[0], 'fillet 的 geometry');
    const { radius, seg } = edgeRadius(args, 'fillet', { defaultSeg: 24 });
    if (radius === undefined) fail('ARG_COUNT', 'fillet 需要通过 :r 指定圆角半径。');
    const r = num(radius, 'fillet 的 r', { exclusiveMin: 0 });
    if (geo.kind === 'solid') {
      const sphere = Manifold.sphere(r, seg);
      const eroded = geo.manifold.minkowskiDifference(sphere);
      if (eroded.isEmpty()) {
        fail('VALUE_RANGE', `fillet 的半径 ${r} 太大，实体被完全腐蚀掉了。`, '减小 :r，或先对更简单的毛坯倒圆后再做布尔运算。');
      }
      return new Solid(eroded.minkowskiSum(sphere));
    }
    return new Section(
      geo.crossSection
        .offset(-r, 'Round', 2, seg)
        .offset(r, 'Round', 2, seg),
    );
  },
);

add(
  'chamfer',
  'refine',
  '(chamfer geometry :c 1)',
  '凸边/凸角 45° 倒角（形态学开运算，八面体结构元）。速度通常远快于 fillet。',
  (args) => {
    unknownKw(args.kw, ['c', 'size', 'seg'], 'chamfer');
    if (!args.pos.length) fail('ARG_COUNT', 'chamfer 需要几何体。');
    if (args.pos.length > 2) fail('ARG_COUNT', 'chamfer 最多接受 2 个位置参数：geometry、c。');
    const geo = geometry(args.pos[0], 'chamfer 的 geometry');
    let c = args.pos[1];
    const kc = pick(args.kw, ['c', 'size'], undefined, 'chamfer');
    if (kc !== undefined) {
      if (c !== undefined) fail('DUPLICATE_ARG', 'chamfer 同时给出了位置参数和 :c。');
      c = kc;
    }
    if (c === undefined) fail('ARG_COUNT', 'chamfer 需要通过 :c 指定倒角尺寸。');
    c = num(c, 'chamfer 的 c', { exclusiveMin: 0 });
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'chamfer'), 'chamfer 的 seg', 24, 8, 256);
    if (geo.kind === 'solid') {
      const octa = Manifold.hull([
        [c, 0, 0],
        [-c, 0, 0],
        [0, c, 0],
        [0, -c, 0],
        [0, 0, c],
        [0, 0, -c],
      ]);
      const eroded = geo.manifold.minkowskiDifference(octa);
      if (eroded.isEmpty()) {
        fail('VALUE_RANGE', `chamfer 的尺寸 ${c} 太大，实体被完全腐蚀掉了。`, '减小 :c。');
      }
      return new Solid(eroded.minkowskiSum(octa));
    }
    return new Section(
      geo.crossSection
        .offset(-c, 'Bevel', 2, seg)
        .offset(c, 'Bevel', 2, seg),
    );
  },
);

add(
  'shell',
  'refine',
  '(shell solid :t 2 :seg 24)',
  '抽壳：得到有壁厚 t 的封闭空心实体（内部空腔，不开口）。开口盒/容器请用布尔差集或标准库 enclosure。',
  (args) => {
    unknownKw(args.kw, ['t', 'thickness', 'seg'], 'shell');
    if (!args.pos.length) fail('ARG_COUNT', 'shell 需要三维实体。');
    if (args.pos.length > 2) fail('ARG_COUNT', 'shell 最多接受 2 个位置参数：solid、t。');
    const geo = solidOf(args.pos[0], 'shell 的 solid');
    let t = args.pos[1];
    const kt = pick(args.kw, ['t', 'thickness'], undefined, 'shell');
    if (kt !== undefined) {
      if (t !== undefined) fail('DUPLICATE_ARG', 'shell 同时给出了位置参数和 :t。');
      t = kt;
    }
    if (t === undefined) fail('ARG_COUNT', 'shell 需要通过 :t 指定壁厚。');
    t = num(t, 'shell 的 t', { exclusiveMin: 0 });
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'shell'), 'shell 的 seg', 24, 8, 256);
    const inner = geo.manifold.minkowskiDifference(Manifold.sphere(t, seg));
    if (inner.isEmpty()) fail('VALUE_RANGE', `shell 的壁厚 ${t} 太大，内部空腔消失。`, '减小 :t。');
    return new Solid(geo.manifold.subtract(inner));
  },
);

add(
  'offset',
  'refine',
  '(offset section :d 2 :join round :seg 32)',
  '二维截面的偏移：d > 0 外扩，d < 0 内缩。:join 可选 round/miter/bevel/square。三维实体请用 fillet/chamfer/shell。',
  (args) => {
    unknownKw(args.kw, ['d', 'delta', 'join', 'seg', 'miter'], 'offset');
    if (!args.pos.length) fail('ARG_COUNT', 'offset 需要二维截面。');
    if (args.pos.length > 2) fail('ARG_COUNT', 'offset 最多接受 2 个位置参数：section、d。');
    const geo = sectionOf(args.pos[0], 'offset 的 section');
    let d = args.pos[1];
    const kd = pick(args.kw, ['d', 'delta'], undefined, 'offset');
    if (kd !== undefined) {
      if (d !== undefined) fail('DUPLICATE_ARG', 'offset 同时给出了位置参数和 :d。');
      d = kd;
    }
    if (d === undefined) fail('ARG_COUNT', 'offset 需要通过 :d 指定偏移量。');
    d = num(d, 'offset 的 d');
    const join = joinArg(args.kw);
    const seg = segArg(pick(args.kw, ['seg'], undefined, 'offset'), 'offset 的 seg', 32);
    const miter = num(pick(args.kw, ['miter'], 2, 'offset'), 'offset 的 miter', { min: 2 });
    try {
      return new Section(geo.crossSection.offset(d, join, miter, seg));
    } catch (err) {
      if (err && err.name === 'ManifoldError') {
        fail('GEOMETRY_ERROR', `offset 失败：${err.message}`, '检查偏移量是否过大，或改用更小的 :d。');
      }
      throw err;
    }
  },
);

/* ------------------------------------------------------------------ *
 * Math and constants
 * ------------------------------------------------------------------ */

add('+', 'math', '(+ a b ...)', '数字求和，或同维向量逐项相加。', addFn);
add('-', 'math', '(- a ...)', '数字/向量减法；单参数时为取负。', subFn);
add('*', 'math', '(* a b ...)', '乘法；支持标量 × 向量。', mulFn);
add('/', 'math', '(/ a b ...)', '除法；向量可除以标量。', divFn);
add('^', 'math', '(^ a b)', '幂运算 a^b。', binaryNum('^', (a, b) => a ** b));
add('pow', 'math', '(pow a b)', '幂运算 a^b。', binaryNum('pow', (a, b) => a ** b));
add('%', 'math', '(% a b)', '取模（余数）。', binaryNum('%', (a, b) => (b === 0 ? divideByZero() : a % b)));
add('min', 'math', '(min a b ...)', '取最小值。', (args) => Math.min(...collectNumbers(args.pos, 'min', 1)));
add('max', 'math', '(max a b ...)', '取最大值。', (args) => Math.max(...collectNumbers(args.pos, 'max', 1)));
add('abs', 'math', '(abs x)', '绝对值。', unaryNum('abs', Math.abs));
add('sqrt', 'math', '(sqrt x)', '平方根（x 必须 >= 0）。', (args) => {
  const x = num(args.pos[0], 'sqrt 的参数');
  if (x < 0) fail('VALUE_RANGE', 'sqrt 的参数不能为负数。', '检查尺寸表达式是否算出了负数。');
  return Math.sqrt(x);
});
add('floor', 'math', '(floor x)', '向下取整。', unaryNum('floor', Math.floor));
add('ceil', 'math', '(ceil x)', '向上取整。', unaryNum('ceil', Math.ceil));
add('round', 'math', '(round x)', '四舍五入到整数。', unaryNum('round', Math.round));
add('sign', 'math', '(sign x)', '符号：-1、0 或 1。', unaryNum('sign', Math.sign));
add('sin', 'math', '(sin deg)', '正弦，角度制。', unaryNum('sin', (d) => Math.sin((d * Math.PI) / 180)));
add('cos', 'math', '(cos deg)', '余弦，角度制。', unaryNum('cos', (d) => Math.cos((d * Math.PI) / 180)));
add('tan', 'math', '(tan deg)', '正切，角度制。', unaryNum('tan', (d) => Math.tan((d * Math.PI) / 180)));
add('asin', 'math', '(asin x)', '反正弦，返回角度制，x ∈ [-1,1]。', unaryNum('asin', (x) => {
  if (x < -1 || x > 1) fail('VALUE_RANGE', 'asin 的参数必须在 [-1, 1] 内。');
  return (Math.asin(x) * 180) / Math.PI;
}));
add('acos', 'math', '(acos x)', '反余弦，返回角度制，x ∈ [-1,1]。', unaryNum('acos', (x) => {
  if (x < -1 || x > 1) fail('VALUE_RANGE', 'acos 的参数必须在 [-1, 1] 内。');
  return (Math.acos(x) * 180) / Math.PI;
}));
add('atan', 'math', '(atan x)', '反正切，返回角度制。', unaryNum('atan', (x) => (Math.atan(x) * 180) / Math.PI));
add('atan2', 'math', '(atan2 y x)', '两参数反正切，返回角度制。', (args) => {
  if (args.pos.length !== 2) fail('ARG_COUNT', 'atan2 需要 2 个数字参数。');
  return (Math.atan2(num(args.pos[0], 'atan2 的 y'), num(args.pos[1], 'atan2 的 x')) * 180) / Math.PI;
});
add('clamp', 'math', '(clamp x lo hi)', '把 x 限制在 [lo, hi]。', (args) => {
  if (args.pos.length !== 3) fail('ARG_COUNT', 'clamp 需要 3 个数字参数：x、lo、hi。');
  const [x, lo, hi] = args.pos.map((v, i) => num(v, `clamp 的第 ${i + 1} 个参数`));
  return Math.min(Math.max(x, lo), hi);
});
add('lerp', 'math', '(lerp a b t)', '线性插值 a + (b-a)*t。', (args) => {
  if (args.pos.length !== 3) fail('ARG_COUNT', 'lerp 需要 3 个数字参数。');
  const [a, b, t] = args.pos.map((v, i) => num(v, `lerp 的第 ${i + 1} 个参数`));
  return a + (b - a) * t;
});
add('hypot', 'math', '(hypot a b ...)', '欧几里得范数 sqrt(a²+b²+...)。', (args) => Math.hypot(...collectNumbers(args.pos, 'hypot', 1)));
add('dot', 'math', '(dot a b)', '两个同维向量的点积。', (args) => {
  if (args.pos.length !== 2) fail('ARG_COUNT', 'dot 需要 2 个向量。');
  const a = vec(args.pos[0], args.pos[0]?.length, 'dot 的第一个向量');
  const b = vec(args.pos[1], args.pos[1]?.length, 'dot 的第二个向量');
  if (a.length !== b.length) fail('TYPE_ERROR', 'dot 的两个向量维度不同。');
  return a.reduce((s, v, i) => s + v * b[i], 0);
});
add('cross', 'math', '(cross a b)', '两个三维向量的叉积。', (args) => {
  if (args.pos.length !== 2) fail('ARG_COUNT', 'cross 需要 2 个三维向量。');
  const a = vec(args.pos[0], 3, 'cross 的第一个向量');
  const b = vec(args.pos[1], 3, 'cross 的第二个向量');
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
});
add('==', 'math', '(== a b)', '相等比较。', (args) => {
  if (args.pos.length !== 2) fail('ARG_COUNT', '== 需要 2 个参数。');
  return deepEqual(args.pos[0], args.pos[1]);
});
add('!=', 'math', '(!= a b)', '不相等比较。', (args) => {
  if (args.pos.length !== 2) fail('ARG_COUNT', '!= 需要 2 个参数。');
  return !deepEqual(args.pos[0], args.pos[1]);
});
add('>', 'math', '(> a b ...)', '大于比较。', compareFn('>', (a, b) => a > b));
add('>=', 'math', '(>= a b ...)', '大于等于比较。', compareFn('>=', (a, b) => a >= b));
add('<', 'math', '(< a b ...)', '小于比较。', compareFn('<', (a, b) => a < b));
add('<=', 'math', '(<= a b ...)', '小于等于比较。', compareFn('<=', (a, b) => a <= b));

function deepEqual(a, b) {
  if (a === b) return true;
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((v, i) => deepEqual(v, b[i]));
  }
  if (a && b && a.kind && b.kind) {
    fail('TYPE_ERROR', '不能直接比较几何体。', '请比较数值属性（如 bbox、体积）或分别渲染查看。');
  }
  return false;
}

/* ------------------------------------------------------------------ *
 * Public API
 * ------------------------------------------------------------------ */

export const builtins = registry;

export function getBuiltin(name) {
  return registry.get(name) || null;
}

export function builtinNames() {
  return [...registry.keys()];
}

export function allAliases() {
  const out = [];
  for (const def of registry.values()) {
    if (def.aliases) for (const a of def.aliases) out.push(a);
  }
  return out;
}

export function aliasTarget(name) {
  for (const def of registry.values()) {
    if (def.aliases && def.aliases.includes(name)) return def;
  }
  return null;
}

export function capabilities() {
  const groups = new Map();
  for (const def of registry.values()) {
    if (!groups.has(def.group)) groups.set(def.group, []);
    groups.get(def.group).push({
      name: def.name,
      signature: def.sig,
      description: def.desc,
      ...(def.aliases ? { aliases: def.aliases } : {}),
    });
  }
  return {
    language: 'Ling',
    version: '0.1.0',
    kernel: 'manifold-3d',
    conventions: {
      units: '长度默认 mm，角度默认度；支持 10mm/2cm/1in 后缀',
      axes: 'Z 向上；box/cylinder 默认贴地（z=0，XY 从 0 开始或圆心在原点）',
      color: '颜色为模型级属性，使用 #RRGGBB 或常用英文名',
    },
    groups: [...groups.entries()].map(([group, items]) => ({ group, items })),
  };
}

export { fail, vec, num, bool, typeError, solidOf, sectionOf };
