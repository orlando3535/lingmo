import * as THREE from 'three';
import { OrbitControls } from './vendor/OrbitControls.js';

const $ = (id) => document.getElementById(id);

const state = {
  model: null,
  modelId: null,
  examples: [],
  manual: '',
  currentView: 'iso',
  showEdges: true,
  autoRotate: false,
  previewUrl: null,
  paramOverrides: {},
  partRanges: [],
  selectedPart: -1,
  selectedPartName: null,
  partEdits: {},
  runToken: 0,
};

const PROVIDERS = {
  deepseek: {
    label: 'DeepSeek',
    baseUrl: 'https://api.deepseek.com',
    model: 'deepseek-chat',
  },
  qwen: {
    label: '通义千问',
    baseUrl: 'https://dashscope.aliyuncs.com/compatible-mode/v1',
    model: 'qwen-plus',
  },
  glm: {
    label: '智谱 GLM',
    baseUrl: 'https://open.bigmodel.cn/api/paas/v4',
    model: 'glm-4-plus',
  },
  moonshot: {
    label: 'Kimi / Moonshot',
    baseUrl: 'https://api.moonshot.cn/v1',
    model: 'moonshot-v1-8k',
  },
  custom: {
    label: '自定义',
    baseUrl: '',
    model: '',
  },
};

/* -------------------------------------------------------------------------- */
/* Three.js viewport                                                          */
/* -------------------------------------------------------------------------- */

const viewportElement = $('viewport');
const renderer = new THREE.WebGLRenderer({ antialias: true, powerPreference: 'high-performance' });
renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
renderer.outputColorSpace = THREE.SRGBColorSpace;
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFSoftShadowMap;
viewportElement.appendChild(renderer.domElement);

const scene = new THREE.Scene();
scene.background = new THREE.Color(0x151a23);

const camera = new THREE.PerspectiveCamera(38, 1, 0.1, 100000);
camera.position.set(100, 100, 100);

const controls = new OrbitControls(camera, renderer.domElement);
controls.enableDamping = true;
controls.dampingFactor = 0.08;
controls.screenSpacePanning = true;
controls.rotateSpeed = 0.8;
controls.zoomSpeed = 0.85;

const hemisphere = new THREE.HemisphereLight(0xffffff, 0x3a4658, 1.15);
scene.add(hemisphere);

const keyLight = new THREE.DirectionalLight(0xfff7eb, 2.2);
keyLight.castShadow = true;
keyLight.shadow.mapSize.set(2048, 2048);
scene.add(keyLight);
scene.add(keyLight.target);

const fillLight = new THREE.DirectionalLight(0xdce8ff, 0.8);
scene.add(fillLight);
scene.add(fillLight.target);

const rimLight = new THREE.DirectionalLight(0xffffff, 1.2);
scene.add(rimLight);
scene.add(rimLight.target);

const turntable = new THREE.Group();
scene.add(turntable);
const modelGroup = new THREE.Group();
modelGroup.rotation.x = -Math.PI / 2;
turntable.add(modelGroup);

let groundGroup = null;
let currentMesh = null;
let currentEdges = null;
let currentMaterial = null;
let currentHighlight = null;

function sampleColor(hex, fallback = 0x5b8def) {
  try {
    return new THREE.Color(hex || fallback);
  } catch {
    return new THREE.Color(fallback);
  }
}

function normalizeHex(value) {
  if (typeof value !== 'string') return '#5b8def';
  const hex = value.trim();
  return /^#[0-9a-fA-F]{6}$/.test(hex) ? hex : '#5b8def';
}

function srgbToLinear(value) {
  return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
}

function updateGround(box) {
  if (groundGroup) {
    scene.remove(groundGroup);
    groundGroup.traverse((child) => {
      if (child.geometry) child.geometry.dispose();
      if (child.material) child.material.dispose();
    });
    groundGroup = null;
  }
  if (box.isEmpty()) return;
  const size = box.getSize(new THREE.Vector3());
  const maxDim = Math.max(size.x, size.y, size.z) || 100;
  const y = box.min.y - maxDim * 0.004;

  groundGroup = new THREE.Group();
  const grid = new THREE.GridHelper(maxDim * 4.2, 24, 0x33445a, 0x253142);
  grid.position.y = y;
  groundGroup.add(grid);

  const planeGeometry = new THREE.PlaneGeometry(maxDim * 7, maxDim * 7);
  const planeMaterial = new THREE.ShadowMaterial({ opacity: 0.28 });
  const plane = new THREE.Mesh(planeGeometry, planeMaterial);
  plane.rotation.x = -Math.PI / 2;
  plane.position.y = y - maxDim * 0.002;
  plane.receiveShadow = true;
  groundGroup.add(plane);
  scene.add(groundGroup);
}

function updateLightRig(box) {
  if (box.isEmpty()) return;
  const center = box.getCenter(new THREE.Vector3());
  const size = box.getSize(new THREE.Vector3());
  const maxDim = Math.max(size.x, size.y, size.z) || 100;
  const distance = maxDim * 2.6;

  const keyDir = new THREE.Vector3(1.1, 1.7, 1.3).normalize();
  const fillDir = new THREE.Vector3(-1.2, 0.7, 1.0).normalize();
  const rimDir = new THREE.Vector3(-0.4, 1.1, -1.5).normalize();

  for (const [light, dir] of [
    [keyLight, keyDir],
    [fillLight, fillDir],
    [rimLight, rimDir],
  ]) {
    light.position.copy(center).addScaledVector(dir, distance);
    light.target.position.copy(center);
    light.target.updateMatrixWorld();
  }

  const shadowSize = maxDim * 2.4;
  keyLight.shadow.camera.left = -shadowSize;
  keyLight.shadow.camera.right = shadowSize;
  keyLight.shadow.camera.top = shadowSize;
  keyLight.shadow.camera.bottom = -shadowSize;
  keyLight.shadow.camera.near = maxDim * 0.01;
  keyLight.shadow.camera.far = distance * 4;
  keyLight.shadow.camera.updateProjectionMatrix();
  keyLight.shadow.bias = -0.0005;
}

function setView(view) {
  if (!currentMesh) return;
  state.currentView = view;
  turntable.rotation.y = 0;

  const box = new THREE.Box3().setFromObject(turntable);
  if (box.isEmpty()) return;
  const center = box.getCenter(new THREE.Vector3());
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const radius = Math.max(sphere.radius, 1);
  const directions = {
    iso: new THREE.Vector3(1, 1, 1).normalize(),
    front: new THREE.Vector3(0, 0, 1),
    top: new THREE.Vector3(0, 1, 0),
    right: new THREE.Vector3(1, 0, 0),
  };
  const direction = directions[view] || directions.iso;

  camera.up.set(0, 1, 0);
  if (view === 'top') camera.up.set(0, 0, -1);
  const verticalHalfFov = THREE.MathUtils.degToRad(camera.fov * 0.5);
  const horizontalHalfFov = Math.atan(Math.tan(verticalHalfFov) * Math.max(camera.aspect, 0.01));
  const limitingHalfFov = Math.min(verticalHalfFov, horizontalHalfFov);
  const distance = (radius / Math.sin(limitingHalfFov)) * 1.22;
  camera.near = radius * 0.001;
  camera.far = radius * 40;
  camera.position.copy(center).addScaledVector(direction, distance);
  camera.updateProjectionMatrix();
  controls.target.copy(sphere.center);
  controls.minDistance = radius * 0.15;
  controls.maxDistance = radius * 10;
  controls.update();

  document.querySelectorAll('.viewport-toolbar [data-view]').forEach((button) => {
    button.classList.toggle('active', button.dataset.view === view);
  });
}

function disposeMeshes() {
  currentMesh = null;
  currentEdges = null;
  currentMaterial = null;
  currentHighlight = null;
  for (const child of [...modelGroup.children]) {
    child.geometry?.dispose();
    if (Array.isArray(child.material)) {
      child.material.forEach((material) => material.dispose());
    } else {
      child.material?.dispose();
    }
    modelGroup.remove(child);
  }
}

function createMesh(data) {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array(data.positions), 3));
  if (data.indices && data.indices.length) {
    geometry.setIndex(new THREE.BufferAttribute(new Uint32Array(data.indices), 1));
  }
  if (data.normals && data.normals.length === data.positions.length) {
    geometry.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(data.normals), 3));
  } else {
    geometry.computeVertexNormals();
  }

  const vertexCount = Math.floor(data.positions.length / 3);
  const colorsNested = Array.isArray(data.colors) && Array.isArray(data.colors[0]);
  const hasVertexColors = colorsNested
    ? data.colors.length === vertexCount
    : Array.isArray(data.colors) && data.colors.length === data.positions.length;
  if (hasVertexColors) {
    const colorArray = new Float32Array(vertexCount * 3);
    if (colorsNested) {
      for (let index = 0; index < vertexCount; index += 1) {
        const color = data.colors[index];
        colorArray[index * 3] = srgbToLinear(color[0] / 255);
        colorArray[index * 3 + 1] = srgbToLinear(color[1] / 255);
        colorArray[index * 3 + 2] = srgbToLinear(color[2] / 255);
      }
    } else {
      for (let index = 0; index < colorArray.length; index += 1) {
        colorArray[index] = srgbToLinear(data.colors[index] / 255);
      }
    }
    geometry.setAttribute('color', new THREE.BufferAttribute(colorArray, 3));
  }

  currentMaterial = new THREE.MeshStandardMaterial({
    vertexColors: hasVertexColors,
    color: hasVertexColors ? 0xffffff : sampleColor(state.model?.color),
    roughness: 0.52,
    metalness: 0.08,
    flatShading: false,
  });
  currentMesh = new THREE.Mesh(geometry, currentMaterial);
  currentMesh.castShadow = true;
  currentMesh.receiveShadow = true;
  modelGroup.add(currentMesh);

  const edgeGeometry = new THREE.EdgesGeometry(geometry, 28);
  currentEdges = new THREE.LineSegments(
    edgeGeometry,
    new THREE.LineBasicMaterial({
      color: 0xe6efff,
      transparent: true,
      opacity: 0.22,
      depthWrite: false,
    }),
  );
  currentEdges.visible = state.showEdges;
  modelGroup.add(currentEdges);

  state.partRanges = Array.isArray(data.partRanges) ? data.partRanges : [];
  const highlightGeometry = geometry.clone();
  highlightGeometry.setDrawRange(0, 0);
  currentHighlight = new THREE.Mesh(
    highlightGeometry,
    new THREE.MeshBasicMaterial({
      color: 0xffd166,
      transparent: true,
      opacity: 0.42,
      depthTest: false,
      depthWrite: false,
      side: THREE.DoubleSide,
    }),
  );
  currentHighlight.visible = false;
  currentHighlight.renderOrder = 10;
  modelGroup.add(currentHighlight);
  applySelectionHighlight();

  const box = new THREE.Box3().setFromObject(turntable);
  updateGround(box);
  updateLightRig(box);
  setView(state.currentView);
  $('viewport-empty').classList.add('hidden');
}

async function loadMesh(id, runToken = state.runToken) {
  const data = await fetchJson(`/api/model/${encodeURIComponent(id)}/mesh`);
  if (runToken !== state.runToken) return;
  disposeMeshes();
  createMesh(data);
}

/* -------------------------------------------------------------------------- */
/* API / status                                                               */
/* -------------------------------------------------------------------------- */

async function fetchJson(url, options) {
  const response = await fetch(url, options);
  const text = await response.text();
  let data;
  try {
    data = text ? JSON.parse(text) : {};
  } catch {
    throw new Error(`服务返回了非 JSON 响应（${response.status}）：${text.slice(0, 120)}`);
  }
  if (!response.ok && data.ok !== false) {
    throw new Error(data.message || `请求失败（${response.status}）`);
  }
  return data;
}

function setStatus(text, kind = '') {
  const dot = $('status-dot');
  dot.classList.remove('ok', 'error');
  if (kind) dot.classList.add(kind);
  $('status-text').textContent = text;
}

function showToast(message, isError = false) {
  const toast = $('toast');
  toast.textContent = message;
  toast.classList.toggle('error', isError);
  toast.classList.add('visible');
  window.clearTimeout(showToast.timer);
  showToast.timer = window.setTimeout(() => toast.classList.remove('visible'), 4200);
}

function formatNumber(value, digits = 2) {
  if (typeof value !== 'number' || !Number.isFinite(value)) return '—';
  return value.toLocaleString('zh-CN', {
    maximumFractionDigits: digits,
    minimumFractionDigits: digits,
  });
}

function errorText(data) {
  const first = data?.errors?.[0];
  if (!first) return '构建失败。';
  const message = first.message || '构建失败。';
  const hint = first.hint ? ` ${first.hint}` : '';
  return `${message}${hint}`;
}

/* -------------------------------------------------------------------------- */
/* Model inspector                                                            */
/* -------------------------------------------------------------------------- */

function renderModelParams(params) {
  const list = $('params-list');
  list.innerHTML = '';
  if (!Array.isArray(params) || !params.length) {
    const note = document.createElement('div');
    note.className = 'empty-note';
    note.textContent = '模型没有可调参数。';
    list.append(note);
    return;
  }
  params.forEach((param) => {
    const row = document.createElement('div');
    row.className = 'param-row';
    const copy = document.createElement('div');
    copy.className = 'param-copy';
    const title = document.createElement('strong');
    title.textContent = param.description || param.name;
    const meta = document.createElement('span');
    const scope = [param.scope, param.component].filter(Boolean).join(' / ');
    meta.textContent = `${param.name}${scope ? ` · ${scope}` : ''}`;
    copy.append(title, meta);
    row.append(copy);

    const value = param.value;
    let input = null;
    if (typeof value === 'boolean') {
      input = document.createElement('input');
      input.type = 'checkbox';
      input.checked = value;
      input.className = 'param-input';
    } else if (typeof value === 'number') {
      input = document.createElement('input');
      input.type = 'number';
      input.step = 'any';
      input.value = String(value);
      input.className = 'param-input';
    } else if (typeof value === 'string') {
      input = document.createElement('input');
      input.type = 'text';
      input.value = value;
      input.className = 'param-input';
    } else if (Array.isArray(value)) {
      input = document.createElement('input');
      input.type = 'text';
      input.value = JSON.stringify(value);
      input.className = 'param-input';
      input.title = '向量参数：使用 JSON 数组格式';
    }
    if (input) {
      input.dataset.param = param.name;
      input.title = `修改 ${param.name} 后会按当前参数重跑模型`;
      input.addEventListener('change', () => {
        let next;
        if (input.type === 'checkbox') {
          next = input.checked;
        } else if (input.type === 'number') {
          next = Number(input.value);
          if (!Number.isFinite(next)) {
            showToast(`${param.name} 必须是数字。`, true);
            return;
          }
        } else if (Array.isArray(value)) {
          try {
            next = JSON.parse(input.value);
          } catch {
            showToast(`${param.name} 必须是合法 JSON 数组。`, true);
            return;
          }
          if (!Array.isArray(next)) {
            showToast(`${param.name} 必须是 JSON 数组。`, true);
            return;
          }
        } else {
          next = input.value;
        }
        state.paramOverrides[param.name] = next;
        runSource();
      });
      row.append(input);
    } else {
      const staticValue = document.createElement('span');
      staticValue.className = 'param-static';
      staticValue.textContent = JSON.stringify(value);
      row.append(staticValue);
    }
    list.append(row);
  });
}

function createPartRow(part, index, label) {
  const row = document.createElement('div');
  row.className = 'part-row';
  row.dataset.partIndex = String(index);
  row.title = part.name || label;
  if (state.selectedPart === index) row.classList.add('selected');
  const swatch = document.createElement('span');
  swatch.className = 'swatch';
  swatch.style.background = normalizeHex(part.color);
  const copy = document.createElement('div');
  copy.className = 'part-copy';
  const title = document.createElement('strong');
  title.textContent = label || part.name || `分件 ${index + 1}`;
  const detail = document.createElement('span');
  const geometryLabel = part.geometry === 'mesh' ? '网格资产' : 'CAD 实体';
  detail.textContent = `${geometryLabel} · ${part.color || '—'} · ${part.material || '继承全局材质'}`;
  copy.append(title, detail);
  row.append(swatch, copy);
  row.addEventListener('click', () => {
    selectPart(state.selectedPart === index ? -1 : index);
  });
  return row;
}

function buildPartTree(parts) {
  const root = { children: new Map() };
  parts.forEach((part, index) => {
    const fullName = String(part.name || `分件 ${index + 1}`);
    let segments = fullName.split('/').filter((segment) => segment.trim().length > 0);
    if (!segments.length) segments = [`分件 ${index + 1}`];
    let node = root;
    segments.forEach((segment, segmentIndex) => {
      const key = `${segment}\u0000${segmentIndex === segments.length - 1 && node.children.has(segment) && node.children.get(segment).part ? index : ''}`;
      if (!node.children.has(key)) {
        node.children.set(key, {
          name: segment,
          children: new Map(),
          part: null,
          index: -1,
          fullName,
        });
      }
      node = node.children.get(key);
      if (segmentIndex === segments.length - 1) {
        node.part = part;
        node.index = index;
        node.fullName = fullName;
      }
    });
  });
  return root;
}

function renderPartTree(root, container) {
  for (const node of root.children.values()) {
    if (node.children.size) {
      const group = document.createElement('details');
      group.className = 'part-group';
      group.open = true;
      const summary = document.createElement('summary');
      summary.className = 'part-group-title';
      summary.textContent = node.name;
      group.append(summary);
      const children = document.createElement('div');
      children.className = 'part-children';
      if (node.part) children.append(createPartRow(node.part, node.index, node.name));
      renderPartTree(node, children);
      group.append(children);
      container.append(group);
    } else if (node.part) {
      container.append(createPartRow(node.part, node.index, node.name));
    }
  }
}

function applySelectionHighlight() {
  const range = state.selectedPart >= 0 ? state.partRanges[state.selectedPart] : null;
  if (!currentHighlight || !range || !range.indexCount) {
    if (currentHighlight) currentHighlight.visible = false;
    return;
  }
  currentHighlight.geometry.setDrawRange(range.indexStart, range.indexCount);
  currentHighlight.visible = true;
}

function defaultPartEdit() {
  return {
    translate: [0, 0, 0],
    rotate: [0, 0, 0],
    scale: [1, 1, 1],
  };
}

function partEditFor(name) {
  return state.partEdits[name] || defaultPartEdit();
}

function partEditIsIdentity(edit) {
  return (
    edit.translate.every((value) => value === 0) &&
    edit.rotate.every((value) => value === 0) &&
    edit.scale.every((value) => value === 1)
  );
}

function selectPart(index) {
  state.selectedPart = index;
  const parts = Array.isArray(state.model?.parts) ? state.model.parts : [];
  state.selectedPartName =
    index >= 0 && parts[index] && parts[index].name ? parts[index].name : null;
  document.querySelectorAll('.part-row').forEach((row) => {
    row.classList.toggle('selected', Number(row.dataset.partIndex) === index);
  });
  applySelectionHighlight();
  renderPartTransformPanel();
}

function updateModelPanel(data) {
  const model = data.model || {};
  const metrics = model.metrics || {};
  const parts = Array.isArray(model.parts) ? model.parts : [];
  const partNames = new Set(parts.map((part) => part.name).filter(Boolean));
  for (const name of Object.keys(state.partEdits)) {
    if (!partNames.has(name)) delete state.partEdits[name];
  }
  if (state.selectedPartName) {
    const selectedIndex = parts.findIndex((part) => part.name === state.selectedPartName);
    state.selectedPart = selectedIndex;
    if (selectedIndex < 0) state.selectedPartName = null;
  } else {
    state.selectedPart = -1;
  }
  $('model-name').textContent = model.name || 'model';
  $('model-id').textContent = data.id || '—';
  $('model-bbox').textContent = metrics.boundingBox
    ? `[${metrics.boundingBox.min.map((v) => Math.round(v * 100) / 100).join(', ')}] → [${metrics.boundingBox.max
        .map((v) => Math.round(v * 100) / 100)
        .join(', ')}]`
    : '—';

  $('metric-volume').textContent = metrics.volume !== undefined ? `${formatNumber(metrics.volume)} mm³` : '—';
  $('metric-area').textContent = metrics.surfaceArea !== undefined ? `${formatNumber(metrics.surfaceArea)} mm²` : '—';
  $('metric-triangles').textContent =
    metrics.triangles !== undefined ? formatNumber(metrics.triangles, 0) : '—';
  $('metric-bodies').textContent = parts.length ? String(parts.length) : String(metrics.bodies ?? '—');
  $('metric-size').textContent = metrics.size
    ? `${formatNumber(metrics.size.x, 1)} × ${formatNumber(metrics.size.y, 1)} × ${formatNumber(metrics.size.z, 1)}`
    : '—';
  $('metric-color-mode').textContent = model.multiColor ? '分件颜色 / 材质' : '单色';

  const partsList = $('parts-list');
  partsList.innerHTML = '';
  if (parts.length) {
    renderPartTree(buildPartTree(parts), partsList);
  } else {
    const row = document.createElement('div');
    row.className = 'part-row';
    const swatch = document.createElement('span');
    swatch.className = 'swatch';
    swatch.style.background = normalizeHex(model.color);
    const copy = document.createElement('div');
    copy.className = 'part-copy';
    const title = document.createElement('strong');
    title.textContent = model.name || '模型';
    const detail = document.createElement('span');
    detail.textContent = `${model.color || '—'} · 单材质`;
    copy.append(title, detail);
    row.append(swatch, copy);
    partsList.append(row);
  }

  const warningsList = $('warnings-list');
  warningsList.innerHTML = '';
  const warnings = Array.isArray(model.warnings) ? model.warnings : [];
  if (!warnings.length) {
    const note = document.createElement('div');
    note.className = 'empty-note';
    note.textContent = '暂无警告。';
    warningsList.append(note);
  } else {
    warnings.forEach((warning) => {
      const row = document.createElement('div');
      row.className = 'warning-row';
      row.textContent = typeof warning === 'string' ? warning : warning.message || JSON.stringify(warning);
      warningsList.append(row);
    });
  }

  $('render-color').value = normalizeHex(model.color);
  renderModelParams(model.params);
  renderExportLinks(data.links);
  renderPartTransformPanel();
}

function renderExportLinks(links) {
  const box = $('export-links');
  box.innerHTML = '';
  const formats = [
    ['stl', 'STL'],
    ['obj', 'OBJ'],
    ['glb', 'GLB'],
    ['step', 'STEP'],
    ['svg', 'SVG'],
  ];
  const available = formats.filter(([key]) => links && links[key]);
  if (!available.length) {
    const note = document.createElement('div');
    note.className = 'empty-note';
    note.textContent = '当前模型没有可导出的格式。';
    box.append(note);
    return;
  }
  available.forEach(([key, label]) => {
    const anchor = document.createElement('a');
    anchor.className = 'export-link';
    anchor.href = links[key];
    anchor.textContent = label;
    anchor.download = '';
    box.append(anchor);
  });
}

function renderPartTransformPanel() {
  const panel = $('part-transform-panel');
  if (!panel) return;
  panel.innerHTML = '';
  const parts = Array.isArray(state.model?.parts) ? state.model.parts : [];
  const part = state.selectedPart >= 0 ? parts[state.selectedPart] : null;
  if (!part) {
    const note = document.createElement('div');
    note.className = 'empty-note';
    note.textContent = '在对象树选择一个网格分件后可编辑平移、旋转和缩放。';
    panel.append(note);
    return;
  }
  if (part.geometry !== 'mesh') {
    const note = document.createElement('div');
    note.className = 'empty-note';
    note.textContent = '选中分件是 CAD 实体；页面变换目前只支持 OBJ/GLB 网格分件，请在源码里修改实体变换。';
    panel.append(note);
    return;
  }
  if (!part.name) {
    const note = document.createElement('div');
    note.className = 'empty-note';
    note.textContent = '该网格分件没有名称，无法保存页面变换。';
    panel.append(note);
    return;
  }

  const edit = partEditFor(part.name);
  const hint = document.createElement('div');
  hint.className = 'empty-note';
  hint.textContent = '增量变换：scale → XYZ 旋转 → translate。实时覆盖，不写入 Ling 源码。';
  panel.append(hint);
  const rows = [
    ['translate', '平移 mm', 0],
    ['rotate', '旋转 deg', 0],
    ['scale', '缩放', 1],
  ];
  rows.forEach(([key, label, fallback]) => {
    const row = document.createElement('div');
    row.className = 'transform-row';
    const caption = document.createElement('span');
    caption.className = 'transform-label';
    caption.textContent = label;
    row.append(caption);
    for (let axis = 0; axis < 3; axis += 1) {
      const input = document.createElement('input');
      input.type = 'number';
      input.step = 'any';
      input.className = 'transform-input';
      input.value = String(edit[key][axis] ?? fallback);
      input.dataset.transform = key;
      input.dataset.axis = String(axis);
      input.title = `${label} ${'xyz'[axis]}`;
      input.addEventListener('change', () => {
        const value = Number(input.value);
        if (!Number.isFinite(value)) {
          showToast(`${label} ${'xyz'[axis]} 必须是数字。`, true);
          renderPartTransformPanel();
          return;
        }
        if (key === 'scale' && value <= 0) {
          showToast('缩放必须大于 0。', true);
          renderPartTransformPanel();
          return;
        }
        const next = state.partEdits[part.name] || defaultPartEdit();
        next[key][axis] = value;
        if (partEditIsIdentity(next)) delete state.partEdits[part.name];
        else state.partEdits[part.name] = next;
        runSource();
      });
      row.append(input);
    }
    panel.append(row);
  });
  const reset = document.createElement('button');
  reset.type = 'button';
  reset.className = 'ghost transform-reset';
  reset.textContent = '重置选中分件变换';
  reset.addEventListener('click', () => {
    delete state.partEdits[part.name];
    runSource();
  });
  panel.append(reset);
}

function showBuildErrors(data) {
  const warningsList = $('warnings-list');
  warningsList.innerHTML = '';
  const errors = Array.isArray(data.errors) ? data.errors : [];
  if (!errors.length) {
    const note = document.createElement('div');
    note.className = 'empty-note';
    note.textContent = '构建失败，但没有返回错误详情。';
    warningsList.append(note);
    return;
  }
  errors.forEach((error) => {
    const row = document.createElement('div');
    row.className = 'warning-row';
    row.textContent = `${error.message || '构建失败'}${error.hint ? ` ${error.hint}` : ''}`;
    warningsList.append(row);
  });
}

/* -------------------------------------------------------------------------- */
/* Examples and running                                                       */
/* -------------------------------------------------------------------------- */

async function loadExamples() {
  const list = $('example-list');
  try {
    const data = await fetchJson('/api/examples');
    state.examples = data.examples || [];
    list.innerHTML = '';
    $('example-count').textContent = `${state.examples.length} 个`;
    if (!state.examples.length) {
      const note = document.createElement('div');
      note.className = 'empty-note';
      note.textContent = '没有可用示例。';
      list.append(note);
      return;
    }
    state.examples.forEach((example) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'example-item';
      button.dataset.example = example.name;
      const title = document.createElement('strong');
      title.textContent =
        example.title && example.title !== 'Untitled model' ? example.title : example.name;
      const name = document.createElement('span');
      name.textContent = example.name;
      button.append(title, name);
      button.addEventListener('click', () => loadExample(example.name));
      list.append(button);
    });
  } catch (error) {
    list.innerHTML = '';
    const note = document.createElement('div');
    note.className = 'empty-note';
    note.textContent = `示例读取失败：${error.message}`;
    list.append(note);
  }
}

async function loadExample(name) {
  try {
    const data = await fetchJson(`/api/examples/${encodeURIComponent(name)}`);
    state.paramOverrides = {};
    state.partEdits = {};
    state.selectedPartName = null;
    state.selectedPart = -1;
    $('source-editor').value = data.source || '';
    document.querySelectorAll('.example-item').forEach((button) => {
      button.classList.toggle('active', button.dataset.example === name);
    });
    await runSource();
  } catch (error) {
    setStatus(`加载示例失败：${error.message}`, 'error');
    showToast(`加载示例失败：${error.message}`, true);
  }
}

async function runSource() {
  const source = $('source-editor').value.trim();
  if (!source) {
    showToast('源码为空，先写一段 Ling 2 或选择一个示例。', true);
    setStatus('源码为空。', 'error');
    return;
  }
  const runToken = ++state.runToken;
  setStatus('正在编译并构建模型…');
  $('run-btn').disabled = true;
  $('run-btn-inline').disabled = true;
  try {
    const data = await fetchJson('/api/run', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        source,
        params: state.paramOverrides,
        partTransforms: state.partEdits,
      }),
    });
    if (runToken !== state.runToken) return;
    if (!data.ok) {
      setStatus(errorText(data), 'error');
      showBuildErrors(data);
      $('render-status').textContent = '模型未生成。';
      $('render-status').className = 'inline-status error';
      return;
    }
    state.model = data.model || {};
    state.modelId = data.id;
    updateModelPanel(data);
    await loadMesh(data.id, runToken);
    if (runToken !== state.runToken) return;
    clearRenderPreview();
    setStatus(`已构建 ${state.model.name || 'model'} · ${data.id}`, 'ok');
    setStatusRight(data);
    $('render-status').textContent = '模型已更新，可以渲染或切换视角。';
    $('render-status').className = 'inline-status success';
  } catch (error) {
    if (runToken !== state.runToken) return;
    setStatus(`请求失败：${error.message}`, 'error');
    showToast(`请求失败：${error.message}`, true);
  } finally {
    if (runToken === state.runToken) {
      $('run-btn').disabled = false;
      $('run-btn-inline').disabled = false;
    }
  }
}

function readFileAsBase64(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = String(reader.result || '');
      const comma = result.indexOf(',');
      resolve(comma >= 0 ? result.slice(comma + 1) : result);
    };
    reader.onerror = () => reject(new Error('读取资产文件失败。'));
    reader.readAsDataURL(file);
  });
}

function findSceneClose(source) {
  let index = 0;
  let inString = false;
  let inComment = false;
  let depth = 0;
  let sceneDepth = 0;
  while (index < source.length) {
    const character = source[index];
    if (inComment) {
      if (character === '\n') inComment = false;
      index += 1;
      continue;
    }
    if (inString) {
      if (character === '\\') {
        index += 2;
        continue;
      }
      if (character === '"') inString = false;
      index += 1;
      continue;
    }
    if (character === ';') {
      inComment = true;
      index += 1;
      continue;
    }
    if (character === '"') {
      inString = true;
      index += 1;
      continue;
    }
    if (character === '(') {
      depth += 1;
      if (sceneDepth === 0 && source.startsWith('scene', index + 1)) {
        const next = source[index + 6] || '';
        if (!/[A-Za-z0-9_-]/.test(next)) sceneDepth = depth;
      }
      index += 1;
      continue;
    }
    if (character === ')') {
      if (sceneDepth > 0 && depth === sceneDepth) return index;
      depth -= 1;
      index += 1;
      continue;
    }
    index += 1;
  }
  return -1;
}

function insertSceneChild(source, snippet) {
  const close = findSceneClose(source);
  if (close < 0) return null;
  const lineStart = source.lastIndexOf('\n', close - 1) + 1;
  const indentMatch = source.slice(lineStart, close).match(/^\s*/);
  const indent = indentMatch ? indentMatch[0] : '';
  const before = source.slice(0, close).replace(/\s*$/, '');
  return `${before}\n${indent}  ${snippet}\n${indent}${source.slice(close)}`;
}

async function uploadAssetFile(file) {
  const MAX_BYTES = 32 * 1024 * 1024;
  if (!file) return;
  if (!/\.(obj|glb)$/i.test(file.name)) {
    showToast('只支持上传 .obj 或 .glb 网格资产。', true);
    return;
  }
  if (file.size > MAX_BYTES) {
    showToast('资产文件超过 32 MB 上限。', true);
    return;
  }
  setStatus('正在上传资产…');
  try {
    const base64 = await readFileAsBase64(file);
    const data = await fetchJson('/api/assets', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-LingMo-UI': '1' },
      body: JSON.stringify({ name: file.name, data: base64 }),
    });
    if (!data.ok) throw new Error(data.error || data.errors?.[0]?.message || '上传资产失败。');
    const stem = data.name.replace(/\.[^.]+$/, '');
    const importFunction = data.kind === 'obj' ? 'import-obj' : 'import-glb';
    const snippet = `(${importFunction} "${data.path}" :name "${stem}" :color "#60a5fa" :material "glossy")`;
    const editor = $('source-editor');
    let nextSource = insertSceneChild(editor.value, snippet);
    if (nextSource === null && !editor.value.trim()) {
      nextSource = `(part "asset-scene"\n  (scene\n    ${snippet}))`;
    }
    if (nextSource !== null) {
      state.paramOverrides = {};
      editor.value = nextSource;
      editor.dispatchEvent(new Event('input', { bubbles: true }));
      showToast(`已上传 ${data.name}，并插入到第一个 scene。`);
      await runSource();
    } else {
      let copied = false;
      try {
        await navigator.clipboard.writeText(snippet);
        copied = true;
      } catch {
        copied = false;
      }
      showToast(
        copied
          ? `已上传 ${data.name}；当前源码没有 (scene ...)，import 片段已复制到剪贴板。`
          : `已上传 ${data.name}；当前源码没有 (scene ...)，请手动添加 import 片段。`,
        true,
      );
      setStatus(`资产已上传：${data.path}`, 'ok');
    }
  } catch (error) {
    showToast(`上传资产失败：${error.message}`, true);
    setStatus('资产上传失败', 'error');
  } finally {
    $('asset-file').value = '';
  }
}

function setStatusRight(data) {
  const metrics = data.model?.metrics;
  if (!metrics) return;
  const kernel = $('kernel-badge').textContent;
  $('status-right').textContent = `${kernel} · ${metrics.triangles} tris · ${data.id}`;
}

/* -------------------------------------------------------------------------- */
/* Render panel                                                               */
/* -------------------------------------------------------------------------- */

function renderParams() {
  const params = new URLSearchParams();
  params.set('view', state.currentView);
  params.set('w', $('render-width').value || '900');
  params.set('h', $('render-height').value || '675');
  params.set('material', $('render-material').value);
  params.set('environment', $('render-environment').value);
  params.set('color', $('render-color').value);
  params.set('background', $('render-background').value);
  params.set('shadow', $('render-shadow').checked ? '1' : '0');
  params.set('gradient', $('render-gradient').checked ? '1' : '0');
  return params;
}

function clearRenderPreview() {
  if (state.previewUrl) {
    URL.revokeObjectURL(state.previewUrl);
    state.previewUrl = null;
  }
  const image = $('render-preview');
  image.removeAttribute('src');
  image.classList.remove('visible');
  const status = $('render-status');
  status.textContent = '模型已更新，可以渲染。';
  status.className = 'inline-status';
}

function requireModel() {
  if (!state.modelId) {
    showToast('先在左侧运行一个模型。', true);
    return false;
  }
  return true;
}

async function requestRender(turntable = false) {
  if (!requireModel()) return;
  const params = renderParams();
  if (turntable) {
    params.set('turntable', '1');
    params.set('frames', '12');
  }
  const status = $('render-status');
  status.className = 'inline-status';
  status.textContent = turntable ? '正在渲染 360° 转台…' : '正在渲染…';
  $('render-btn').disabled = true;
  $('turntable-btn').disabled = true;
  try {
    const response = await fetch(
      `/api/model/${encodeURIComponent(state.modelId)}/render?${params.toString()}`,
    );
    if (!response.ok) {
      const text = await response.text();
      throw new Error(text || `HTTP ${response.status}`);
    }
    const blob = await response.blob();
    if (state.previewUrl) URL.revokeObjectURL(state.previewUrl);
    state.previewUrl = URL.createObjectURL(blob);
    const image = $('render-preview');
    image.src = state.previewUrl;
    image.classList.add('visible');
    status.textContent = turntable ? '360° 转台已生成。' : '渲染完成。';
    status.className = 'inline-status success';
  } catch (error) {
    status.textContent = `渲染失败：${error.message}`;
    status.className = 'inline-status error';
  } finally {
    $('render-btn').disabled = false;
    $('turntable-btn').disabled = false;
  }
}

/* -------------------------------------------------------------------------- */
/* Domestic-model AI panel                                                    */
/* -------------------------------------------------------------------------- */

const AI_STORAGE_KEY = 'lingmo.ai.settings';

function currentProvider() {
  return PROVIDERS[$('ai-provider').value] || PROVIDERS.deepseek;
}

function applyProviderPreset(provider) {
  const preset = PROVIDERS[provider] || PROVIDERS.deepseek;
  $('ai-base-url').value = preset.baseUrl;
  $('ai-model').value = preset.model;
}

function loadAiSettings() {
  let saved = {};
  try {
    saved = JSON.parse(window.localStorage.getItem(AI_STORAGE_KEY) || '{}');
  } catch {
    saved = {};
  }
  const provider = PROVIDERS[saved.provider] ? saved.provider : 'deepseek';
  $('ai-provider').value = provider;
  const preset = PROVIDERS[provider];
  $('ai-base-url').value = saved.baseUrl || preset.baseUrl;
  $('ai-model').value = saved.model || preset.model;
  $('ai-api-key').value = saved.apiKey || '';
  $('ai-prompt').value = saved.prompt || '';
  $('ai-auto-run').checked = saved.autoRun !== false;
}

function saveAiSettings() {
  try {
    window.localStorage.setItem(
      AI_STORAGE_KEY,
      JSON.stringify({
        provider: $('ai-provider').value,
        baseUrl: $('ai-base-url').value.trim(),
        model: $('ai-model').value.trim(),
        apiKey: $('ai-api-key').value,
        prompt: $('ai-prompt').value,
        autoRun: $('ai-auto-run').checked,
      }),
    );
  } catch {
    // Local storage can be unavailable in private/embedded contexts; the UI
    // still works for the current session.
  }
}

function stripCodeFence(text) {
  const trimmed = text.trim();
  const fence = trimmed.match(/^```(?:[a-zA-Z0-9_-]+)?\s*\n([\s\S]*?)\n```\s*$/);
  return fence ? fence[1].trim() : trimmed;
}

async function ensureManual() {
  if (state.manual) return state.manual;
  try {
    const response = await fetch('/api/manual');
    if (response.ok) state.manual = await response.text();
  } catch {
    state.manual = '';
  }
  return state.manual;
}

async function generateWithAi() {
  if ($('ai-generate-btn').disabled) return;
  const baseUrl = $('ai-base-url').value.trim();
  const model = $('ai-model').value.trim();
  const prompt = $('ai-prompt').value.trim();
  if (!baseUrl || !model) {
    setStatus('AI 需要 Base URL 和模型名。', 'error');
    showToast('在 AI 助手面板里填写 Base URL 和模型名。', true);
    return;
  }
  if (!prompt) {
    showToast('先写一句需求，例如“双色桌面充电座”。', true);
    setStatus('AI 提示词为空。', 'error');
    return;
  }

  const button = $('ai-generate-btn');
  const status = $('ai-status');
  button.disabled = true;
  status.className = 'inline-status';
  status.textContent = `正在调用 ${currentProvider().label} ${model} …`;
  setStatus('AI 正在生成 Ling 源码…');
  try {
    const manual = await ensureManual();
    const currentSource = $('source-editor').value.trim();
    const system = [
      '你是 LingMo 灵模的建模助手。只输出一段可以直接运行的 Ling 2 源码。',
      '要求：源码必须包含一个 (part "...")，必须是可编译的完整文件；不要输出 Markdown 代码围栏，不要解释，不要写多余文本。',
      'LingMo 是参数化产品建模引擎，单位是 mm；优先使用标准库与内置操作，避免不存在的操作。',
      '需要分件颜色/材质时使用 (paint "...") 和 (scene ...)；布尔做在 paint 之前。',
      '如果需求无法完整建模，先给出可运行的最小版本，并在注释中说明简化。',
      manual ? `\n以下是当前 Ling / API 手册，请以它为准：\n${manual}` : '',
    ]
      .filter(Boolean)
      .join('\n');

    const user = [
      currentSource ? `当前源码（可修改）：\n${currentSource}` : '',
      `用户需求：\n${prompt}`,
    ]
      .filter(Boolean)
      .join('\n\n');

    const data = await fetchJson('/api/ai/chat', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-LingMo-UI': '1' },
      body: JSON.stringify({
        provider: $('ai-provider').value,
        baseUrl,
        apiKey: $('ai-api-key').value,
        model,
        temperature: 0.2,
        messages: [
          { role: 'system', content: system },
          { role: 'user', content: user },
        ],
      }),
    });
    if (!data.ok) {
      throw new Error(data.error || 'AI 调用失败。');
    }
    const content = stripCodeFence(data.content || '');
    if (!content) throw new Error('模型返回了空内容。');
    state.paramOverrides = {};
    state.partEdits = {};
    state.selectedPartName = null;
    state.selectedPart = -1;
    $('source-editor').value = content;
    status.textContent = `已生成（${data.model || model}）。`;
    status.className = 'inline-status success';
    setStatus('AI 已生成 Ling 源码。', 'ok');
    if ($('ai-auto-run').checked) {
      await runSource();
    }
  } catch (error) {
    status.textContent = `AI 失败：${error.message}`;
    status.className = 'inline-status error';
    setStatus(`AI 失败：${error.message}`, 'error');
    showToast(`AI 调用失败：${error.message}`, true);
  } finally {
    button.disabled = false;
    saveAiSettings();
  }
}

/* -------------------------------------------------------------------------- */
/* Wire-up                                                                    */
/* -------------------------------------------------------------------------- */

function setInspectorTab(tab) {
  document.querySelectorAll('[data-inspector-tab]').forEach((button) => {
    button.classList.toggle('active', button.dataset.inspectorTab === tab);
  });
  document.querySelectorAll('.inspector-page').forEach((page) => {
    page.classList.toggle('active', page.id === `inspector-${tab}`);
  });
}

function onResize() {
  const width = viewportElement.clientWidth;
  const height = viewportElement.clientHeight;
  if (!width || !height) return;
  renderer.setSize(width, height, false);
  camera.aspect = width / height;
  camera.updateProjectionMatrix();
}

async function bootstrap() {
  resizeObserver.observe(viewportElement);
  onResize();

  document.querySelectorAll('[data-inspector-tab]').forEach((button) => {
    button.addEventListener('click', () => setInspectorTab(button.dataset.inspectorTab));
  });
  document.querySelectorAll('.viewport-toolbar [data-view]').forEach((button) => {
    button.addEventListener('click', () => setView(button.dataset.view));
  });

  $('run-btn').addEventListener('click', runSource);
  $('run-btn-inline').addEventListener('click', runSource);
  $('import-asset-btn').addEventListener('click', () => $('asset-file').click());
  $('asset-file').addEventListener('change', () => {
    const file = $('asset-file').files?.[0];
    if (file) uploadAssetFile(file);
  });
  $('clear-btn').addEventListener('click', () => {
    state.paramOverrides = {};
    state.partEdits = {};
    state.selectedPartName = null;
    state.selectedPart = -1;
    $('source-editor').value = '';
    $('source-editor').focus();
  });
  $('source-editor').addEventListener('input', () => {
    state.paramOverrides = {};
    state.partEdits = {};
    state.selectedPartName = null;
    state.selectedPart = -1;
  });
  $('toggle-edges').addEventListener('click', (event) => {
    state.showEdges = !state.showEdges;
    event.currentTarget.classList.toggle('active', state.showEdges);
    if (currentEdges) currentEdges.visible = state.showEdges;
  });
  $('toggle-rotate').addEventListener('click', (event) => {
    state.autoRotate = !state.autoRotate;
    event.currentTarget.classList.toggle('active', state.autoRotate);
  });
  $('render-btn').addEventListener('click', () => requestRender(false));
  $('turntable-btn').addEventListener('click', () => requestRender(true));

  $('ai-provider').addEventListener('change', () => {
    if ($('ai-provider').value !== 'custom') {
      applyProviderPreset($('ai-provider').value);
      saveAiSettings();
    }
  });
  for (const id of [
    'ai-base-url',
    'ai-model',
    'ai-api-key',
    'ai-prompt',
    'ai-auto-run',
    'render-material',
    'render-environment',
    'render-color',
    'render-background',
    'render-shadow',
    'render-gradient',
    'render-width',
    'render-height',
  ]) {
    $(id).addEventListener('change', () => {
      if (id.startsWith('ai-')) saveAiSettings();
    });
  }
  $('ai-generate-btn').addEventListener('click', generateWithAi);
  $('ai-clear-btn').addEventListener('click', () => {
    $('ai-prompt').value = '';
    $('ai-status').textContent = '尚未调用模型。';
    $('ai-status').className = 'inline-status';
  });

  document.addEventListener('keydown', (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') {
      event.preventDefault();
      runSource();
    }
  });

  loadAiSettings();
  setInspectorTab('model');

  try {
    const health = await fetchJson('/api/health');
    const kernel = health.kernel || 'unknown kernel';
    $('kernel-badge').textContent = `${health.kernelName || 'kernel'} · v${health.version || '?'}`;
    $('kernel-badge').title = kernel;
    setStatus('已连接 LingMo 引擎。', 'ok');
  } catch (error) {
    setStatus(`无法连接引擎：${error.message}`, 'error');
  }

  await loadExamples();
  if (state.examples.length) {
    const preferred =
      state.examples.find((example) => example.name.includes('desk-charger')) || state.examples[0];
    await loadExample(preferred.name);
  }
}

const resizeObserver = new ResizeObserver(onResize);

function animate() {
  requestAnimationFrame(animate);
  if (state.autoRotate) turntable.rotation.y += 0.006;
  controls.update();
  renderer.render(scene, camera);
}

bootstrap();
animate();
