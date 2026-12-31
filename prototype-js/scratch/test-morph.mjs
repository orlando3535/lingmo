import Module from 'manifold-3d';
const wasm = typeof Module === 'function' ? await Module() : Module;
wasm.setup();
const { Manifold, CrossSection } = wasm;

const box = Manifold.cube([40, 30, 20], false);
// calculateNormals
const t0 = performance.now();
const withNormals = box.calculateNormals(30);
const meshN = withNormals.getMesh();
console.log('calculateNormals: numProp', meshN.numProp, 'ms', (performance.now()-t0).toFixed(1), 'vert', meshN.numVert, 'tri', meshN.numTri);

// opening: dilate then erode
const t1 = performance.now();
const sph = Manifold.sphere(2, 32);
console.log('sphere built', (performance.now()-t1).toFixed(1));
const t2 = performance.now();
const dil = box.minkowskiSum(sph);
const open = dil.minkowskiDifference(sph);
console.log('opening ms', (performance.now()-t2).toFixed(1), 'vol', open.volume().toFixed(2), 'tri', open.numTri(), 'bbox', open.boundingBox());
// closing: erode then dilate
const t3 = performance.now();
const ero = box.minkowskiDifference(sph);
const close = ero.minkowskiSum(sph);
console.log('closing ms', (performance.now()-t3).toFixed(1), 'vol', close.volume().toFixed(2), 'tri', close.numTri());

// box with hole, fillet both
const pocket = Manifold.cube([40,30,20], false).subtract(Manifold.cylinder(21, 6, 6, 32, false).translate([20,15,-0.5]));
// pocket goes all through vertically -> genus 1
const t4 = performance.now();
const pocketOpen = pocket.minkowskiSum(sph).minkowskiDifference(sph);
console.log('pocket opening ms', (performance.now()-t4).toFixed(1), 'vol', pocketOpen.volume().toFixed(2), 'bbox', pocketOpen.boundingBox(), 'tri', pocketOpen.numTri());
const t5 = performance.now();
const pocketClose = pocket.minkowskiDifference(sph).minkowskiSum(sph);
console.log('pocket closing ms', (performance.now()-t5).toFixed(1), 'vol', pocketClose.volume().toFixed(2));

// chamfer via octahedron
const c = 1.5;
const octa = Manifold.hull([[c,0,0],[-c,0,0],[0,c,0],[0,-c,0],[0,0,c],[0,0,-c]]);
const t6 = performance.now();
const cham = box.minkowskiSum(octa).minkowskiDifference(octa);
console.log('chamfer ms', (performance.now()-t6).toFixed(1), 'vol', cham.volume().toFixed(2), 'tri', cham.numTri(), 'bbox', cham.boundingBox());

// shell = solid - erosion
const t7 = performance.now();
const ero2 = box.minkowskiDifference(sph);
const shell = box.subtract(ero2);
console.log('shell ms', (performance.now()-t7).toFixed(1), 'vol', shell.volume().toFixed(2), 'tri', shell.numTri(), 'bbox', shell.boundingBox());

// CrossSection offset
const sq = CrossSection.square([10,10], true);
const off = sq.offset(2, 'Round', 2, 32);
console.log('cs offset area', sq.area(), off.area(), 'bounds', off.bounds());
console.log('manifold version', wasm.version());
