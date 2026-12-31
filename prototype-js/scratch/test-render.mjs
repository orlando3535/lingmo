import fs from 'node:fs';
import { buildModel } from '../src/model.js';
import { renderPNG, renderSheetPNG } from '../src/render.js';

fs.mkdirSync('out', { recursive: true });
const src = '(part "test" (color "#f59e0b") (subtract (fillet (box [60 40 25]) :r 3 :seg 24) (move [30 20 0] (cylinder 30 8 :center true :seg 48))))';
const t0 = performance.now();
const built = buildModel({ source: src });
console.log('build', built.ok, 'ms', (performance.now() - t0).toFixed(0), built.ok ? built.result.model.metrics : built.error);
if (!built.ok) process.exit(1);
for (const [name, opts] of [
  ['iso', { view: 'iso', width: 900, height: 675, ss: 2 }],
  ['front', { view: 'front', width: 900, height: 675, ss: 2 }],
  ['sheet', { sheet: true, views: ['iso', 'front', 'top', 'right'], width: 1400, height: 1050, ss: 2 }],
]) {
  const t = performance.now();
  if (name === 'sheet') {
    const r = renderSheetPNG(built.mesh, { ...opts, color: built.result.model.color });
    fs.writeFileSync(`out/test-${name}.png`, r.buffer);
    console.log(name, r.width, r.height, 'ms', (performance.now() - t).toFixed(0), 'bytes', r.buffer.length);
  } else {
    const r = renderPNG(built.mesh, { ...opts, color: built.result.model.color });
    fs.writeFileSync(`out/test-${name}.png`, r.buffer);
    console.log(name, r.width, r.height, 'ms', (performance.now() - t).toFixed(0), 'bytes', r.buffer.length);
  }
}
