// HTTP smoke test for a running LingMo server.
// Usage: node scripts/http-smoke.mjs [baseUrl]
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';

const base = (process.argv[2] || 'http://127.0.0.1:4317').replace(/\/$/, '');

function assert(condition, message) {
  if (!condition) throw new Error(`assertion failed: ${message}`);
}

async function getJson(path) {
  const response = await fetch(base + path);
  const text = await response.text();
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    throw new Error(`${path} did not return JSON (HTTP ${response.status}): ${text.slice(0, 200)}`);
  }
  return { response, json };
}

const health = await getJson('/api/health');
assert(
  health.json.ok &&
    (health.json.kernel.includes('manifold3d') || health.json.kernel.includes('OpenCASCADE')),
  'health',
);
console.log('kernel:', health.json.kernelName, health.json.kernel);

const manual = await fetch(base + '/api/manual');
assert(manual.ok && (await manual.text()).includes('LingMo'), 'manual');

const capabilities = await getJson('/api/capabilities');
assert(capabilities.json.groups.some((g) => g.group === 'shape'), 'capabilities');

const examples = await getJson('/api/examples');
assert(examples.json.examples.some((e) => e.name === 'gear'), 'examples');

const example = await getJson('/api/examples/gear');
assert(example.json.source.includes('(use "std")'), 'example source');

const source = [
  '(use "std")',
  '(part "http-demo"',
  '  (param teeth 10)',
  '  (param r 26)',
  '  (color "#22c55e")',
  '  (gear :teeth teeth :r r :tooth-h 7 :tooth-w 5 :t 7 :bore 9))',
].join('\n');

const runResponse = await fetch(base + '/api/run', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ source }),
});
const run = await runResponse.json();
assert(run.ok, 'run ok');
assert(
  run.links && run.links.render && run.links.sheet && run.links.stl && run.links.glb,
  'links',
);
const id = run.id;
console.log('run:', id, 'volume', run.model.metrics.volume, 'triangles', run.model.metrics.triangles);

const mesh = await getJson(`/api/model/${id}/mesh`);
assert(mesh.json.positions.length === mesh.json.vertexCount * 3, 'mesh positions');
assert(mesh.json.indices.length === mesh.json.triangleCount * 3, 'mesh indices');

const png = await fetch(`${base}/api/model/${id}/render?view=iso&w=400&h=300`);
const pngBytes = new Uint8Array(await png.arrayBuffer());
assert(png.headers.get('content-type') === 'image/png', 'render content type');
assert(pngBytes[0] === 0x89 && pngBytes[1] === 0x50 && pngBytes[2] === 0x4e && pngBytes[3] === 0x47, 'png magic');
console.log('render:', pngBytes.length, 'bytes');

const red = new Uint8Array(
  await (
    await fetch(
      `${base}/api/model/${id}/render?view=iso&w=200&h=150&color=%23ff0000&background=%23ffffff&shadow=0&gradient=0`,
    )
  ).arrayBuffer(),
);
const green = new Uint8Array(
  await (
    await fetch(
      `${base}/api/model/${id}/render?view=iso&w=200&h=150&color=%2300ff00&background=%23ffffff&shadow=0&gradient=0`,
    )
  ).arrayBuffer(),
);
assert(
  red.length !== green.length || red.some((byte, index) => byte !== green[index]),
  'query color decoding',
);
console.log('query colors: differ');

const sheet = await fetch(`${base}/api/model/${id}/render?sheet=1&w=800&h=600`);
const sheetBytes = new Uint8Array(await sheet.arrayBuffer());
assert(sheetBytes[0] === 0x89 && sheetBytes.length > 5000, 'sheet png');
console.log('sheet:', sheetBytes.length, 'bytes');

const turntable = await fetch(`${base}/api/model/${id}/render?turntable=1&frames=6&w=600&h=450`);
const turntableBytes = new Uint8Array(await turntable.arrayBuffer());
assert(turntableBytes[0] === 0x89 && turntableBytes.length > 5000, 'turntable png');
console.log('turntable:', turntableBytes.length, 'bytes');

const custom = await fetch(`${base}/api/model/${id}/render?azimuth=30&elevation=15&transparent=1&material=metal&environment=soft&w=300&h=200`);
const customBytes = new Uint8Array(await custom.arrayBuffer());
assert(customBytes[0] === 0x89 && customBytes.length > 500, 'custom/transparent/material png');
console.log('custom transparent metal:', customBytes.length, 'bytes');

const stl = await fetch(`${base}/api/model/${id}/export?format=stl`);
const stlBytes = new Uint8Array(await stl.arrayBuffer());
assert(stlBytes.length === 84 + mesh.json.triangleCount * 50, 'stl size');
console.log('stl:', stlBytes.length, 'bytes');

if (health.json.supportsStep) {
  assert(run.links.step, 'http links should include step for a B-rep kernel');
  const step = await fetch(`${base}/api/model/${id}/export?format=step`);
  const stepText = await step.text();
  assert(step.status === 200 && stepText.startsWith('ISO-10303-21'), 'step export');
  console.log('step:', stepText.length, 'chars');
}

const withParams = await fetch(base + '/api/run', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ source, params: { teeth: 12 } }),
});
const paramRun = await withParams.json();
assert(paramRun.ok && paramRun.id !== run.id, 'params change model');
assert(paramRun.model.params.find((p) => p.name === 'teeth').value === 12, 'param value');
assert(
  paramRun.timing && paramRun.timing.cacheHits > 0,
  'incremental engine should reuse cached feature nodes across requests',
);
console.log(
  'params:',
  paramRun.id,
  'volume',
  paramRun.model.metrics.volume,
  'cacheHits',
  paramRun.timing.cacheHits,
  'cacheMisses',
  paramRun.timing.cacheMisses,
);

const bad = await fetch(base + '/api/run', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ source: '(part "bad" (box [1 2 3]' }),
});
const badRun = await bad.json();
assert(badRun.ok === false && badRun.errors[0].code === 'PARSE_UNCLOSED', 'error response');
console.log('error:', badRun.errors[0].code);

const missing = await fetch(`${base}/api/model/nope/render`);
assert(missing.status === 404, 'missing model 404');

const root = await fetch(base + '/');
const rootText = await root.text();
assert(root.status === 200 && rootText.includes('CG 工作台'), 'UI root should be served');
const appJs = await fetch(base + '/app.js');
assert(appJs.ok && (await appJs.text()).includes('OrbitControls'), 'UI app asset');
const threeJs = await fetch(base + '/vendor/three.module.js');
assert(threeJs.ok, 'Three.js vendor asset');

console.log('ui: 200');

const sceneSource = `
(part "http-tone"
  (scene
    (paint "#ff0000" (box [10 10 10]) :material "matte")
    (paint "#0000ff" (move [20 0 0] (box [10 10 10])) :material "glossy")))`;
const sceneRunResponse = await fetch(base + '/api/run', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ source: sceneSource }),
});
const sceneRun = await sceneRunResponse.json();
assert(sceneRun.ok && sceneRun.model.multiColor && sceneRun.model.parts.length === 2, 'scene run');
const sceneMesh = await getJson(`/api/model/${sceneRun.id}/mesh`);
assert(sceneMesh.json.colors.length === sceneMesh.json.positions.length / 3, 'mesh colors');
assert(sceneMesh.json.materials.length === sceneMesh.json.positions.length / 3, 'mesh materials');
assert(sceneMesh.json.materialPalette.join(',') === 'matte,glossy', 'material palette');
assert(sceneMesh.json.partRanges.length === 2, 'scene part ranges');
assert(
  sceneMesh.json.partRanges.reduce((sum, range) => sum + range.indexCount, 0) ===
    sceneMesh.json.indices.length,
  'scene part ranges should cover the combined index buffer',
);
console.log('scene mesh: colors + materials + part ranges');

const blockedAi = await fetch(base + '/api/ai/chat', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ baseUrl: 'http://127.0.0.1:1', model: 'x', messages: [{ role: 'user', content: 'hi' }] }),
});
assert(blockedAi.status === 403, 'AI proxy should reject non-workbench requests');

const cgExample = await getJson('/api/examples/cg-scene');
const cgRunResponse = await fetch(base + '/api/run', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ source: cgExample.json.source }),
});
const cgRun = await cgRunResponse.json();
assert(
  cgRun.ok && cgRun.model.solid === false && cgRun.model.parts[1].geometry === 'mesh',
  'mesh scene should not claim a B-rep solid',
);
assert(cgRun.model.parts[1].name === 'robot', 'mesh scene part name');
assert(!cgRun.links.step && !cgRun.links.svg, 'mesh scene should omit step/svg links');
const cgStl = await fetch(`${base}/api/model/${cgRun.id}/export?format=stl`);
assert(cgStl.ok && (await cgStl.arrayBuffer()).byteLength > 1000, 'mesh scene STL export');
assert(cgRun.links.glb, 'mesh scene GLB link');
const cgGlb = await fetch(`${base}/api/model/${cgRun.id}/export?format=glb`);
const cgGlbBytes = new Uint8Array(await cgGlb.arrayBuffer());
assert(
  cgGlb.ok &&
    cgGlbBytes.length > 1000 &&
    String.fromCharCode(...cgGlbBytes.slice(0, 4)) === 'glTF',
  'mesh scene GLB export',
);
console.log('glb:', cgGlbBytes.length, 'bytes');
if (health.json.supportsStep) {
  const cgStep = await fetch(`${base}/api/model/${cgRun.id}/export?format=step`);
  assert(cgStep.status === 400, 'mesh scene STEP should be rejected');
}
console.log('mesh scene:', cgRun.model.parts.length, 'parts (CAD + OBJ)');

const glbExample = await getJson('/api/examples/cg-scene-glb');
const glbRunResponse = await fetch(base + '/api/run', {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ source: glbExample.json.source }),
});
const glbRun = await glbRunResponse.json();
assert(
  glbRun.ok &&
    glbRun.model.solid === false &&
    glbRun.model.parts.length === 7 &&
    glbRun.model.parts[1].geometry === 'mesh' &&
    glbRun.model.parts[1].name === 'robot/head',
  'GLB mesh scene with split nodes',
);
console.log('mesh scene:', glbRun.model.parts.length, 'parts (CAD + split GLB)');

const transformedResponse = await fetch(`${base}/api/run`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({
    source: glbExample.json.source,
    partTransforms: { 'robot/head': { translate: [0, 0, 20] } },
  }),
});
const transformed = await transformedResponse.json();
assert(
  transformed.ok &&
    transformed.id !== glbRun.id &&
    transformed.model.metrics.boundingBox.max[2] >
      glbRun.model.metrics.boundingBox.max[2],
  'part transform should move the selected GLB node',
);
console.log('part transform:', transformed.id, 'maxZ', transformed.model.metrics.boundingBox.max[2]);

const noHeader = await fetch(`${base}/api/assets`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: '{}',
});
assert(noHeader.status === 403, 'asset upload should require the workbench header');

const badType = await fetch(`${base}/api/assets`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json', 'X-LingMo-UI': '1' },
  body: JSON.stringify({ name: 'notes.txt', data: 'aGVsbG8=' }),
});
assert(badType.status === 400, 'asset upload should reject unsupported extensions');

const upload = await fetch(`${base}/api/assets`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json', 'X-LingMo-UI': '1' },
  body: JSON.stringify({
    name: 'node-transform.glb',
    data: readFileSync('examples/assets/node-transform.glb').toString('base64'),
  }),
});
const uploadJson = await upload.json();
assert(
  upload.ok && uploadJson.ok && uploadJson.path.startsWith('out/uploads/') && uploadJson.kind === 'glb',
  'asset upload',
);
const uploadedRun = await fetch(`${base}/api/run`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({
    source: `(part "uploaded" (import-glb "${uploadJson.path}" :split true))`,
  }),
});
const uploadedRunJson = await uploadedRun.json();
assert(
  uploadedRunJson.ok && uploadedRunJson.model.parts.length === 2,
  'uploaded GLB should run and split',
);
console.log('upload:', uploadJson.path, uploadJson.bytes, 'bytes; split parts', uploadedRunJson.model.parts.length);

const mock = createServer((request, response) => {
  let body = '';
  request.on('data', (chunk) => {
    body += chunk;
  });
  request.on('end', () => {
    if (request.method === 'POST' && request.url === '/v1/chat/completions') {
      response.writeHead(200, { 'Content-Type': 'application/json' });
      response.end(
        JSON.stringify({
          id: 'mock',
          model: 'mock-lingmo',
          choices: [
            {
              message: {
                role: 'assistant',
                content: '(part "mock-ai" (box [10 10 10]))',
              },
            },
          ],
        }),
      );
    } else {
      response.writeHead(404, { 'Content-Type': 'application/json' });
      response.end('{}');
    }
  });
});
await new Promise((resolve) => mock.listen(0, '127.0.0.1', resolve));
const mockPort = mock.address().port;
try {
  const aiResponse = await fetch(base + '/api/ai/chat', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-LingMo-UI': '1' },
    body: JSON.stringify({
      baseUrl: `http://127.0.0.1:${mockPort}/v1`,
      model: 'mock-model',
      apiKey: 'test-key',
      messages: [{ role: 'user', content: 'hi' }],
    }),
  });
  const ai = await aiResponse.json();
  assert(ai.ok && ai.content.includes('mock-ai') && ai.model === 'mock-lingmo', 'AI proxy');
  console.log('ai proxy:', ai.model, ai.content.length, 'chars');
} finally {
  await new Promise((resolve) => mock.close(resolve));
}

console.log('HTTP smoke: OK');
