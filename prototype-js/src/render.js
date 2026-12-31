import { encodePNG } from './png.js';
import { DEFAULT_BACKGROUND, hexToRgb, normalizeColor } from './color.js';

export const VIEWS = {
  iso: { eye: [1, -1, 1], up: [0, 0, 1] },
  iso2: { eye: [-1, -1, 1], up: [0, 0, 1] },
  front: { eye: [0, -1, 0], up: [0, 0, 1] },
  back: { eye: [0, 1, 0], up: [0, 0, 1] },
  right: { eye: [1, 0, 0], up: [0, 0, 1] },
  left: { eye: [-1, 0, 0], up: [0, 0, 1] },
  top: { eye: [0, 0, 1], up: [0, 1, 0] },
  bottom: { eye: [0, 0, -1], up: [0, 1, 0] },
};

export const VIEW_NAMES = Object.keys(VIEWS);

const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const mul = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
const length = (a) => Math.hypot(a[0], a[1], a[2]);
const normalize = (a) => {
  const l = length(a);
  return l > 1e-12 ? [a[0] / l, a[1] / l, a[2] / l] : [0, 0, 1];
};
const neg = (a) => [-a[0], -a[1], -a[2]];
const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

function resolveView(view) {
  if (typeof view === 'string' && VIEWS[view]) return VIEWS[view];
  if (view && Array.isArray(view.eye) && view.eye.length === 3) {
    return { eye: view.eye, up: Array.isArray(view.up) && view.up.length === 3 ? view.up : [0, 0, 1] };
  }
  throw new Error(`未知视图 '${view}'。可用视图：${VIEW_NAMES.join('、')}。`);
}

function prepareMesh(mesh) {
  if (mesh.__lingmoPrepared) return mesh.__lingmoPrepared;
  const positions = mesh.positions;
  const indices = mesh.indices;
  const vertexCount = positions.length / 3;
  const triCount = indices.length / 3;
  let min = [Infinity, Infinity, Infinity];
  let max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < positions.length; i += 3) {
    for (let k = 0; k < 3; k++) {
      const v = positions[i + k];
      if (v < min[k]) min[k] = v;
      if (v > max[k]) max[k] = v;
    }
  }
  let vertexNormals;
  if (mesh.normals && mesh.normals.length === positions.length) {
    vertexNormals = new Float32Array(positions.length);
    for (let i = 0; i < positions.length; i += 3) {
      const l = Math.hypot(mesh.normals[i], mesh.normals[i + 1], mesh.normals[i + 2]) || 1;
      vertexNormals[i] = mesh.normals[i] / l;
      vertexNormals[i + 1] = mesh.normals[i + 1] / l;
      vertexNormals[i + 2] = mesh.normals[i + 2] / l;
    }
  } else {
    vertexNormals = new Float32Array(positions.length);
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
      const cx = positions[ic];
      const cy = positions[ic + 1];
      const cz = positions[ic + 2];
      const nx = (by - ay) * (cz - az) - (bz - az) * (cy - ay);
      const ny = (bz - az) * (cx - ax) - (bx - ax) * (cz - az);
      const nz = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
      for (const iv of [ia, ib, ic]) {
        vertexNormals[iv] += nx;
        vertexNormals[iv + 1] += ny;
        vertexNormals[iv + 2] += nz;
      }
    }
    for (let i = 0; i < vertexNormals.length; i += 3) {
      const l = Math.hypot(vertexNormals[i], vertexNormals[i + 1], vertexNormals[i + 2]) || 1;
      vertexNormals[i] /= l;
      vertexNormals[i + 1] /= l;
      vertexNormals[i + 2] /= l;
    }
  }

  const faceNormals = new Float32Array(triCount * 3);
  for (let t = 0; t < triCount; t++) {
    const ia = indices[t * 3] * 3;
    const ib = indices[t * 3 + 1] * 3;
    const ic = indices[t * 3 + 2] * 3;
    const ax = positions[ia];
    const ay = positions[ia + 1];
    const az = positions[ia + 2];
    const bx = positions[ib];
    const by = positions[ib + 1];
    const bz = positions[ib + 2];
    const cx = positions[ic];
    const cy = positions[ic + 1];
    const cz = positions[ic + 2];
    const nx = (by - ay) * (cz - az) - (bz - az) * (cy - ay);
    const ny = (bz - az) * (cx - ax) - (bx - ax) * (cz - az);
    const nz = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    const l = Math.hypot(nx, ny, nz) || 1;
    faceNormals[t * 3] = nx / l;
    faceNormals[t * 3 + 1] = ny / l;
    faceNormals[t * 3 + 2] = nz / l;
  }

  // Feature edges: merge split vertices by position, compare adjacent faces.
  const posIds = new Int32Array(vertexCount);
  const posMap = new Map();
  let nextId = 0;
  for (let i = 0; i < vertexCount; i++) {
    const key = `${Math.round(positions[i * 3] * 1000)},${Math.round(positions[i * 3 + 1] * 1000)},${Math.round(positions[i * 3 + 2] * 1000)}`;
    let id = posMap.get(key);
    if (id === undefined) {
      id = nextId++;
      posMap.set(key, id);
    }
    posIds[i] = id;
  }
  const edgeMap = new Map();
  const addEdge = (va, vb, t) => {
    const a = posIds[va];
    const b = posIds[vb];
    const lo = Math.min(a, b);
    const hi = Math.max(a, b);
    const key = `${lo}:${hi}`;
    let e = edgeMap.get(key);
    if (!e) {
      e = { va, vb, normals: [], count: 0 };
      edgeMap.set(key, e);
    }
    e.count += 1;
    e.normals.push([faceNormals[t * 3], faceNormals[t * 3 + 1], faceNormals[t * 3 + 2]]);
  };
  for (let t = 0; t < triCount; t++) {
    const a = indices[t * 3];
    const b = indices[t * 3 + 1];
    const c = indices[t * 3 + 2];
    addEdge(a, b, t);
    addEdge(b, c, t);
    addEdge(c, a, t);
  }
  const edges = [];
  for (const e of edgeMap.values()) {
    if (e.normals.length >= 2) {
      let minDot = 1;
      for (let i = 1; i < e.normals.length; i++) {
        minDot = Math.min(minDot, dot(e.normals[0], e.normals[i]));
      }
      e.minDot = minDot;
    } else {
      e.minDot = e.normals.length ? 1 : -1;
    }
    edges.push(e);
  }

  const prepared = { positions, indices, vertexNormals, faceNormals, edges, bbox: { min, max }, vertexCount, triCount };
  mesh.__lingmoPrepared = prepared;
  return prepared;
}

function makeCamera(view, prepared, width, height, margin) {
  const preset = resolveView(view);
  // The eye vector points from the target toward the camera.
  const eye = normalize(preset.eye);
  const forward = neg(eye);
  let up = preset.up;
  if (Math.abs(dot(normalize(preset.up), forward)) > 0.999) {
    up = [0, 1, 0];
    if (Math.abs(dot(normalize(up), forward)) > 0.999) up = [0, 0, 1];
  }
  const right = normalize(cross(forward, up));
  const camUp = normalize(cross(right, forward));
  const positions = prepared.positions;
  let minU = Infinity;
  let maxU = -Infinity;
  let minV = Infinity;
  let maxV = -Infinity;
  for (let i = 0; i < positions.length; i += 3) {
    const px = positions[i];
    const py = positions[i + 1];
    const pz = positions[i + 2];
    const u = px * right[0] + py * right[1] + pz * right[2];
    const v = px * camUp[0] + py * camUp[1] + pz * camUp[2];
    if (u < minU) minU = u;
    if (u > maxU) maxU = u;
    if (v < minV) minV = v;
    if (v > maxV) maxV = v;
  }
  const spanU = Math.max(0, maxU - minU);
  const spanV = Math.max(0, maxV - minV);
  const usableW = width * (1 - 2 * margin);
  const usableH = height * (1 - 2 * margin);
  const sU = spanU > 1e-9 ? usableW / spanU : Infinity;
  const sV = spanV > 1e-9 ? usableH / spanV : Infinity;
  let scale = Math.min(sU, sV);
  if (!Number.isFinite(scale)) scale = 1;
  const centerU = (minU + maxU) / 2;
  const centerV = (minV + maxV) / 2;
  const cx = width / 2 - scale * centerU;
  const cy = height / 2 + scale * centerV;
  const project = (x, y, z) => ({
    x: cx + scale * (x * right[0] + y * right[1] + z * right[2]),
    y: cy - scale * (x * camUp[0] + y * camUp[1] + z * camUp[2]),
    z: x * forward[0] + y * forward[1] + z * forward[2],
  });
  return { forward, right, camUp, scale, cx, cy, project };
}

function fillBackground(rgba, width, height, bgRgb, gradient = true) {
  const top = gradient ? mix([255, 255, 255], bgRgb, 0.22) : bgRgb;
  const bottom = gradient ? mix([255, 255, 255], bgRgb, 0.92) : bgRgb;
  for (let y = 0; y < height; y++) {
    const t = height > 1 ? y / (height - 1) : 0;
    const c = mix(top, bottom, t);
    const r = Math.round(c[0]);
    const g = Math.round(c[1]);
    const b = Math.round(c[2]);
    let idx = y * width * 4;
    for (let x = 0; x < width; x++) {
      rgba[idx] = r;
      rgba[idx + 1] = g;
      rgba[idx + 2] = b;
      rgba[idx + 3] = 255;
      idx += 4;
    }
  }
}

function downsample(rgba, width, height, ss) {
  if (ss === 1) return rgba;
  const outW = Math.floor(width / ss);
  const outH = Math.floor(height / ss);
  const out = new Uint8Array(outW * outH * 4);
  const area = ss * ss;
  for (let y = 0; y < outH; y++) {
    for (let x = 0; x < outW; x++) {
      let r = 0;
      let g = 0;
      let b = 0;
      for (let dy = 0; dy < ss; dy++) {
        let idx = ((y * ss + dy) * width + x * ss) * 4;
        for (let dx = 0; dx < ss; dx++) {
          r += rgba[idx];
          g += rgba[idx + 1];
          b += rgba[idx + 2];
          idx += 4;
        }
      }
      const o = (y * outW + x) * 4;
      out[o] = Math.round(r / area);
      out[o + 1] = Math.round(g / area);
      out[o + 2] = Math.round(b / area);
      out[o + 3] = 255;
    }
  }
  return out;
}

function drawLineDepth(depth, rgba, width, height, x0, y0, z0, x1, y1, z1, color, brush, bias) {
  // Clip in screen space (Liang–Barsky).
  let t0 = 0;
  let t1 = 1;
  const dx = x1 - x0;
  const dy = y1 - y0;
  const clip = (p, q) => {
    if (Math.abs(p) < 1e-12) return q >= 0;
    const r = q / p;
    if (p < 0) {
      if (r > t1) return false;
      if (r > t0) t0 = r;
    } else {
      if (r < t0) return false;
      if (r < t1) t1 = r;
    }
    return true;
  };
  if (!clip(-dx, x0)) return;
  if (!clip(dx, width - 1 - x0)) return;
  if (!clip(-dy, y0)) return;
  if (!clip(dy, height - 1 - y0)) return;
  const ax = x0 + dx * t0;
  const ay = y0 + dy * t0;
  const az = z0 + (z1 - z0) * t0;
  const bx = x0 + dx * t1;
  const by = y0 + dy * t1;
  const bz = z0 + (z1 - z0) * t1;
  const steps = Math.max(1, Math.ceil(Math.max(Math.abs(bx - ax), Math.abs(by - ay))));
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const px = ax + (bx - ax) * t;
    const py = ay + (by - ay) * t;
    const pz = az + (bz - az) * t - bias;
    const cx = Math.round(px);
    const cy = Math.round(py);
    for (let oy = 0; oy < brush; oy++) {
      const yy = cy + oy - Math.floor(brush / 2);
      if (yy < 0 || yy >= height) continue;
      for (let ox = 0; ox < brush; ox++) {
        const xx = cx + ox - Math.floor(brush / 2);
        if (xx < 0 || xx >= width) continue;
        const idx = yy * width + xx;
        if (pz < depth[idx]) {
          const o = idx * 4;
          rgba[o] = color[0];
          rgba[o + 1] = color[1];
          rgba[o + 2] = color[2];
          rgba[o + 3] = 255;
        }
      }
    }
  }
}

/**
 * Render a mesh from one view.
 * @param {object} mesh {positions:Float32Array, normals?:Float32Array, indices:Uint32Array}
 */
export function renderView(mesh, options = {}) {
  const prepared = prepareMesh(mesh);
  const width = Math.max(16, Math.floor(options.width ?? 900));
  const height = Math.max(16, Math.floor(options.height ?? 675));
  const ss = Math.max(1, Math.min(4, Math.floor(options.ss ?? 2)));
  const IW = width * ss;
  const IH = height * ss;
  const view = options.view ?? 'iso';
  const cam = makeCamera(view, prepared, IW, IH, options.margin ?? 0.085);
  const bg = normalizeColor(options.background || DEFAULT_BACKGROUND) || DEFAULT_BACKGROUND;
  const bgRgb = hexToRgb(bg);
  const base = hexToRgb(options.color || '#5b8def');
  const rgba = new Uint8Array(IW * IH * 4);
  fillBackground(rgba, IW, IH, bgRgb, options.gradient !== false);
  const depth = new Float32Array(IW * IH);
  depth.fill(Infinity);

  const positions = prepared.positions;
  const indices = prepared.indices;
  const vertexNormals = prepared.vertexNormals;
  const faceNormals = prepared.faceNormals;
  const vertexCount = prepared.vertexCount;

  const sx = new Float32Array(vertexCount);
  const sy = new Float32Array(vertexCount);
  const sz = new Float32Array(vertexCount);
  let zMin = Infinity;
  let zMax = -Infinity;
  for (let i = 0; i < vertexCount; i++) {
    const p = cam.project(positions[i * 3], positions[i * 3 + 1], positions[i * 3 + 2]);
    sx[i] = p.x;
    sy[i] = p.y;
    sz[i] = p.z;
    if (p.z < zMin) zMin = p.z;
    if (p.z > zMax) zMax = p.z;
  }
  const zRange = Math.max(1e-6, zMax - zMin);
  const bias = zRange * 0.0015 + 1e-6;

  // Head-light tied to the camera: upper-left-front.
  const lightDir = normalize(
    add(add(mul(cam.right, -0.42), mul(cam.camUp, 0.58)), mul(cam.forward, -0.7)),
  );
  const viewDir = neg(cam.forward);
  const half = normalize(add(lightDir, viewDir));
  const ambient = 0.36;
  const diffuse = 0.68;
  const specular = 0.22;
  const shininess = 46;
  const scale = cam.scale;
  const screenWidth = IW;
  const screenHeight = IH;

  const triCount = indices.length / 3;
  for (let t = 0; t < triCount; t++) {
    const ia = indices[t * 3];
    const ib = indices[t * 3 + 1];
    const ic = indices[t * 3 + 2];
    const x0 = sx[ia];
    const y0 = sy[ia];
    const x1 = sx[ib];
    const y1 = sy[ib];
    const x2 = sx[ic];
    const y2 = sy[ic];

    const area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if (Math.abs(area) < 1e-9) continue;
    const sign = area > 0 ? 1 : -1;

    const minX = Math.max(0, Math.floor(Math.min(x0, x1, x2)));
    const maxX = Math.min(screenWidth - 1, Math.ceil(Math.max(x0, x1, x2)));
    const minY = Math.max(0, Math.floor(Math.min(y0, y1, y2)));
    const maxY = Math.min(screenHeight - 1, Math.ceil(Math.max(y0, y1, y2)));
    if (minX > maxX || minY > maxY) continue;

    const fnx = faceNormals[t * 3];
    const fny = faceNormals[t * 3 + 1];
    const fnz = faceNormals[t * 3 + 2];
    const facing = fnx * viewDir[0] + fny * viewDir[1] + fnz * viewDir[2];
    const flip = facing < 0 ? -1 : 1;

    let n0x = vertexNormals[ia * 3] * flip;
    let n0y = vertexNormals[ia * 3 + 1] * flip;
    let n0z = vertexNormals[ia * 3 + 2] * flip;
    let n1x = vertexNormals[ib * 3] * flip;
    let n1y = vertexNormals[ib * 3 + 1] * flip;
    let n1z = vertexNormals[ib * 3 + 2] * flip;
    let n2x = vertexNormals[ic * 3] * flip;
    let n2y = vertexNormals[ic * 3 + 1] * flip;
    let n2z = vertexNormals[ic * 3 + 2] * flip;
    if (!n0x && !n0y && !n0z) {
      n0x = fnx * flip;
      n0y = fny * flip;
      n0z = fnz * flip;
    }
    if (!n1x && !n1y && !n1z) {
      n1x = fnx * flip;
      n1y = fny * flip;
      n1z = fnz * flip;
    }
    if (!n2x && !n2y && !n2z) {
      n2x = fnx * flip;
      n2y = fny * flip;
      n2z = fnz * flip;
    }

    // Edge functions: e0 = E(v0,v1), e1 = E(v1,v2), e2 = E(v2,v0)
    const e0A = -(y1 - y0);
    const e0B = x1 - x0;
    const e0C = (y1 - y0) * x0 - (x1 - x0) * y0;
    const e1A = -(y2 - y1);
    const e1B = x2 - x1;
    const e1C = (y2 - y1) * x1 - (x2 - x1) * y1;
    const e2A = -(y0 - y2);
    const e2B = x0 - x2;
    const e2C = (y0 - y2) * x2 - (x0 - x2) * y2;
    const invArea = 1 / area;
    const z0 = sz[ia];
    const z1 = sz[ib];
    const z2 = sz[ic];

    let py = minY + 0.5;
    for (let y = minY; y <= maxY; y++, py += 1) {
      let px = minX + 0.5;
      let w0 = e0A * px + e0B * py + e0C;
      let w1 = e1A * px + e1B * py + e1C;
      let w2 = e2A * px + e2B * py + e2C;
      for (let x = minX; x <= maxX; x++, px += 1, w0 += e0A, w1 += e1A, w2 += e2A) {
        if (w0 * sign < -1e-6 || w1 * sign < -1e-6 || w2 * sign < -1e-6) continue;
        const b0 = w1 * invArea;
        const b1 = w2 * invArea;
        const b2 = w0 * invArea;
        const z = b0 * z0 + b1 * z1 + b2 * z2;
        const idx = y * screenWidth + x;
        if (z >= depth[idx]) continue;
        let nx = n0x * b0 + n1x * b1 + n2x * b2;
        let ny = n0y * b0 + n1y * b1 + n2y * b2;
        let nz = n0z * b0 + n1z * b1 + n2z * b2;
        const nl = Math.hypot(nx, ny, nz);
        if (nl < 1e-9) {
          nx = fnx;
          ny = fny;
          nz = fnz;
        } else {
          nx /= nl;
          ny /= nl;
          nz /= nl;
        }
        const ndl = Math.max(0, nx * lightDir[0] + ny * lightDir[1] + nz * lightDir[2]);
        const ndv = Math.max(0, nx * viewDir[0] + ny * viewDir[1] + nz * viewDir[2]);
        let spec = 0;
        if (ndv > 0 && ndl > 0) {
          const ndh = Math.max(0, nx * half[0] + ny * half[1] + nz * half[2]);
          spec = Math.pow(ndh, shininess) * specular;
        }
        const shade = ambient + diffuse * ndl;
        const r = Math.min(255, Math.round(base[0] * shade + 255 * spec));
        const g = Math.min(255, Math.round(base[1] * shade + 255 * spec));
        const b = Math.min(255, Math.round(base[2] * shade + 255 * spec));
        depth[idx] = z;
        const o = idx * 4;
        rgba[o] = r;
        rgba[o + 1] = g;
        rgba[o + 2] = b;
        rgba[o + 3] = 255;
      }
    }
  }

  if (options.edges !== false) {
    const edgeColor = [31, 38, 52];
    const brush = Math.max(1, Math.round(ss * (options.edgeWidth ?? 1.15)));
    const threshold = options.edgeAngle ?? 25;
    const cosThreshold = Math.cos((threshold * Math.PI) / 180);
    for (const e of prepared.edges) {
      if (e.count === 2 && e.minDot !== undefined && e.minDot >= cosThreshold) continue;
      const a = e.va;
      const b = e.vb;
      drawLineDepth(
        depth,
        rgba,
        IW,
        IH,
        sx[a],
        sy[a],
        sz[a],
        sx[b],
        sy[b],
        sz[b],
        edgeColor,
        brush,
        bias,
      );
    }
  }

  const out = downsample(rgba, IW, IH, ss);
  return { width, height, rgba: out, view, ss, camera: { scale, right: cam.right, up: cam.camUp, forward: cam.forward } };
}

export function renderPNG(mesh, options = {}) {
  const { width, height, rgba } = renderView(mesh, options);
  return { buffer: encodePNG(width, height, rgba), width, height, view: options.view ?? 'iso' };
}

/**
 * Compose several orthographic views into one contact sheet.
 * Order is row-major: e.g. iso, front, top, right.
 */
export function renderSheetRGBA(mesh, options = {}) {
  const views = options.views || ['iso', 'front', 'top', 'right'];
  const width = Math.max(32, Math.floor(options.width ?? 1400));
  const height = Math.max(32, Math.floor(options.height ?? 1050));
  const gap = Math.max(0, Math.floor(options.gap ?? 10));
  const cols = Math.max(1, options.cols ?? Math.ceil(Math.sqrt(views.length)));
  const rows = Math.ceil(views.length / cols);
  const cellW = Math.floor((width - gap * (cols + 1)) / cols);
  const cellH = Math.floor((height - gap * (rows + 1)) / rows);
  const bg = normalizeColor(options.background || DEFAULT_BACKGROUND) || DEFAULT_BACKGROUND;
  const bgRgb = hexToRgb(bg);
  const canvas = new Uint8Array(width * height * 4);
  fillBackground(canvas, width, height, bgRgb, options.gradient !== false);
  const cells = [];
  for (let i = 0; i < views.length; i++) {
    const view = views[i];
    const rendered = renderView(mesh, {
      ...options,
      view,
      width: cellW,
      height: cellH,
      ss: options.ss ?? 2,
    });
    const cx = gap + (i % cols) * (cellW + gap);
    const cy = gap + Math.floor(i / cols) * (cellH + gap);
    const src = rendered.rgba;
    for (let y = 0; y < rendered.height; y++) {
      const from = y * rendered.width * 4;
      const to = ((cy + y) * width + cx) * 4;
      canvas.set(src.subarray(from, from + rendered.width * 4), to);
    }
    cells.push({ view, x: cx, y: cy, width: cellW, height: cellH });
  }
  return { width, height, rgba: canvas, views, cells };
}

export function renderSheetPNG(mesh, options = {}) {
  const sheet = renderSheetRGBA(mesh, options);
  return {
    buffer: encodePNG(sheet.width, sheet.height, sheet.rgba),
    width: sheet.width,
    height: sheet.height,
    views: sheet.views,
    cells: sheet.cells,
  };
}
