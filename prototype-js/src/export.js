/**
 * Mesh exports. Manifold recommends 3MF, but STL/OBJ are what most slicers and
 * CAD tools accept today; STEP/B-rep export is on the roadmap for the second
 * kernel backend.
 */

function faceNormal(positions, ia, ib, ic) {
  const ax = positions[ia];
  const ay = positions[ia + 1];
  const az = positions[ia + 2];
  const bx = positions[ib];
  const by = positions[ib + 1];
  const bz = positions[ib + 2];
  const cx = positions[ic];
  const cy = positions[ic + 1];
  const cz = positions[ic + 2];
  let nx = (by - ay) * (cz - az) - (bz - az) * (cy - ay);
  let ny = (bz - az) * (cx - ax) - (bx - ax) * (cz - az);
  let nz = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
  const l = Math.hypot(nx, ny, nz);
  if (l > 1e-12) {
    nx /= l;
    ny /= l;
    nz /= l;
  } else {
    nx = ny = nz = 0;
  }
  return [nx, ny, nz];
}

export function meshToSTL(mesh, name = 'lingmo') {
  const positions = mesh.positions;
  const indices = mesh.indices;
  const triCount = indices.length / 3;
  const buffer = Buffer.alloc(84 + triCount * 50);
  buffer.write(`LingMo ${name}`.slice(0, 79), 0, 'ascii');
  buffer.writeUInt32LE(triCount, 80);
  let offset = 84;
  for (let t = 0; t < triCount; t++) {
    const ia = indices[t * 3] * 3;
    const ib = indices[t * 3 + 1] * 3;
    const ic = indices[t * 3 + 2] * 3;
    const n = faceNormal(positions, ia, ib, ic);
    for (const v of n) {
      buffer.writeFloatLE(v, offset);
      offset += 4;
    }
    for (const idx of [ia, ib, ic]) {
      for (let k = 0; k < 3; k++) {
        buffer.writeFloatLE(positions[idx + k], offset);
        offset += 4;
      }
    }
    buffer.writeUInt16LE(0, offset);
    offset += 2;
  }
  return buffer;
}

export function meshToOBJ(mesh, name = 'lingmo') {
  const positions = mesh.positions;
  const normals = mesh.normals;
  const indices = mesh.indices;
  const out = [];
  out.push(`# LingMo export`);
  out.push(`# units: millimetres`);
  out.push(`o ${name.replace(/\s+/g, '_')}`);
  for (let i = 0; i < positions.length; i += 3) {
    out.push(`v ${positions[i]} ${positions[i + 1]} ${positions[i + 2]}`);
  }
  if (normals && normals.length === positions.length) {
    for (let i = 0; i < normals.length; i += 3) {
      out.push(`vn ${normals[i]} ${normals[i + 1]} ${normals[i + 2]}`);
    }
    for (let t = 0; t < indices.length; t += 3) {
      const a = indices[t] + 1;
      const b = indices[t + 1] + 1;
      const c = indices[t + 2] + 1;
      out.push(`f ${a}//${a} ${b}//${b} ${c}//${c}`);
    }
  } else {
    for (let t = 0; t < indices.length; t += 3) {
      out.push(`f ${indices[t] + 1} ${indices[t + 1] + 1} ${indices[t + 2] + 1}`);
    }
  }
  out.push('');
  return out.join('\n');
}

export function meshToJSON(mesh) {
  return {
    positions: Array.from(mesh.positions),
    indices: Array.from(mesh.indices),
    normals: mesh.normals ? Array.from(mesh.normals) : null,
    vertexCount: mesh.positions.length / 3,
    triangleCount: mesh.indices.length / 3,
  };
}

export function exportMesh(mesh, format, name = 'lingmo') {
  const f = String(format || '').toLowerCase();
  if (f === 'stl') {
    return {
      format: 'stl',
      mime: 'model/stl',
      extension: 'stl',
      data: meshToSTL(mesh, name),
    };
  }
  if (f === 'obj') {
    return {
      format: 'obj',
      mime: 'text/plain',
      extension: 'obj',
      data: Buffer.from(meshToOBJ(mesh, name), 'utf8'),
    };
  }
  throw new Error(`不支持的导出格式 '${format}'。目前支持：stl、obj。`);
}
