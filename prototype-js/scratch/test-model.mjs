import { buildModel, evaluateAST } from '../src/model.js';

const cases = [
  ['box', '(part "box" (box [10 20 30]))'],
  ['hole', '(part "plate" (subtract (box [40 30 10]) (move [20 15 0] (cylinder 20 6 :center true))))'],
  ['params', '(part "p" (param w 10 "width") (box [w 20 30]))'],
  ['component', '(component a (param w 10) (box [w 5 5])) (part "p" (a :w 20))'],
  ['if', '(part "p" (if true (box [1 2 3]) (box [4 5 6])))'],
  ['extrude', '(part "p" (extrude (circle 5) :h 10))'],
  ['revolve', '(part "p" (revolve (square [5 10]) :angle 360))'],
  ['poly', '(part "p" (extrude (poly [[0 0] [10 0] [10 10]]) :h 5))'],
  ['fillet', '(part "p" (fillet (box [40 30 20]) :r 2 :seg 24))'],
  ['chamfer', '(part "p" (chamfer (box [40 30 20]) :c 1.5))'],
  ['pattern', '(part "p" (pattern (box [10 10 10]) :count 3 :step [15 0 0]))'],
  ['math', '(part "p" (param w 10) (box [(* w 2) (+ 1 2 3) (/ 100 10)]))'],
  ['color', '(part "p" (color "#ff7f50") (box [1 2 3]))'],
];
for (const [name, src] of cases) {
  const r = buildModel({ source: src });
  if (!r.ok) {
    console.log('FAIL', name, JSON.stringify(r.error.errors[0], null, 2));
  } else {
    const m = r.result.model;
    console.log('OK', name, 'vol', m.metrics.volume, 'bbox', JSON.stringify(m.metrics.size), 'tri', m.metrics.triangles, 'params', m.params.map(p => p.name + '=' + p.value).join(','), 'color', m.color);
  }
}
const r2 = buildModel({ source: cases[2][1], params: { w: 25 } });
console.log('override w', r2.ok ? r2.result.model.params : r2.error);
const r3 = buildModel({ source: cases[2][1], params: { foo: 25 } });
console.log('unknown param', r3.ok ? 'unexpected ok' : r3.error.errors[0]);
TryComponentError();
function TryComponentError() {
  const r = buildModel({ source: '(part "p" (box [1 2 3] :zz 1))' });
  console.log('kw error', r.ok ? 'ok?' : JSON.stringify(r.error.errors[0], null, 2));
  const r2 = buildModel({ source: '(part "p" (box [1 2 3]' });
  console.log('parse error', r2.ok ? 'ok?' : JSON.stringify(r2.error.errors[0], null, 2));
}
