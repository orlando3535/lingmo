import { LingError, suggest, locOf } from './errors.js';
import { getBuiltin, aliasTarget, builtinNames, allAliases } from './builtins.js';
import { Solid, Component, describeValue, serializableValue } from './values.js';
import { normalizeColor, colorNames } from './color.js';
import { statusHint } from './kernel.js';

const STATEMENT_FORMS = new Set(['param', 'define', 'component', 'use', 'color', 'assert']);
const CONSTANTS = {
  pi: Math.PI,
  tau: Math.PI * 2,
  e: Math.E,
};

export class Env {
  constructor(parent, { kind = 'block', file = null } = {}) {
    this.parent = parent || null;
    this.kind = kind;
    this.file = file;
    this.vars = new Map();
  }

  define(name, value) {
    this.vars.set(name, value);
  }

  lookup(name) {
    if (this.vars.has(name)) return { found: true, value: this.vars.get(name) };
    if (this.parent) return this.parent.lookup(name);
    return { found: false, value: undefined };
  }

  names() {
    const out = [];
    const seen = new Set();
    let env = this;
    while (env) {
      for (const name of env.vars.keys()) {
        if (!seen.has(name)) {
          seen.add(name);
          out.push(name);
        }
      }
      env = env.parent;
    }
    return out;
  }
}

function headName(node) {
  if (!node || node.type !== 'list' || !node.items.length) return null;
  const head = node.items[0];
  return head && head.type === 'symbol' ? head.name : null;
}

function attachLoc(err, node) {
  if (err instanceof LingError) {
    if (!err.loc && node && node.loc) err.loc = node.loc;
    return err;
  }
  if (err && err.name === 'ManifoldError') {
    return new LingError({
      code: 'GEOMETRY_ERROR',
      message: `几何内核错误：${err.message}`,
      hint: statusHint(err.code),
      loc: node?.loc || null,
      details: { kernelCode: err.code },
    });
  }
  const wrapped = new LingError({
    code: 'INTERNAL_ERROR',
    message: `引擎内部错误：${err && err.message ? err.message : String(err)}`,
    hint: '这是引擎自身的问题，不是模型写法的问题。请保留复现用的源代码与操作步骤。',
    loc: node?.loc || null,
  });
  wrapped.cause = err;
  return wrapped;
}

function isTruthy(value) {
  if (value === false || value === null || value === undefined) return false;
  if (typeof value === 'number') return value !== 0;
  if (typeof value === 'string') return value.length > 0;
  return true;
}

function fmtDefault(node) {
  if (!node) return '';
  if (node.type === 'number') return String(node.value);
  if (node.type === 'string') return JSON.stringify(node.value);
  if (node.type === 'bool') return String(node.value);
  if (node.type === 'symbol') return node.name;
  if (node.type === 'vector') return '[...]';
  return '(...)';
}

function parseParamForm(node) {
  const items = node.items;
  const nameNode = items[1];
  if (!nameNode || nameNode.type !== 'symbol') {
    throw new LingError({
      code: 'PARAM_SYNTAX',
      message: 'param 的第一个参数必须是参数名（符号）。',
      hint: '写法：(param width 100 "宽度")。',
      loc: locOf(nameNode) || locOf(node),
    });
  }
  if (items.length < 3) {
    throw new LingError({
      code: 'PARAM_SYNTAX',
      message: `param '${nameNode.name}' 缺少默认值。`,
      hint: '写法：(param width 100 "宽度")。',
      loc: locOf(node),
    });
  }
  if (items.length > 4) {
    throw new LingError({
      code: 'PARAM_SYNTAX',
      message: `param '${nameNode.name}' 的参数过多。`,
      hint: 'param 只接受：名称、默认值、可选描述字符串。',
      loc: locOf(node),
    });
  }
  let description = '';
  if (items[3] !== undefined) {
    if (items[3].type !== 'string') {
      throw new LingError({
        code: 'PARAM_SYNTAX',
        message: `param '${nameNode.name}' 的描述必须是字符串。`,
        hint: '例如：(param width 100 "宽度，单位 mm")。',
        loc: locOf(items[3]),
      });
    }
    description = items[3].value;
  }
  return {
    name: nameNode.name,
    nameNode,
    defaultNode: items[2],
    description,
    loc: locOf(node),
  };
}

export class Evaluator {
  constructor({ loader, state }) {
    this.loader = loader;
    this.state = state;
    this.fileStack = [];
    this.callStack = [];
  }

  get currentFile() {
    return this.fileStack.length ? this.fileStack[this.fileStack.length - 1] : null;
  }

  /* ---------------------------- entry point ---------------------------- */

  run(forms, env, rootFile) {
    this.fileStack.push(rootFile || '<input>');
    try {
      const result = this.evalBlock(forms, env);
      return { ...result, env };
    } finally {
      this.fileStack.pop();
    }
  }

  /* ------------------------------ blocks ------------------------------- */

  evalBlock(forms, env, { skipParams = false } = {}) {
    let last;
    let hasValue = false;
    for (const form of forms) {
      const head = headName(form);
      if (head === 'param') {
        if (!skipParams) this.evalParamForm(form, env);
        continue;
      }
      if (head === 'define') {
        this.evalDefine(form, env);
        continue;
      }
      if (head === 'component') {
        this.evalComponent(form, env);
        continue;
      }
      if (head === 'use') {
        this.evalUse(form, env);
        continue;
      }
      if (head === 'color') {
        this.evalColor(form, env);
        continue;
      }
      if (head === 'assert') {
        this.evalAssert(form, env);
        continue;
      }
      last = this.evalExpr(form, env);
      hasValue = true;
    }
    return { value: last, hasValue };
  }

  evalParamForm(node, env) {
    const spec = parseParamForm(node);
    let value;
    const scope = env.kind === 'root' || env.kind === 'part' ? env.kind : 'block';
    if ((env.kind === 'root' || env.kind === 'part') && Object.prototype.hasOwnProperty.call(this.state.overrides, spec.name)) {
      value = this.state.overrides[spec.name];
      this.state.appliedOverrides.add(spec.name);
    } else {
      value = this.evalExpr(spec.defaultNode, env);
    }
    env.define(spec.name, value);
    if (env.kind === 'root' || env.kind === 'part') {
      this.state.params = this.state.params.filter(
        (p) => !(p.name === spec.name && p.scope === scope),
      );
      this.state.params.push({
        name: spec.name,
        value: serializableValue(value),
        description: spec.description || null,
        scope,
      });
    }
    return value;
  }

  evalDefine(node, env) {
    const items = node.items;
    if (items.length !== 3 || items[1]?.type !== 'symbol') {
      throw new LingError({
        code: 'DEFINE_SYNTAX',
        message: 'define 的写法是 (define 名称 表达式)。',
        hint: '例如：(define base (box [100 80 6]))。',
        loc: locOf(node),
      });
    }
    const name = items[1].name;
    const value = this.evalExpr(items[2], env);
    env.define(name, value);
    return value;
  }

  evalComponent(node, env) {
    const items = node.items;
    if (items.length < 2 || items[1]?.type !== 'symbol') {
      throw new LingError({
        code: 'COMPONENT_SYNTAX',
        message: 'component 需要组件名，例如 (component enclosure ...)。',
        hint: '组件名使用不带引号的符号，例如 enclosure 或 phone-stand。',
        loc: locOf(node),
      });
    }
    const name = items[1].name;
    const body = items.slice(2);
    const params = [];
    const seen = new Set();
    for (const form of body) {
      if (headName(form) === 'param') {
        const spec = parseParamForm(form);
        if (seen.has(spec.name)) {
          throw new LingError({
            code: 'DUPLICATE_PARAM',
            message: `组件 ${name} 重复定义了参数 '${spec.name}'。`,
            hint: '删除重复的 param。',
            loc: spec.loc,
          });
        }
        seen.add(spec.name);
        params.push(spec);
      }
    }
    const component = new Component({
      name,
      params,
      body,
      closure: env,
      file: this.currentFile,
      loc: locOf(node),
    });
    env.define(name, component);
    return component;
  }

  evalUse(node, env) {
    const items = node.items;
    if (items.length !== 2) {
      throw new LingError({
        code: 'USE_SYNTAX',
        message: 'use 的写法是 (use "路径")，例如 (use "std")。',
        hint: '标准库请写 (use "std")。',
        loc: locOf(node),
      });
    }
    let spec = this.evalExpr(items[1], env);
    if (typeof spec !== 'string') {
      throw new LingError({
        code: 'TYPE_ERROR',
        message: `use 需要字符串路径，但得到${describeValue(spec)}。`,
        hint: '例如：(use "std")。',
        loc: locOf(items[1]),
      });
    }
    let loaded;
    try {
      loaded = this.loader.load(spec, env.file || this.currentFile);
    } catch (err) {
      throw attachLoc(err, node);
    }
    if (this.fileStack.includes(loaded.file)) {
      throw new LingError({
        code: 'USE_CYCLE',
        message: `use 出现循环引用：${loaded.file}`,
        hint: '检查被 use 的文件是否又直接或间接 use 了调用者。',
        loc: locOf(node),
      });
    }
    this.fileStack.push(loaded.file);
    try {
      this.evalBlock(loaded.forms, env);
    } finally {
      this.fileStack.pop();
    }
    return null;
  }

  evalColor(node, env) {
    const items = node.items;
    if (items.length !== 2) {
      throw new LingError({
        code: 'COLOR_SYNTAX',
        message: 'color 的写法是 (color "#RRGGBB") 或 (color #RRGGBB)。',
        hint: `也可以使用常用颜色名：${colorNames().slice(0, 12).join('、')} 等。`,
        loc: locOf(node),
      });
    }
    const raw = this.evalExpr(items[1], env);
    if (typeof raw !== 'string') {
      throw new LingError({
        code: 'TYPE_ERROR',
        message: `color 需要颜色字符串，但得到${describeValue(raw)}。`,
        hint: '例如：(color "#ff7f50") 或 (color #ff7f50)。',
        loc: locOf(items[1]),
      });
    }
    const color = normalizeColor(raw);
    if (!color) {
      throw new LingError({
        code: 'INVALID_COLOR',
        message: `无法识别颜色 '${raw}'。`,
        hint: `请使用 #RGB/#RRGGBB，或以下名称：${colorNames().join('、')}。`,
        loc: locOf(items[1]),
      });
    }
    this.state.color = color;
    return null;
  }

  evalAssert(node, env) {
    const items = node.items;
    if (items.length < 2 || items.length > 3) {
      throw new LingError({
        code: 'ASSERT_SYNTAX',
        message: 'assert 的写法是 (assert 条件) 或 (assert 条件 "失败说明")。',
        loc: locOf(node),
      });
    }
    const cond = this.evalExpr(items[1], env);
    if (isTruthy(cond)) return null;
    let message = '';
    if (items[2]) {
      const msg = this.evalExpr(items[2], env);
      message = typeof msg === 'string' ? msg : describeValue(msg);
    }
    throw new LingError({
      code: 'ASSERTION_FAILED',
      message: message ? `模型断言失败：${message}` : '模型断言失败。',
      hint: '这是模型自检条件没有通过。请调整参数，或查看条件表达式中的约束。',
      loc: locOf(node),
    });
  }

  /* --------------------------- expressions ----------------------------- */

  evalExpr(node, env) {
    try {
      return this.evalExprInner(node, env);
    } catch (err) {
      throw attachLoc(err, node);
    }
  }

  evalExprInner(node, env) {
    switch (node.type) {
      case 'number':
        return node.value;
      case 'string':
        return node.value;
      case 'bool':
        return node.value;
      case 'vector':
        return node.items.map((item) => this.evalExpr(item, env));
      case 'keyword':
        throw new LingError({
          code: 'UNEXPECTED_KEYWORD',
          message: `关键字 :${node.name} 只能作为操作的命名参数使用。`,
          hint: '例如：(box [10 20 30] :center true)。',
          loc: locOf(node),
        });
      case 'symbol':
        return this.evalSymbol(node, env);
      case 'list':
        return this.evalList(node, env);
      default:
        throw new LingError({
          code: 'INTERNAL_ERROR',
          message: `无法求值的节点类型：${node.type}`,
          loc: locOf(node),
        });
    }
  }

  evalSymbol(node, env) {
    const name = node.name;
    const found = env.lookup(name);
    if (found.found) return found.value;
    if (Object.prototype.hasOwnProperty.call(CONSTANTS, name)) return CONSTANTS[name];
    const builtin = getBuiltin(name) || aliasTarget(name);
    if (builtin) {
      throw new LingError({
        code: 'BUILTIN_AS_VALUE',
        message: `内置操作 '${name}' 不能当作值使用。`,
        hint: `请在调用中使用它，例如 (${builtin.name} ...)。`,
        loc: locOf(node),
      });
    }
    const candidates = [
      ...env.names(),
      ...builtinNames(),
      ...allAliases(),
      ...Object.keys(CONSTANTS),
    ];
    const s = suggest(name, candidates);
    throw new LingError({
      code: 'UNKNOWN_SYMBOL',
      message: `未知名称 '${name}'。`,
      hint: s
        ? `你是不是想用 '${s}'？如果这是参数，请先用 (param ${name} ...) 或 (define ${name} ...) 定义。`
        : '检查拼写；可用参数/定义需先声明。完整操作表可通过 ling_capabilities / GET /api/capabilities 获取。',
      loc: locOf(node),
    });
  }

  evalList(node, env) {
    const items = node.items;
    if (!items.length) {
      throw new LingError({
        code: 'EMPTY_FORM',
        message: '空列表 () 不是有效表达式。',
        hint: '删掉它，或写成 (操作 ...)。',
        loc: locOf(node),
      });
    }
    const head = items[0];
    if (head.type !== 'symbol') {
      throw new LingError({
        code: 'INVALID_HEAD',
        message: '调用表达式的第一个元素必须是操作名（符号）。',
        hint: '例如：(box [10 20 30])；不支持把表达式作为函数名。',
        loc: locOf(head),
      });
    }
    const name = head.name;

    if (name === 'if') return this.evalIf(node, env);
    if (name === 'part') return this.evalPart(node, env);
    if (name === 'param' || name === 'define' || name === 'component' || name === 'use' || name === 'color' || name === 'assert') {
      throw new LingError({
        code: 'MISPLACED_STATEMENT',
        message: `'${name}' 只能作为顶层/组件体中的语句使用，不能嵌在表达式里。`,
        hint: "请把这条语句移到所在块（part/component）的顶层。",
        loc: locOf(node),
      });
    }

    const found = env.lookup(name);
    if (found.found) {
      if (found.value && found.value.kind === 'component') {
        return this.callComponent(found.value, node, env);
      }
      throw new LingError({
        code: 'NOT_CALLABLE',
        message: `'${name}' 不是可调用的操作，它是${describeValue(found.value)}。`,
        hint: '变量/常量不能像函数一样调用；请直接使用它，或检查是否重名。',
        loc: locOf(head),
      });
    }

    const builtin = getBuiltin(name) || aliasTarget(name);
    if (!builtin) {
      const candidates = [...env.names(), ...builtinNames(), ...allAliases(), ...Object.keys(CONSTANTS)];
      const s = suggest(name, candidates);
      throw new LingError({
        code: 'UNKNOWN_OPERATION',
        message: `未知操作 '${name}'。`,
        hint: s
          ? `你是不是想用 '${s}'？`
          : '检查操作名；可通过 ling_capabilities / GET /api/capabilities 获取完整操作表。',
        loc: locOf(head),
      });
    }
    return this.callBuiltin(builtin, node, env);
  }

  evalIf(node, env) {
    const items = node.items;
    if (items.length < 3 || items.length > 4) {
      throw new LingError({
        code: 'IF_SYNTAX',
        message: 'if 的写法是 (if 条件 真分支) 或 (if 条件 真分支 假分支)。',
        loc: locOf(node),
      });
    }
    const cond = this.evalExpr(items[1], env);
    if (isTruthy(cond)) return this.evalExpr(items[2], env);
    if (items.length === 4) return this.evalExpr(items[3], env);
    return null;
  }

  evalPart(node, env) {
    const items = node.items.slice(1);
    let name = null;
    if (items.length && items[0].type === 'string') {
      name = items[0].value;
      items.shift();
    }
    if (!items.length) {
      throw new LingError({
        code: 'PART_EMPTY',
        message: 'part 里没有几何表达式。',
        hint: 'part 的最后一部分必须是一个求值为实体的表达式，例如 (part "box" (box [10 20 30]))。',
        loc: locOf(node),
      });
    }
    const partEnv = new Env(env, { kind: 'part', file: this.currentFile });
    if (name !== null) this.state.name = name;
    else if (!this.state.name) this.state.name = 'model';
    this.state.params = this.state.params.filter((p) => p.scope !== 'part');
    const result = this.evalBlock(items, partEnv);
    if (!result.hasValue) {
      throw new LingError({
        code: 'NO_GEOMETRY',
        message: 'part 中没有可用的几何结果。',
        hint: 'part 最后需要一个几何表达式（box、union、subtract 等）。',
        loc: locOf(node),
      });
    }
    if (!result.value || result.value.kind !== 'solid') {
      throw new LingError({
        code: 'NOT_A_SOLID',
        message: `part 的结果必须是三维实体，但得到${describeValue(result.value)}。`,
        hint: '请确保最后一条几何表达式返回实体；二维截面需要先 extrude/revolve。',
        loc: locOf(node),
      });
    }
    return result.value;
  }

  /* ----------------------------- calling ------------------------------- */

  splitAndEvalArgs(node, env) {
    const posNodes = [];
    const kwNodes = new Map();
    for (let i = 1; i < node.items.length; i++) {
      const item = node.items[i];
      if (item.type === 'keyword') {
        if (kwNodes.has(item.name)) {
          throw new LingError({
            code: 'DUPLICATE_KEYWORD',
            message: `关键字 :${item.name} 重复出现。`,
            hint: '每个关键字只写一次。',
            loc: locOf(item),
          });
        }
        const valueNode = node.items[i + 1];
        if (!valueNode || valueNode.type === 'keyword') {
          throw new LingError({
            code: 'MISSING_KEYWORD_VALUE',
            message: `关键字 :${item.name} 缺少值。`,
            hint: `写法：:${item.name} 值。`,
            loc: locOf(item),
          });
        }
        kwNodes.set(item.name, valueNode);
        i++;
      } else {
        posNodes.push(item);
      }
    }
    const pos = posNodes.map((n) => this.evalExpr(n, env));
    const kw = new Map();
    for (const [key, n] of kwNodes) kw.set(key, this.evalExpr(n, env));
    return { pos, kw };
  }

  callBuiltin(builtin, node, env) {
    const args = this.splitAndEvalArgs(node, env);
    try {
      const value = builtin.fn(args, { state: this.state, env });
      return value;
    } catch (err) {
      throw attachLoc(err, node);
    }
  }

  callComponent(component, node, env) {
    const args = this.splitAndEvalArgs(node, env);
    return this.invokeComponent(component, args, node, env, locOf(node));
  }

  invokeComponent(component, args, node, env, loc) {
    const paramNames = component.params.map((p) => p.name);
    if (args.pos.length > component.params.length) {
      throw new LingError({
        code: 'ARG_COUNT',
        message: `组件 ${component.name} 最多接受 ${component.params.length} 个位置参数，但得到 ${args.pos.length} 个。`,
        hint: component.params.length
          ? `推荐使用关键字参数：${component.params.map((p) => ':' + p.name).join(' ')}。`
          : '该组件没有参数。',
        loc,
      });
    }
    const overrides = new Map();
    for (let i = 0; i < args.pos.length; i++) {
      overrides.set(paramNames[i], args.pos[i]);
    }
    for (const [key, value] of args.kw) {
      if (!paramNames.includes(key)) {
        const s = suggest(key, paramNames);
        throw new LingError({
          code: 'UNKNOWN_PARAMETER',
          message: `组件 ${component.name} 没有参数 '${key}'。`,
          hint: paramNames.length
            ? `可用参数：${paramNames.join('、')}${s ? `；你是不是想用 '${s}'？` : ''}。`
            : '该组件没有参数。',
          loc,
        });
      }
      if (overrides.has(key)) {
        throw new LingError({
          code: 'DUPLICATE_ARG',
          message: `组件 ${component.name} 的参数 '${key}' 被重复赋值（位置参数和关键字参数各一次）。`,
          hint: '每个参数只赋值一次。',
          loc,
        });
      }
      overrides.set(key, value);
    }

    const child = new Env(component.closure, { kind: 'component', file: component.file || this.currentFile });
    const bound = [];
    for (const param of component.params) {
      let value;
      if (overrides.has(param.name)) {
        value = overrides.get(param.name);
      } else if (
        (env.kind === 'root' || env.kind === 'part') &&
        Object.prototype.hasOwnProperty.call(this.state.overrides, param.name)
      ) {
        value = this.state.overrides[param.name];
        this.state.appliedOverrides.add(param.name);
      } else {
        value = this.evalExpr(param.defaultNode, child);
      }
      child.define(param.name, value);
      bound.push({
        name: param.name,
        value: serializableValue(value),
        description: param.description || null,
        scope: 'component',
        component: component.name,
      });
    }

    if (env.kind === 'root') {
      this.state.componentCalls.push({ name: component.name, params: bound });
    }

    if (this.callStack.length >= 64) {
      throw new LingError({
        code: 'RECURSION_LIMIT',
        message: `组件调用嵌套超过 64 层（最后调用：${component.name}）。`,
        hint: '检查组件是否递归调用自己，或拆分为更少的层级。',
        loc,
      });
    }
    this.callStack.push(component.name);
    try {
      const result = this.evalBlock(component.body, child, { skipParams: true });
      return result.hasValue ? result.value : null;
    } finally {
      this.callStack.pop();
    }
  }
}

export function makeRootEnv(file) {
  return new Env(null, { kind: 'root', file });
}
