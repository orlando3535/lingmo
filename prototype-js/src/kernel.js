import Module from 'manifold-3d';

/**
 * The geometry kernel is Manifold (WASM). It guarantees manifold output for
 * every boolean and CSG result, which is exactly the reliability property an
 * automated modeling loop needs. B-rep/STEP support is a planned second
 * backend behind the same language.
 */
const wasm = typeof Module === 'function' ? await Module() : Module;
if (typeof wasm.setup === 'function') wasm.setup();

export const Manifold = wasm.Manifold;
export const CrossSection = wasm.CrossSection;
export const KERNEL_NAME = 'manifold-3d';
export const KERNEL_VERSION = (() => {
  try {
    return wasm.version().join('.');
  } catch {
    return 'unknown';
  }
})();
export { wasm as kernelModule };

export const CIRCULAR_DEFAULT = 64;

export function statusOf(shape) {
  try {
    return shape.status();
  } catch {
    return 'Unknown';
  }
}

export function statusHint(status) {
  switch (status) {
    case 'NoError':
      return null;
    case 'NotManifold':
      return '输入网格不是流形。请坚持使用内置几何算子，避免自相交的截面或零厚度结构。';
    case 'NonFiniteVertex':
      return '几何中出现了 NaN/Infinity。请检查尺寸、比例和旋转参数是否有效。';
    case 'ResultTooLarge':
      return '结果过大。请减小尺寸、段数或布尔运算规模。';
    case 'InvalidConstruction':
      return '构造参数无效。例如半径必须为正、挤出高度不能为零、旋转角度不能为零。';
    case 'Cancelled':
      return '计算被取消。';
    default:
      return '几何内核报告了错误。请检查最近一次构造或布尔运算的参数。';
  }
}
