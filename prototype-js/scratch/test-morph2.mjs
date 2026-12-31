import Module from 'manifold-3d';
const wasm = typeof Module === 'function' ? await Module() : Module;
wasm.setup();
const { Manifold, CrossSection } = wasm;
const box = Manifold.cube([40, 30, 20], false);

for (const seg of [16, 24, 32, 48]) {
  const sph = Manifold.sphere(2, seg);
  let t = performance.now();
  const ero = box.minkowskiDifference(sph);
  const tE = performance.now() - t;
  t = performance.now();
  const opn = ero.minkowskiSum(sph);
  const tD = performance.now() - t;
  console.log(`seg=${seg} erosion=${tE.toFixed(0)}ms dilation=${tD.toFixed(0)}ms vol=${opn.volume().toFixed(2)} tri=${opn.numTri()} bbox=${JSON.stringify(opn.boundingBox())}`);
}

// chamfer proper order
const c = 1.5;
const octa = Manifold.hull([[c,0,0],[-c,0,0],[0,c,0],[0,-c,0],[0,0,c],[0,0,-c]]);
let t = performance.now();
const ch = box.minkowskiDifference(octa).minkowskiSum(octa);
console.log(`chamfer octa ${ (performance.now()-t).toFixed(0)}ms vol=${ch.volume().toFixed(2)} tri=${ch.numTri()} bbox=${JSON.stringify(ch.boundingBox())}`);

// pocket through hole, proper opening
const pocket = Manifold.cube([40,30,20], false).subtract(Manifold.cylinder(21, 6, 6, 32, false).translate([20,15,-0.5]));
for (const seg of [16, 24]) {
  const sph = Manifold.sphere(2, seg);
  t = performance.now();
  const p1 = pocket.minkowskiDifference(sph);
  const tE = performance.now()-t;
  t = performance.now();
  const p2 = p1.minkowskiSum(sph);
  console.log(`pocket seg=${seg} erosion=${tE.toFixed(0)}ms dilation=${(performance.now()-t).toFixed(0)}ms vol=${p2.volume().toFixed(2)} tri=${p2.numTri()}`);
}

// 3D shell with box - erosion, erode operator time
t = performance.now();
const ero = box.minkowskiDifference(Manifold.sphere(2, 24));
const shell = box.subtract(ero);
console.log(`shell ${(performance.now()-t).toFixed(0)}ms vol=${shell.volume().toFixed(2)} tri=${shell.numTri()}`);

// extrude with rounded cross-section (post fillet)
const sq = CrossSection.square([40,30], false);
const open2d = sq.offset(-2, 'Round', 2, 32).offset(2, 'Round', 2, 32);
console.log('2d opening area', open2d.area().toFixed(2), 'bounds', JSON.stringify(open2d.bounds()));
const ex = open2d.extrude(20, 0, 0, 1, false);
console.log('extrude rounded vol', ex.volume().toFixed(2), 'tri', ex.numTri(), 'bbox', JSON.stringify(ex.boundingBox()));
