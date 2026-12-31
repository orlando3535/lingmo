import { LingError } from './errors.js';

/**
 * Ling reader.
 *
 * Ling is a deliberately small S-expression language:
 *   (op arg1 arg2 :key value)
 * Numbers are millimetres by default; a length unit suffix is accepted
 * (`10mm`, `2cm`, `1in`). Angles are degrees (`rad` is converted for you).
 * `;` and `//` start line comments. `,` is whitespace. Vectors use `[...]`.
 */

const NUMBER_RE =
  /^([+-]?(?:(?:\d+(?:\.\d*)?)|(?:\.\d+))(?:[eE][+-]?\d+)?)([a-zA-Z]*)$/;

const LENGTH_UNITS = {
  '': 1,
  mm: 1,
  cm: 10,
  m: 1000,
  um: 0.001,
  in: 25.4,
  ft: 304.8,
  deg: 1,
  rad: 180 / Math.PI,
};

const UNKNOWN_UNIT_HINT =
  '支持的长度单位：mm、cm、m、um、in、ft；角度单位：deg、rad。默认长度单位为 mm、角度单位为度。';

class Reader {
  constructor(source, file) {
    this.src = String(source).replace(/^\uFEFF/, '');
    this.file = file || '<input>';
    this.i = 0;
    this.line = 1;
    this.col = 1;
  }

  eof() {
    return this.i >= this.src.length;
  }

  peek(offset = 0) {
    return this.src[this.i + offset];
  }

  loc() {
    return { file: this.file, line: this.line, col: this.col };
  }

  advance() {
    const ch = this.src[this.i++];
    if (ch === '\n') {
      this.line += 1;
      this.col = 1;
    } else {
      this.col += 1;
    }
    return ch;
  }

  skip() {
    for (;;) {
      const ch = this.peek();
      if (ch === undefined) return;
      if (ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r' || ch === ',' || ch === '\f') {
        this.advance();
        continue;
      }
      if (ch === ';') {
        while (!this.eof() && this.peek() !== '\n') this.advance();
        continue;
      }
      if (ch === '/' && this.peek(1) === '/') {
        while (!this.eof() && this.peek() !== '\n') this.advance();
        continue;
      }
      return;
    }
  }

  fail(code, message, hint, loc) {
    throw new LingError({ code, message, hint, loc: loc || this.loc(), phase: 'parse' });
  }

  readToken() {
    let out = '';
    while (!this.eof()) {
      const ch = this.peek();
      if (
        ch === ' ' ||
        ch === '\t' ||
        ch === '\n' ||
        ch === '\r' ||
        ch === '\f' ||
        ch === ',' ||
        ch === '(' ||
        ch === ')' ||
        ch === '[' ||
        ch === ']' ||
        ch === '"' ||
        ch === "'" ||
        ch === ';'
      ) {
        break;
      }
      if (ch === '/' && this.peek(1) === '/') break;
      out += this.advance();
    }
    return out;
  }

  readExpr() {
    this.skip();
    if (this.eof()) {
      this.fail('PARSE_EOF', '表达式不完整：缺少一个值。', '在末尾补上数字、字符串或括号表达式。');
    }
    const ch = this.peek();
    const start = this.loc();

    if (ch === '(') return this.readList();
    if (ch === '[') return this.readVector();
    if (ch === ')' || ch === ']') {
      this.fail(
        'PARSE_UNEXPECTED',
        `意外的 '${ch}'：这里没有对应的左括号。`,
        "检查括号是否成对；向量以 '[' 开头、以 ']' 结尾。",
        start,
      );
    }
    if (ch === '"' || ch === "'") return this.readString();
    if (ch === ':') return this.readKeyword();
    if (ch === '#') return this.readColor();

    const token = this.readToken();
    if (!token) {
      this.fail('PARSE_UNEXPECTED', `无法解析字符 '${ch}'。`, '请检查是否有非法字符。', start);
    }

    if (token === 'true' || token === 'false') {
      return { type: 'bool', value: token === 'true', loc: start };
    }

    const m = NUMBER_RE.exec(token);
    if (m) {
      const raw = Number(m[1]);
      const unit = m[2].toLowerCase();
      const factor = LENGTH_UNITS[unit];
      if (factor === undefined) {
        this.fail(
          'PARSE_UNIT',
          `未知单位 '${m[2]}'（出现在数字 '${token}' 中）。`,
          UNKNOWN_UNIT_HINT,
          start,
        );
      }
      if (!Number.isFinite(raw)) {
        this.fail('PARSE_NUMBER', `数字 '${token}' 不是有限值。`, '请使用普通十进制或科学计数法数字。', start);
      }
      return { type: 'number', value: raw * factor, loc: start };
    }

    return { type: 'symbol', name: token, loc: start };
  }

  readList() {
    const start = this.loc();
    this.advance(); // (
    const items = [];
    for (;;) {
      this.skip();
      if (this.eof()) {
        this.fail(
          'PARSE_UNCLOSED',
          "列表没有闭合：缺少 ')'。",
          "检查括号是否成对；每个 '(' 都需要一个 ')'。",
          start,
        );
      }
      if (this.peek() === ')') {
        this.advance();
        return { type: 'list', items, loc: start };
      }
      items.push(this.readExpr());
    }
  }

  readVector() {
    const start = this.loc();
    this.advance(); // [
    const items = [];
    for (;;) {
      this.skip();
      if (this.eof()) {
        this.fail('PARSE_UNCLOSED', "向量没有闭合：缺少 ']'。", "每个 '[' 都需要一个 ']'。", start);
      }
      if (this.peek() === ']') {
        this.advance();
        return { type: 'vector', items, loc: start };
      }
      if (this.peek() === ')') {
        this.fail('PARSE_MISMATCH', "括号不匹配：向量里出现了 ')'。", "应使用 ']' 结束向量。", start);
      }
      items.push(this.readExpr());
    }
  }

  readString() {
    const start = this.loc();
    const quote = this.advance();
    let out = '';
    for (;;) {
      if (this.eof()) {
        this.fail('PARSE_STRING', '字符串没有闭合。', '补上结尾的引号。', start);
      }
      const ch = this.advance();
      if (ch === quote) break;
      if (ch !== '\\') {
        out += ch;
        continue;
      }
      if (this.eof()) {
        this.fail('PARSE_STRING', '字符串转义不完整。', '补上反斜杠后的字符。', start);
      }
      const esc = this.advance();
      if (esc === 'n') out += '\n';
      else if (esc === 'r') out += '\r';
      else if (esc === 't') out += '\t';
      else if (esc === 'b') out += '\b';
      else if (esc === 'f') out += '\f';
      else if (esc === '0') out += '\0';
      else if (esc === '\\' || esc === '"' || esc === "'") out += esc;
      else if (esc === 'u') {
        const hex = this.src.slice(this.i, this.i + 4);
        if (/^[0-9a-fA-F]{4}$/.test(hex)) {
          for (let k = 0; k < 4; k++) this.advance();
          out += String.fromCharCode(parseInt(hex, 16));
        } else {
          out += 'u';
        }
      } else {
        // Be forgiving: unknown escapes keep the escaped character.
        out += esc;
      }
    }
    return { type: 'string', value: out, loc: start };
  }

  readKeyword() {
    const start = this.loc();
    this.advance(); // :
    const name = this.readToken();
    if (!name) {
      this.fail('PARSE_KEYWORD', "关键字 ': ' 后面缺少名称。", '写法示例：:center、:r、:h。', start);
    }
    return { type: 'keyword', name, loc: start };
  }

  readColor() {
    const start = this.loc();
    const token = this.readToken();
    if (!/^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(token)) {
      this.fail(
        'PARSE_COLOR',
        `颜色格式无效：'${token}'。`,
        '请使用 #RGB 或 #RRGGBB，例如 #4f7cff。',
        start,
      );
    }
    return { type: 'string', value: token, color: true, loc: start };
  }

  parseProgram() {
    const forms = [];
    for (;;) {
      this.skip();
      if (this.eof()) break;
      forms.push(this.readExpr());
    }
    return forms;
  }
}

export function parse(source, options = {}) {
  const reader = new Reader(source, options.file);
  return reader.parseProgram();
}
