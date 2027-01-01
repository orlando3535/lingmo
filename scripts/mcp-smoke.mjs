// MCP smoke test: exercises the Rust engine over the real stdio protocol.
// Usage: node scripts/mcp-smoke.mjs [path-to-lingmo]
import { spawn } from 'node:child_process';
import readline from 'node:readline';

const exe = process.argv[2] || 'target/debug/lingmo.exe';
const child = spawn(exe, ['mcp'], { stdio: ['pipe', 'pipe', 'pipe'] });
let stderr = '';
child.stderr.on('data', (chunk) => {
  stderr += chunk.toString();
});

const pending = new Map();
let nextId = 1;

readline.createInterface({ input: child.stdout }).on('line', (line) => {
  if (!line.trim()) return;
  let message;
  try {
    message = JSON.parse(line);
  } catch (error) {
    console.error('non-JSON line from server:', line);
    process.exitCode = 1;
    return;
  }
  if (message.id !== undefined && pending.has(message.id)) {
    const { resolve, reject } = pending.get(message.id);
    pending.delete(message.id);
    if (message.error) reject(new Error(JSON.stringify(message.error)));
    else resolve(message.result);
  }
});

function send(method, params, timeoutMs = 120000) {
  const id = nextId++;
  const payload = { jsonrpc: '2.0', id, method, params };
  child.stdin.write(JSON.stringify(payload) + '\n');
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`timeout waiting for ${method}`));
    }, timeoutMs);
    pending.set(id, {
      resolve: (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      reject: (error) => {
        clearTimeout(timer);
        reject(error);
      },
    });
  });
}

function notify(method, params) {
  child.stdin.write(JSON.stringify({ jsonrpc: '2.0', method, params }) + '\n');
}

function assert(condition, message) {
  if (!condition) throw new Error(`assertion failed: ${message}`);
}

try {
  const init = await send('initialize', {
    protocolVersion: '2024-11-05',
    capabilities: {},
    clientInfo: { name: 'mcp-smoke', version: '0.1.0' },
  });
  assert(init.serverInfo.name === 'lingmo', 'serverInfo.name');
  assert(init.capabilities.tools, 'tools capability');
  notify('notifications/initialized', {});
  console.log('initialize:', init.serverInfo.name, init.serverInfo.version, init.protocolVersion);

  const listed = await send('tools/list', {});
  const names = listed.tools.map((t) => t.name);
  assert(names.includes('ling_run') && names.includes('ling_set'), 'tools listed');
  console.log('tools:', names.join(', '));

  const manual = await send('tools/call', { name: 'ling_manual', arguments: {} });
  assert(manual.content[0].text.includes('LingMo'), 'manual content');
  console.log('manual chars:', manual.content[0].text.length);

  const caps = await send('tools/call', { name: 'ling_capabilities', arguments: {} });
  assert(
    caps.content[0].text.includes('manifold3d') || caps.content[0].text.includes('OpenCASCADE'),
    'capabilities content',
  );
  const capsJson = JSON.parse(caps.content[0].text);
  console.log('capabilities chars:', caps.content[0].text.length, 'kernel', capsJson.kernel);

  const examples = await send('tools/call', {
    name: 'ling_examples',
    arguments: { name: 'gear' },
  });
  assert(JSON.parse(examples.content[0].text).source.includes('(use "std")'), 'example source');
  console.log('example gear loaded');

  const source = [
    '(use "std")',
    '(part "mcp-demo"',
    '  (param teeth 10)',
    '  (param r 26)',
    '  (color "#0ea5e9")',
    '  (gear :teeth teeth :r r :tooth-h 7 :tooth-w 5 :t 7 :bore 9))',
  ].join('\n');

  const run = await send('tools/call', {
    name: 'ling_run',
    arguments: { source, render: true },
  });
  assert(!run.isError, 'ling_run success');
  const runText = run.content.find((c) => c.type === 'text');
  const runImage = run.content.find((c) => c.type === 'image');
  assert(runText, 'ling_run text');
  assert(runImage && runImage.mimeType === 'image/png' && runImage.data.length > 1000, 'ling_run image');
  const runJson = JSON.parse(runText.text);
  assert(runJson.ok && runJson.model.params.some((p) => p.name === 'teeth'), 'ling_run params');
  console.log('ling_run:', runJson.id, 'volume', runJson.model.metrics.volume, 'image bytes', runImage.data.length);

  const set = await send('tools/call', {
    name: 'ling_set',
    arguments: { params: { teeth: 14 }, render: true },
  });
  assert(!set.isError, 'ling_set success');
  const setJson = JSON.parse(set.content.find((c) => c.type === 'text').text);
  assert(setJson.id !== runJson.id, 'ling_set changed model');
  assert(setJson.model.params.find((p) => p.name === 'teeth').value === 14, 'teeth updated');
  console.log('ling_set:', setJson.id, 'volume', setJson.model.metrics.volume);

  const render = await send('tools/call', {
    name: 'ling_render',
    arguments: { view: 'sheet', width: 800, height: 600 },
  });
  assert(!render.isError && render.content.some((c) => c.type === 'image'), 'sheet render');
  console.log('ling_render: sheet image ok');

  const turntable = await send('tools/call', {
    name: 'ling_render',
    arguments: { turntable: true, frames: 8, elevation: 20, width: 800, height: 600 },
  });
  assert(!turntable.isError && turntable.content.some((c) => c.type === 'image'), 'turntable render');
  console.log('ling_render: turntable image ok');

  const custom = await send('tools/call', {
    name: 'ling_render',
    arguments: { azimuth: 30, elevation: 15, transparent: true, material: 'metal', environment: 'soft', width: 400, height: 300 },
  });
  assert(!custom.isError && custom.content.some((c) => c.type === 'image'), 'custom render');
  console.log('ling_render: custom angle + transparent + metal ok');

  const exported = await send('tools/call', {
    name: 'ling_export',
    arguments: { format: 'stl', name: 'mcp-demo' },
  });
  assert(!exported.isError, 'ling_export success');
  const exportJson = JSON.parse(exported.content[0].text);
  assert(exportJson.bytes > 84, 'stl bytes');
  console.log('ling_export:', exportJson.path, exportJson.bytes, 'bytes');

  const glb = await send('tools/call', {
    name: 'ling_export',
    arguments: { format: 'glb', name: 'mcp-demo-glb' },
  });
  assert(!glb.isError, 'ling_export glb success');
  const glbJson = JSON.parse(glb.content[0].text);
  assert(glbJson.bytes > 1000, 'glb bytes');
  console.log('ling_export glb:', glbJson.path, glbJson.bytes, 'bytes');

  if (capsJson.kernel.includes('OpenCASCADE')) {
    const step = await send('tools/call', {
      name: 'ling_export',
      arguments: { format: 'step', name: 'mcp-demo-step' },
    });
    assert(!step.isError, 'ling_export step success');
    const stepJson = JSON.parse(step.content[0].text);
    assert(stepJson.bytes > 1000, 'step bytes');
    console.log('ling_export step:', stepJson.path, stepJson.bytes, 'bytes');
  }

  const bad = await send('tools/call', {
    name: 'ling_run',
    arguments: { source: '(part "bad" (box [1 2 3]' },
  });
  assert(bad.isError, 'error result is flagged');
  assert(bad.content[0].text.includes('PARSE_UNCLOSED'), 'parse error surfaced');
  console.log('error loop: PARSE_UNCLOSED ok');

  console.log('MCP smoke: OK');
} catch (error) {
  console.error('MCP smoke FAILED:', error);
  if (stderr) console.error('server stderr:\n' + stderr);
  process.exitCode = 1;
} finally {
  child.stdin.end();
  child.kill();
}
