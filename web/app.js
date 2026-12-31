import * as THREE from '/vendor/three.module.js';

const $ = (sel) => document.querySelector(sel);

const els = {
  exampleSelect: $('#example-select'),
  editor: $('#editor'),
  gutter: $('#gutter'),
  paramsBar: $('#params-bar'),
  statusDot: $('#status-dot'),
  statusText: $('#status-text'),
  metrics: $('#metrics'),
  messages: $('#messages'),
  exports: $('#exports'),
  viewport: $('#viewport'),
  canvas: $('#canvas'),
  overlay: $('#overlay'),
  overlayText: $('#overlay-text'),
  runButton: $('#btn-run'),
  aiButton: $('#btn-ai'),
  aiModal: $('#ai-modal'),
  aiClose: $('#ai-modal-close'),
  mcpConfig: $('#mcp-config'),
  aiPrompt: $('#ai-prompt'),
  manualView: $('#manual-view'),
  refreshPrompt: $('#btn-refresh-prompt'),
};

let examples = [];
let currentModel = null;
let currentId = null;
let modelBBox = null;
let overrides = {};
let runToken = 0;
let busy = false;
let settingEditor = false;
let manualText = null;

/* ------------------------------------------------------------------ */
/* Three.js scene                                                      */
/* ------------------------------------------------------------------ */

const renderer = new THREE.WebGLRenderer({
  canvas: els.canvas,
  antialias: true,
  powerPreference: 'high-performance',
});
renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFSoftShadowMap;
renderer.outputColorSpace = THREE.SRGBColorSpace;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.08;

const scene = new THREE.Scene();
scene.background = new THREE.Color('#f4f6fb');

const camera = new THREE.PerspectiveCamera(38, 1, 0.1, 10000);
camera.up.set(0, 0, 1);

const hemi = new THREE.HemisphereLight(0xffffff, 0xc7d2e5, 1.0);
scene.add(hemi);
const ambient = new THREE.AmbientLight(0xffffff, 0.35);
scene.add(ambient);
const keyLight = new THREE.DirectionalLight(0xffffff, 2.2);
keyLight.castShadow = true;
keyLight.shadow.mapSize.set(2048, 2048);
keyLight.shadow.bias = -0.0004;
keyLight.shadow.normalBias = 0.02;
scene.add(keyLight);
scene.add(keyLight.target);
const fillLight = new THREE.DirectionalLight(0xffffff, 0.55);
fillLight.position.set(-1.0, 1.2, 0.8);
scene.add(fillLight);

const stage = new THREE.Group();
scene.add(stage);

const orbit = {
  target: new THREE.Vector3(0, 0, 0),
  radius: 220,
  theta: -Math.PI / 4,
  phi: Math.acos(1 / Math.sqrt(3)),
};

function applyOrbit() {
  const sinPhi = Math.sin(orbit.phi);
  camera.position.set(
    orbit.target.x + orbit.radius * sinPhi * Math.cos(orbit.theta),
    orbit.target.y + orbit.radius * sinPhi * Math.sin(orbit.theta),
    orbit.target.z + orbit.radius * Math.cos(orbit.phi),
  );
  camera.up.set(0, 0, 1);
  camera.lookAt(orbit.target);
  camera.near = Math.max(0.01, orbit.radius * 0.002);
  camera.far = orbit.radius * 100 + 1000;
  camera.updateProjectionMatrix();
}

function disposeObject(object) {
  object.traverse((node) => {
    if (node.geometry) node.geometry.dispose();
    if (node.material) {
      const materials = Array.isArray(node.material) ? node.material : [node.material];
      materials.forEach((material) => material.dispose());
    }
  });
}

function clearStage() {
  while (stage.children.length) {
    const child = stage.children.pop();
    disposeObject(child);
  }
}

function fitCamera(bbox) {
  const sphere = bbox.getBoundingSphere(new THREE.Sphere());
  if (!Number.isFinite(sphere.radius) || sphere.radius <= 0) sphere.radius = 50;
  orbit.target.copy(sphere.center);
  const fov = THREE.MathUtils.degToRad(camera.fov);
  orbit.radius = (sphere.radius / Math.sin(fov / 2)) * 1.16;
  applyOrbit();
}

function loadMesh(meshJson, meta) {
  clearStage();
  const geometry = new THREE.BufferGeometry();
  const positions = new Float32Array(meshJson.positions);
  geometry.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  if (meshJson.normals && meshJson.normals.length === meshJson.positions.length) {
    geometry.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(meshJson.normals), 3));
  }
  geometry.setIndex(new THREE.BufferAttribute(new Uint32Array(meshJson.indices), 1));
  if (!meshJson.normals) geometry.computeVertexNormals();
  geometry.computeBoundingBox();
  geometry.computeBoundingSphere();

  const material = new THREE.MeshStandardMaterial({
    color: new THREE.Color(meta.color || '#5b8def'),
    roughness: 0.54,
    metalness: 0.12,
  });
  const mesh = new THREE.Mesh(geometry, material);
  mesh.castShadow = true;
  mesh.receiveShadow = true;
  stage.add(mesh);

  const edgeGeometry = new THREE.EdgesGeometry(geometry, 25);
  const edgeMaterial = new THREE.LineBasicMaterial({
    color: 0x1f2634,
    transparent: true,
    opacity: 0.42,
  });
  const edges = new THREE.LineSegments(edgeGeometry, edgeMaterial);
  edges.renderOrder = 1;
  stage.add(edges);

  const bbox = geometry.boundingBox.clone();
  modelBBox = bbox.clone();
  const size = bbox.getSize(new THREE.Vector3());
  const center = bbox.getCenter(new THREE.Vector3());
  const maxDim = Math.max(size.x, size.y, size.z, 1);

  const planeSize = maxDim * 10;
  const ground = new THREE.Mesh(
    new THREE.PlaneGeometry(planeSize, planeSize),
    new THREE.ShadowMaterial({ color: 0x0f172a, opacity: 0.16 }),
  );
  ground.position.set(center.x, center.y, bbox.min.z - maxDim * 0.003);
  ground.receiveShadow = true;
  stage.add(ground);

  const grid = new THREE.GridHelper(planeSize, 28, 0xb7c2d6, 0xdbe2ee);
  grid.rotation.x = Math.PI / 2;
  grid.position.set(center.x, center.y, bbox.min.z - maxDim * 0.006);
  grid.material.transparent = true;
  grid.material.opacity = 0.38;
  grid.material.depthWrite = false;
  stage.add(grid);

  keyLight.position.set(
    center.x + maxDim * 1.1,
    center.y - maxDim * 1.4,
    center.z + maxDim * 2.1,
  );
  keyLight.target.position.copy(center);
  keyLight.target.updateMatrixWorld();
  keyLight.shadow.camera.left = -maxDim * 2;
  keyLight.shadow.camera.right = maxDim * 2;
  keyLight.shadow.camera.top = maxDim * 2;
  keyLight.shadow.camera.bottom = -maxDim * 2;
  keyLight.shadow.camera.near = 0.1;
  keyLight.shadow.camera.far = maxDim * 12;
  keyLight.shadow.camera.updateProjectionMatrix();

  fitCamera(bbox);
}

function resizeRenderer() {
  const width = Math.max(1, els.viewport.clientWidth);
  const height = Math.max(1, els.viewport.clientHeight);
  renderer.setSize(width, height, false);
  camera.aspect = width / height;
  camera.updateProjectionMatrix();
}

new ResizeObserver(resizeRenderer).observe(els.viewport);

function animate() {
  requestAnimationFrame(animate);
  renderer.render(scene, camera);
}
resizeRenderer();
applyOrbit();
animate();

/* ------------------------------------------------------------------ */
/* Orbit / pan / zoom controls                                         */
/* ------------------------------------------------------------------ */

let drag = null;

els.canvas.addEventListener('pointerdown', (event) => {
  els.canvas.setPointerCapture(event.pointerId);
  drag = {
    x: event.clientX,
    y: event.clientY,
    pan: event.button === 2 || event.shiftKey,
  };
});

els.canvas.addEventListener('pointermove', (event) => {
  if (!drag) return;
  const dx = event.clientX - drag.x;
  const dy = event.clientY - drag.y;
  drag.x = event.clientX;
  drag.y = event.clientY;
  if (drag.pan) {
    camera.updateMatrixWorld();
    const right = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0);
    const up = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 1);
    const scale =
      (2 * orbit.radius * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))) /
      Math.max(1, els.viewport.clientHeight);
    orbit.target.addScaledVector(right, -dx * scale);
    orbit.target.addScaledVector(up, dy * scale);
  } else {
    orbit.theta -= dx * 0.008;
    orbit.phi = THREE.MathUtils.clamp(orbit.phi - dy * 0.008, 0.04, Math.PI - 0.04);
  }
  applyOrbit();
});

els.canvas.addEventListener('pointerup', () => {
  drag = null;
});

els.canvas.addEventListener('pointercancel', () => {
  drag = null;
});

els.canvas.addEventListener(
  'wheel',
  (event) => {
    event.preventDefault();
    orbit.radius = THREE.MathUtils.clamp(orbit.radius * Math.exp(event.deltaY * 0.001), 1, 1e7);
    applyOrbit();
  },
  { passive: false },
);

els.canvas.addEventListener('contextmenu', (event) => event.preventDefault());

for (const button of document.querySelectorAll('.view-toolbar button')) {
  button.addEventListener('click', () => {
    const view = button.dataset.view;
    if (view === 'iso') {
      orbit.theta = -Math.PI / 4;
      orbit.phi = Math.acos(1 / Math.sqrt(3));
    } else if (view === 'front') {
      orbit.theta = -Math.PI / 2;
      orbit.phi = Math.PI / 2;
    } else if (view === 'right') {
      orbit.theta = 0;
      orbit.phi = Math.PI / 2;
    } else if (view === 'top') {
      orbit.theta = -Math.PI / 2;
      orbit.phi = 0.045;
    } else if (view === 'fit') {
      if (modelBBox) fitCamera(modelBBox);
      return;
    }
    applyOrbit();
  });
}

/* ------------------------------------------------------------------ */
/* UI helpers                                                          */
/* ------------------------------------------------------------------ */

function setOverlay(show, text) {
  els.overlay.classList.toggle('hidden', !show);
  if (text) els.overlayText.textContent = text;
}

function setStatus(text, kind) {
  els.statusText.textContent = text;
  els.statusDot.className = `dot ${kind || ''}`.trim();
}

function setBusy(value) {
  busy = value;
  els.runButton.disabled = value;
  els.exampleSelect.disabled = value;
}

function updateGutter() {
  const lineCount = els.editor.value.split('\n').length;
  const lines = [];
  for (let i = 1; i <= lineCount; i++) lines.push(i);
  els.gutter.textContent = lines.join('\n');
  els.gutter.scrollTop = els.editor.scrollTop;
}

function setEditorSource(source) {
  settingEditor = true;
  els.editor.value = source;
  settingEditor = false;
  updateGutter();
  overrides = {};
  els.paramsBar.innerHTML = '';
}

function clearMessages() {
  els.messages.innerHTML = '';
}

function appendMessage(className, code, message, hint, location, snippet) {
  const card = document.createElement('div');
  card.className = `msg ${className}`;
  const codeEl = document.createElement('div');
  codeEl.className = 'code';
  codeEl.textContent = code;
  card.appendChild(codeEl);
  const text = document.createElement('div');
  text.className = 'text';
  text.textContent = message;
  card.appendChild(text);
  if (hint) {
    const hintEl = document.createElement('div');
    hintEl.className = 'hint';
    hintEl.textContent = hint;
    card.appendChild(hintEl);
  }
  if (location) {
    const loc = document.createElement('div');
    loc.className = 'loc';
    loc.textContent = location;
    card.appendChild(loc);
  }
  if (snippet) {
    const pre = document.createElement('pre');
    pre.textContent = snippet;
    card.appendChild(pre);
  }
  els.messages.appendChild(card);
}

function showFailure(errors, fallbackMessage) {
  clearMessages();
  if (!Array.isArray(errors) || errors.length === 0) {
    appendMessage('error', 'ERROR', fallbackMessage || '未知错误。');
    return;
  }
  for (const err of errors) {
    const file = err.file && err.file !== '<inline>' ? err.file.split(/[\\/]/).pop() : '';
    const loc =
      err.line != null
        ? `${file ? file + ':' : ''}${err.line}${err.col != null ? ':' + err.col : ''}`
        : '';
    appendMessage(
      'error',
      err.code || 'ERROR',
      err.message || '未知错误。',
      err.hint,
      loc,
      err.snippet,
    );
  }
  if (fallbackMessage) {
    appendMessage('error', 'REQUEST', fallbackMessage);
  }
}

function formatNumber(value, digits = 2) {
  if (typeof value !== 'number' || !Number.isFinite(value)) return '—';
  return value.toFixed(digits);
}

function addMetric(key, value, wide = false) {
  const item = document.createElement('div');
  item.className = `metric${wide ? ' wide' : ''}`;
  const k = document.createElement('div');
  k.className = 'k';
  k.textContent = key;
  const v = document.createElement('div');
  v.className = 'v';
  v.textContent = value;
  item.append(k, v);
  els.metrics.appendChild(item);
}

function showMetrics(model) {
  els.metrics.innerHTML = '';
  if (!model) return;
  const m = model.metrics || {};
  addMetric('体积', `${formatNumber(m.volume / 1000, 3)} cm³`);
  addMetric('表面积', `${formatNumber(m.surfaceArea / 100, 2)} cm²`);
  const s = m.size || {};
  addMetric('包围盒', `${formatNumber(s.x, 2)} × ${formatNumber(s.y, 2)} × ${formatNumber(s.z, 2)} mm`, true);
  addMetric('三角面', String(m.triangles ?? '—'));
  addMetric('实体', String(m.bodies ?? '—'));
  addMetric('亏格', String(m.genus ?? '—'));
  addMetric('颜色', String(model.color || '—'));
  addMetric('参数', String((model.params || []).length));
}

function buildParamControls() {
  els.paramsBar.innerHTML = '';
  if (!currentModel) return;
  const params = currentModel.params || [];
  for (const param of params) {
    const value = param.value;
    const wrap = document.createElement('div');
    wrap.className = 'param';
    const label = document.createElement('label');
    label.textContent = param.name;
    label.htmlFor = `param-${param.name}`;
    if (param.description) wrap.title = param.description;
    wrap.appendChild(label);

    if (typeof value === 'number') {
      const input = document.createElement('input');
      input.type = 'number';
      input.step = 'any';
      input.id = `param-${param.name}`;
      input.value = String(value);
      input.addEventListener('change', () => {
        const next = Number(input.value);
        if (!Number.isFinite(next)) return;
        overrides[param.name] = next;
        runModel();
      });
      wrap.appendChild(input);
    } else if (typeof value === 'boolean') {
      const input = document.createElement('input');
      input.type = 'checkbox';
      input.id = `param-${param.name}`;
      input.checked = value;
      input.addEventListener('change', () => {
        overrides[param.name] = input.checked;
        runModel();
      });
      wrap.appendChild(input);
    } else if (typeof value === 'string') {
      const input = document.createElement('input');
      input.type = 'text';
      input.id = `param-${param.name}`;
      input.value = value;
      input.addEventListener('change', () => {
        overrides[param.name] = input.value;
        runModel();
      });
      wrap.appendChild(input);
    } else {
      continue;
    }
    els.paramsBar.appendChild(wrap);
  }
}

function showExports(data) {
  els.exports.innerHTML = '';
  const links = data.links || {};
  const name = (data.model && data.model.name) || 'model';
  const items = [
    ['PNG', links.render, `${name}-iso.png`],
    ['四视图', links.sheet, `${name}-sheet.png`],
    ['STL', links.stl, `${name}.stl`],
    ['OBJ', links.obj, `${name}.obj`],
  ];
  for (const [label, href, download] of items) {
    if (!href) continue;
    const a = document.createElement('a');
    a.href = href;
    a.download = download;
    a.textContent = label;
    els.exports.appendChild(a);
  }
}

function showWarnings(warnings) {
  for (const warning of warnings || []) {
    appendMessage('warning', warning.code || 'WARNING', warning.message || '');
  }
}

async function loadMeshFor(data) {
  if (!data || !data.links || !data.links.mesh) return;
  const response = await fetch(data.links.mesh);
  if (!response.ok) throw new Error(`获取网格失败：HTTP ${response.status}`);
  const mesh = await response.json();
  loadMesh(mesh, data.model || {});
}

async function runModel() {
  if (busy) return;
  const token = ++runToken;
  setBusy(true);
  setStatus('正在建模…', 'busy');
  setOverlay(true, '引擎正在计算几何体…');
  clearMessages();

  const payload = { source: els.editor.value };
  if (Object.keys(overrides).length) payload.params = overrides;

  try {
    const response = await fetch('/api/run', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    const data = await response.json().catch(() => null);
    if (token !== runToken) return;
    if (!data) {
      setStatus('请求失败', 'err');
      showFailure([], `HTTP ${response.status}`);
      return;
    }
    if (!data.ok) {
      setStatus('运行失败', 'err');
      showFailure(data.errors);
      return;
    }
    currentId = data.id;
    currentModel = data.model;
    setStatus(`OK · ${data.model.name}`, 'ok');
    showMetrics(data.model);
    buildParamControls();
    clearMessages();
    showWarnings(data.model.warnings);
    showExports(data);
    await loadMeshFor(data);
  } catch (error) {
    if (token !== runToken) return;
    setStatus('运行失败', 'err');
    showFailure([], error && error.message ? error.message : String(error));
  } finally {
    if (token === runToken) {
      setBusy(false);
      setOverlay(false);
    }
  }
}

/* ------------------------------------------------------------------ */
/* Editor & examples                                                   */
/* ------------------------------------------------------------------ */

els.editor.addEventListener('input', () => {
  if (settingEditor) return;
  updateGutter();
  overrides = {};
  els.paramsBar.innerHTML = '';
  if (currentModel) setStatus('源码已修改，按 Ctrl+Enter 运行', '');
});

els.editor.addEventListener('scroll', () => {
  els.gutter.scrollTop = els.editor.scrollTop;
});

els.editor.addEventListener('keydown', (event) => {
  if (event.key === 'Tab') {
    event.preventDefault();
    const start = els.editor.selectionStart;
    const end = els.editor.selectionEnd;
    els.editor.setRangeText('  ', start, end, 'end');
    updateGutter();
    overrides = {};
  }
  if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
    event.preventDefault();
    runModel();
  }
});

async function loadExample(name) {
  setStatus(`加载示例：${name}`, 'busy');
  setOverlay(true, `加载示例：${name}`);
  try {
    const response = await fetch(`/api/examples/${encodeURIComponent(name)}`);
    const data = await response.json();
    if (!data.ok) {
      setStatus('加载失败', 'err');
      showFailure(data.errors || [], '无法加载示例。');
      setOverlay(false);
      return;
    }
    setEditorSource(data.source);
    await runModel();
  } catch (error) {
    setStatus('加载失败', 'err');
    showFailure([], error && error.message ? error.message : String(error));
    setOverlay(false);
  }
}

async function initExamples() {
  const response = await fetch('/api/examples');
  const data = await response.json();
  examples = data.examples || [];
  els.exampleSelect.innerHTML = '';
  for (const ex of examples) {
    const option = document.createElement('option');
    option.value = ex.name;
    option.textContent = ex.title || ex.name;
    els.exampleSelect.appendChild(option);
  }
  if (!examples.length) {
    setStatus('没有示例', 'err');
    setOverlay(false);
    return;
  }
  const preferred = examples.find((e) => e.name === 'enclosure') || examples[0];
  els.exampleSelect.value = preferred.name;
  await loadExample(preferred.name);
}

els.exampleSelect.addEventListener('change', () => {
  if (busy) return;
  loadExample(els.exampleSelect.value);
});

els.runButton.addEventListener('click', runModel);

/* ------------------------------------------------------------------ */
/* AI modal                                                            */
/* ------------------------------------------------------------------ */

function mcpConfig() {
  return JSON.stringify(
    {
      mcpServers: {
        lingmo: {
          command: '<LingMo 可执行文件路径>',
          args: ['mcp'],
        },
      },
    },
    null,
    2,
  );
}

function buildPrompt() {
  return [
    '请使用 LingMo 的 MCP 工具（ling_manual、ling_run、ling_set、ling_render、ling_export）来修改下面这个产品模型。',
    '',
    '要求：',
    '1. 开始前先调用 ling_manual，了解 Ling 语法与约定。',
    '2. 用 ling_run 构建；用 ling_set 迭代参数；每次成功构建后，查看返回的渲染图与体积/包围盒指标自检。',
    '3. 如果返回 ok:false，按 code / hint / snippet 修正，不要把错误留在最终结果里。',
    '4. 最终请汇报模型名称、体积、关键尺寸、修改点，以及导出的文件路径（如有）。',
    '',
    '当前模型源码：',
    '```ling',
    els.editor.value.trimEnd(),
    '```',
  ].join('\n');
}

function refreshPrompt() {
  els.aiPrompt.textContent = buildPrompt();
}

async function loadManual() {
  if (manualText) return manualText;
  try {
    const response = await fetch('/api/manual');
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    manualText = await response.text();
  } catch (error) {
    manualText = `加载手册失败：${error && error.message ? error.message : error}`;
  }
  els.manualView.textContent = manualText;
  return manualText;
}

async function copyText(text, button) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const area = document.createElement('textarea');
    area.value = text;
    document.body.appendChild(area);
    area.select();
    try {
      document.execCommand('copy');
    } catch {
      /* ignore */
    }
    area.remove();
  }
  if (button) {
    const old = button.textContent;
    button.textContent = '已复制';
    setTimeout(() => {
      button.textContent = old;
    }, 1200);
  }
}

async function openAiModal() {
  els.mcpConfig.textContent = mcpConfig();
  refreshPrompt();
  els.aiModal.hidden = false;
  await loadManual();
}

function closeAiModal() {
  els.aiModal.hidden = true;
}

els.aiButton.addEventListener('click', openAiModal);
els.aiClose.addEventListener('click', closeAiModal);
els.aiModal.addEventListener('click', (event) => {
  if (event.target === els.aiModal) closeAiModal();
});
els.refreshPrompt.addEventListener('click', refreshPrompt);
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && !els.aiModal.hidden) closeAiModal();
});

for (const button of document.querySelectorAll('[data-copy]')) {
  button.addEventListener('click', () => {
    const target = document.getElementById(button.dataset.copy);
    if (target) copyText(target.textContent || '', button);
  });
}

/* ------------------------------------------------------------------ */
/* Boot                                                                */
/* ------------------------------------------------------------------ */

updateGutter();
setStatus('准备中…', 'busy');
setOverlay(true, '正在启动建模引擎…');
initExamples().catch((error) => {
  setStatus('启动失败', 'err');
  showFailure([], error && error.message ? error.message : String(error));
  setOverlay(false);
  setBusy(false);
});
