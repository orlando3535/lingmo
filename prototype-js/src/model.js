import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { parse } from './parser.js';
import { Evaluator, makeRootEnv } from './evaluator.js';
import { LingError, snippetFor } from './errors.js';
import { statusOf, statusHint, KERNEL_NAME, KERNEL_VERSION } from './kernel.js';
import { DEFAULT_COLOR, normalizeColor } from './color.js';

export const PACKAGE_ROOT = path.resolve(fileURLToPath(new URL('..', import.meta.url)));

const MAX_SOURCE_BYTES = 2 * 1024 * 1024;
const MAX_USED_FILES = 64;

function isInside(child, parent) {
  const rel = path.relative(parent, child);
  return rel === '' || (!rel.startsWith('..') && !path.isAbsolute(rel));
}

function hashText(text) {
  return crypto.createHash('sha256').update(text).digest('hex');
}

function sha256Short(text, length = 16) {
  return hashText(text).slice(0, length);
}

function roundTo(value, digits = 6) {
  const f = 10 ** digits;
  const out = Math.round(value * f) / f;
  return Object.is(out, -0) ? 0 : out;
}

function serializeParams(params) {
  const entries = Object.entries(params || {}).sort(([a], [b]) => a.localeCompare(b));
  return JSON.stringify(entries);
}

/**
 * Resolve and load `(use "…")` dependencies.
 * Bare names (e.g. "std") resolve to the bundled library folder first.
 */
function createLoader({ baseDir, rootFile, packageRoot }) {
  const cache = new Map();
  const used = new Map();
  const readRoots = new Set([packageRoot, baseDir]);
  if (rootFile && !rootFile.startsWith('<')) readRoots.add(path.dirname(rootFile));

  function addCandidate(list, seen, candidate) {
    const abs = path.resolve(candidate);
    if (!seen.has(abs)) {
      seen.add(abs);
      list.push(abs);
    }
  }

  function resolveCandidates(spec, fromFile) {
    const fromDir =
      fromFile && !fromFile.startsWith('<') ? path.dirname(fromFile) : baseDir;
    const hasExt = path.extname(spec) === '.ling';
    const bare = !spec.includes('/') && !spec.includes('\\') && !hasExt;
    const list = [];
    const seen = new Set();

    if (path.isAbsolute(spec)) {
      addCandidate(list, seen, spec);
      return list;
    }
    if (bare) {
      addCandidate(list, seen, path.join(packageRoot, 'lib', `${spec}.ling`));
      addCandidate(list, seen, path.join(packageRoot, 'lib', spec));
    }
    addCandidate(list, seen, path.join(fromDir, spec));
    if (!hasExt) addCandidate(list, seen, path.join(fromDir, `${spec}.ling`));
    addCandidate(list, seen, path.join(packageRoot, spec));
    if (!hasExt) addCandidate(list, seen, path.join(packageRoot, `${spec}.ling`));
    return list;
  }

  function safeRead(abs, spec) {
    if (!readRoots.some((root) => isInside(abs, root))) {
      throw new LingError({
        code: 'LOAD_FORBIDDEN',
        message: `拒绝读取 ` + abs + `：路径不在允许的库目录内。`,
        hint: '把库文件放到模型目录或 LingMo 的 lib/ 目录下。',
      });
    }
    let stat;
    try {
      stat = fs.statSync(abs);
    } catch {
      return null;
    }
    if (!stat.isFile()) return null;
    if (stat.size > MAX_SOURCE_BYTES) {
      throw new LingError({
        code: 'LOAD_TOO_LARGE',
        message: `库文件过大（${stat.size} 字节）：${spec}`,
        hint: '单个模型/库文件应小于 2 MB。',
      });
    }
    return fs.readFileSync(abs, 'utf8');
  }

  function load(spec, fromFile) {
    const candidates = resolveCandidates(spec, fromFile);
    let found = null;
    let source = null;
    for (const abs of candidates) {
      source = safeRead(abs, spec);
      if (source !== null) {
        found = abs;
        break;
      }
    }
    if (!found) {
      throw new LingError({
        code: 'LOAD_ERROR',
        message: `找不到被 use 的文件 '${spec}'。`,
        hint: `已尝试：${candidates.join('、')}。标准库可直接写 (use "std")。`,
      });
    }
    if (used.size >= MAX_USED_FILES) {
      throw new LingError({
        code: 'LOAD_TOO_MANY',
        message: `被 use 的文件超过 ${MAX_USED_FILES} 个。`,
        hint: '合并或减少库依赖。',
      });
    }
    if (cache.has(found)) {
      const entry = cache.get(found);
      used.set(found, entry.hash);
      return { file: found, forms: entry.forms, source: entry.source, hash: entry.hash };
    }
    const forms = parse(source, { file: found });
    const hash = hashText(source);
    const entry = { forms, source, hash };
    cache.set(found, entry);
    used.set(found, hash);
    return { file: found, forms, source, hash };
  }

  return {
    load,
    usedFiles: () => [...used.entries()].map(([file, hash]) => ({ file, hash })),
    sourceOf: (file) => (file && cache.has(file) ? cache.get(file).source : null),
  };
}

function extractMesh(manifold) {
  let normalsShape = manifold;
  try {
    normalsShape = manifold.calculateNormals(30);
  } catch {
    normalsShape = manifold;
  }
  const raw = normalsShape.getMesh64 ? normalsShape.getMesh64() : normalsShape.getMesh();
  const numProp = raw.numProp;
  const numVert = raw.numVert;
  const positions = new Float32Array(numVert * 3);
  const normals = numProp >= 6 ? new Float32Array(numVert * 3) : null;
  for (let i = 0; i < numVert; i++) {
    const base = i * numProp;
    positions[i * 3] = raw.vertProperties[base];
    positions[i * 3 + 1] = raw.vertProperties[base + 1];
    positions[i * 3 + 2] = raw.vertProperties[base + 2];
    if (normals) {
      normals[i * 3] = raw.vertProperties[base + 3];
      normals[i * 3 + 1] = raw.vertProperties[base + 4];
      normals[i * 3 + 2] = raw.vertProperties[base + 5];
    }
  }
  const indices = new Uint32Array(raw.triVerts);
  return { positions, normals, indices, numProp };
}

function computeCentroid(positions, indices) {
  let v6 = 0;
  let cx = 0;
  let cy = 0;
  let cz = 0;
  for (let t = 0; t < indices.length; t += 3) {
    const ia = indices[t] * 3;
    const ib = indices[t + 1] * 3;
    const ic = indices[t + 2] * 3;
    const ax = positions[ia];
    const ay = positions[ia + 1];
    const az = positions[ia + 2];
    const bx = positions[ib];
    const by = positions[ib + 1];
    const bz = positions[ib + 2];
    const cxx = positions[ic];
    const cyy = positions[ic + 1];
    const czz = positions[ic + 2];
    // signed volume * 6 of the tetrahedron (origin, a, b, c)
    const vol6 =
      ax * (by * czz - bz * cyy) +
      ay * (bz * cxx - bx * czz) +
      az * (bx * cyy - by * cxx);
    v6 += vol6;
    cx += vol6 * (ax + bx + cxx);
    cy += vol6 * (ay + by + cyy);
    cz += vol6 * (az + bz + czz);
  }
  if (Math.abs(v6) < 1e-12) return null;
  return [cx / (4 * v6), cy / (4 * v6), cz / (4 * v6)];
}

function hashMesh(mesh) {
  const h = crypto.createHash('sha256');
  const buf = Buffer.alloc(24);
  for (let i = 0; i < mesh.positions.length; i += 3) {
    buf.writeDoubleLE(Math.round(mesh.positions[i] * 1e4) / 1e4, 0);
    buf.writeDoubleLE(Math.round(mesh.positions[i + 1] * 1e4) / 1e4, 8);
    buf.writeDoubleLE(Math.round(mesh.positions[i + 2] * 1e4) / 1e4, 16);
    h.update(buf);
  }
  h.update(Buffer.from(mesh.indices.buffer, mesh.indices.byteOffset, mesh.indices.byteLength));
  return h.digest('hex');
}

function metricWarnings(model, state) {
  const warnings = [...state.warnings];
  const { metrics } = model;
  const maxDim = Math.max(metrics.size.x, metrics.size.y, metrics.size.z);
  if (!Number.isFinite(maxDim) || maxDim === 0) return warnings;
  if (maxDim > 2000) {
    warnings.push({
      code: 'UNIT_CHECK',
      message: `最大尺寸 ${maxDim} mm 较大，请确认没有把 m/cm 误写成 mm。`,
    });
  }
  if (metrics.volume > 0 && metrics.volume < 1) {
    warnings.push({
      code: 'TINY_MODEL',
      message: `体积仅 ${metrics.volume} mm³，请确认单位与尺寸。`,
    });
  }
  if (metrics.bodies > 1) {
    warnings.push({
      code: 'MULTI_BODY',
      message: `模型包含 ${metrics.bodies} 个互不相连的实体；如果是有意装配可忽略。`,
    });
  }
  return warnings;
}

function toLingError(err, source, loader, rootFile) {
  if (err instanceof LingError) {
    const loc = err.loc || null;
    let snippet = '';
    let snippetSource = source;
    if (loc) {
      if (loc.file && loc.file !== rootFile) {
        const s = loader.sourceOf(loc.file);
        if (s) snippetSource = s;
      }
      if (snippetSource && loc.line) snippet = snippetFor(snippetSource, loc.line, 1);
    }
    return {
      ...err.toJSON(),
      ...(snippet ? { snippet } : {}),
      ...(loc?.file && loc.file !== '<inline>' && loc.file !== '<input>' ? { sourceFile: loc.file } : {}),
    };
  }
  return {
    code: 'INTERNAL_ERROR',
    message: `引擎内部错误：${err && err.message ? err.message : String(err)}`,
    hint: '不是模型写法问题。请保留复现源码与操作步骤。',
  };
}

/**
 * Build and validate a model.
 *
 * @param {object} options
 * @param {string} options.source   Ling source text
 * @param {string} [options.file]   real path (enables relative use)
 * @param {string} [options.baseDir] base for inline sources
 * @param {object} [options.params] parameter overrides
 * @returns {{ok:true, result:object, mesh:object} | {ok:false, error:object}}
 */
export function buildModel(options = {}) {
  const {
    source: sourceInput,
    file: fileInput = '<inline>',
    baseDir: baseDirInput,
    params: rawParams = {},
  } = options;
  const rootFile =
    fileInput && fileInput !== '<inline>'
      ? path.resolve(fileInput)
      : '<inline>';
  let source = sourceInput;
  let baseDir = baseDirInput ? path.resolve(baseDirInput) : PACKAGE_ROOT;
  let loader = null;

  try {
    if (source === undefined || source === null) {
      if (rootFile === '<inline>') {
        throw new LingError({
          code: 'NO_SOURCE',
          message: '没有提供 Ling 源代码。',
          hint: '在 source 字段里提供模型源码，或通过 CLI 传入 .ling 文件。',
        });
      }
      try {
        source = fs.readFileSync(rootFile, 'utf8');
      } catch (err) {
        throw new LingError({
          code: 'LOAD_ERROR',
          message: `无法读取文件：${rootFile}`,
          hint: '检查路径是否存在，或确认文件可读。',
        });
      }
      baseDir = baseDirInput ? path.resolve(baseDirInput) : path.dirname(rootFile);
    }
    source = String(source);
    if (Buffer.byteLength(source, 'utf8') > MAX_SOURCE_BYTES) {
      throw new LingError({
        code: 'SOURCE_TOO_LARGE',
        message: `源码超过 ${MAX_SOURCE_BYTES} 字节。`,
        hint: '建议把可复用组件放进库文件，主模型保持精简。',
      });
    }
    if (!(rawParams && typeof rawParams === 'object' && !Array.isArray(rawParams))) {
      throw new LingError({
        code: 'PARAMS_INVALID',
        message: 'params 必须是一个对象，例如 {"w": 120}。',
      });
    }

    const params = { ...rawParams };
    loader = createLoader({ baseDir, rootFile, packageRoot: PACKAGE_ROOT });
    const state = {
      overrides: params,
      appliedOverrides: new Set(),
      params: [],
      name: null,
      color: null,
      warnings: [],
      componentCalls: [],
    };

    const t0 = performance.now();
    const forms = parse(source, { file: rootFile });
    const env = makeRootEnv(rootFile);
    const evaluator = new Evaluator({ loader, state });
    const evaluated = evaluator.run(forms, env, rootFile);
    const evalMs = performance.now() - t0;

    if (!evaluated.hasValue || !evaluated.value) {
      throw new LingError({
        code: 'NO_MODEL',
        message: '程序没有产生任何几何结果。',
        hint: '在源代码末尾放一个求值为三维实体的表达式，或使用 (part "名称" ...)。',
      });
    }
    if (evaluated.value.kind !== 'solid') {
      throw new LingError({
        code: 'NOT_A_SOLID',
        message: `最终结果必须是三维实体，但得到的是一个 ${evaluated.value.kind === 'section' ? '二维截面' : evaluated.value.kind}。`,
        hint: '二维截面请先用 extrude 或 revolve 变成实体；最后一行应是 box、union、subtract 等返回实体的表达式。',
      });
    }

    let displayParams = state.params;
    if (!displayParams.length && state.componentCalls.length) {
      displayParams = state.componentCalls[state.componentCalls.length - 1].params;
    }
    const knownNames = [...new Set(displayParams.map((p) => p.name))];
    const unknown = Object.keys(params).filter((k) => !state.appliedOverrides.has(k));
    if (unknown.length) {
      throw new LingError({
        code: 'UNKNOWN_PARAM',
        message: `参数 ${unknown.map((n) => `'${n}'`).join('、')} 没有被模型使用。`,
        hint: knownNames.length
          ? `可用参数：${knownNames.join('、')}。`
          : '该模型没有声明可调参数；请在源码中用 (param 名称 默认值) 声明。',
      });
    }

    const solid = evaluated.value.manifold;
    const status = statusOf(solid);
    if (status !== 'NoError') {
      throw new LingError({
        code: 'GEOMETRY_ERROR',
        message: `几何内核报告错误：${status}`,
        hint: statusHint(status),
      });
    }
    if (solid.isEmpty()) {
      throw new LingError({
        code: 'EMPTY_MODEL',
        message: '最终几何体是空的。',
        hint: '常见原因：差集把实体全部切掉了、尺寸为负/为零、旋转后没有重叠、半径过大。请渲染中间步骤或检查尺寸。',
      });
    }

    const t1 = performance.now();
    const mesh = extractMesh(solid);
    if (!mesh.indices.length) {
      throw new LingError({
        code: 'EMPTY_MODEL',
        message: '最终几何体没有网格数据。',
        hint: '检查布尔运算和尺寸。',
      });
    }
    const bbox = solid.boundingBox();
    const volume = solid.volume();
    const surfaceArea = solid.surfaceArea();
    const centroid = computeCentroid(mesh.positions, mesh.indices);
    let bodies = 1;
    try {
      bodies = solid.decompose().length;
    } catch {
      bodies = 1;
    }
    const size = [
      bbox.max[0] - bbox.min[0],
      bbox.max[1] - bbox.min[1],
      bbox.max[2] - bbox.min[2],
    ];
    const center = [
      (bbox.max[0] + bbox.min[0]) / 2,
      (bbox.max[1] + bbox.min[1]) / 2,
      (bbox.max[2] + bbox.min[2]) / 2,
    ];
    const model = {
      name: state.name || (state.componentCalls.length ? state.componentCalls[state.componentCalls.length - 1].name : 'model'),
      color: state.color || DEFAULT_COLOR,
      params: displayParams,
      metrics: {
        volume: roundTo(volume, 6),
        surfaceArea: roundTo(surfaceArea, 6),
        boundingBox: {
          min: bbox.min.map((v) => roundTo(v, 6)),
          max: bbox.max.map((v) => roundTo(v, 6)),
        },
        size: {
          x: roundTo(size[0], 6),
          y: roundTo(size[1], 6),
          z: roundTo(size[2], 6),
        },
        center: center.map((v) => roundTo(v, 6)),
        centroid: centroid ? centroid.map((v) => roundTo(v, 6)) : null,
        triangles: mesh.indices.length / 3,
        vertices: mesh.positions.length / 3,
        bodies: Number.isFinite(bodies) ? bodies : 1,
        genus: roundTo(solid.genus(), 6),
        units: {
          length: 'mm',
          area: 'mm^2',
          volume: 'mm^3',
        },
      },
      dependencies: loader.usedFiles().map((u) => ({
        file: u.file,
        hash: u.hash.slice(0, 16),
      })),
      warnings: [],
    };
    model.warnings = metricWarnings(model, state);
    const extractMs = performance.now() - t1;

    const usedHashes = loader
      .usedFiles()
      .map((u) => `${u.file}:${u.hash}`)
      .sort()
      .join('|');
    const id = sha256Short(
      [
        'lingmo-v0.1',
        source,
        serializeParams(params),
        rootFile,
        usedHashes,
        model.color,
      ].join('\u0000'),
    );
    const geometryHash = hashMesh(mesh).slice(0, 16);

    const result = {
      ok: true,
      id,
      geometryHash,
      model,
      source,
      file: rootFile === '<inline>' ? null : rootFile,
      kernel: `${KERNEL_NAME} ${KERNEL_VERSION}`,
      timing: {
        evaluateMs: roundTo(evalMs, 1),
        extractMs: roundTo(extractMs, 1),
      },
    };
    return { ok: true, result, mesh };
  } catch (err) {
    const loaderSafe = loader || { sourceOf: () => null };
    const error = toLingError(err, source, loaderSafe, rootFile);
    return {
      ok: false,
      error: {
        ok: false,
        errors: [error],
        source: typeof source === 'string' ? source : null,
        file: rootFile === '<inline>' ? null : rootFile,
      },
    };
  }
}

/**
 * Internal reference for tests: evaluate and return the wrapped value only.
 */
export function evaluateAST(source, options = {}) {
  const forms = parse(source, { file: options.file || '<inline>' });
  const state = {
    overrides: options.params || {},
    appliedOverrides: new Set(),
    params: [],
    name: null,
    color: null,
    warnings: [],
    componentCalls: [],
  };
  const loader = createLoader({
    baseDir: options.baseDir || PACKAGE_ROOT,
    rootFile: options.file || '<inline>',
    packageRoot: PACKAGE_ROOT,
  });
  const env = makeRootEnv(options.file || '<inline>');
  const evaluator = new Evaluator({ loader, state });
  return { ...evaluator.run(forms, env, options.file || '<inline>'), state, loader };
}
