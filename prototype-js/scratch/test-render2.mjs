import fs from 'node:fs';
import { buildModel } from '../src/model.js';
import { renderPNG, renderSheetPNG } from '../src/render.js';

fs.mkdirSync('out', { recursive: true });
const src = '(part "test" (color "#5b8def") (subtract (box [60 40 25]) (move [30 20 0] (cylinder 60 8 :center true :seg 48))))';
const built = buildModel({ source: src });
console.log('build', built.ok, built.ok ? built.result.model.metrics : built.error);
if (!built.ok) process.exit(1);
const r = renderPNG(built.mesh, { view: 'iso', width: 900, height: 675, ss: 2, color: built.result.model.color });
fs.writeFileSync('out/test-hole.png', r.buffer);
const s = renderSheetPNG(built.mesh, { sheet: true, views: ['iso', 'front', 'top', 'right'], width: 1400, height: 1050, ss: 2, color: built.result.model.color });
fs.writeFileSync('out/test-hole-sheet.png', s.buffer);
console.log('done');
