use crate::dimension::NumberUnit;
use crate::error::{LingError, Loc};

/// Ling reader.
///
/// Ling is a deliberately small S-expression language:
///   (op arg1 arg2 :key value)
/// Lengths are millimetres by default; `10mm`, `2cm`, `1in` are accepted.
/// Angles are degrees (`rad` is converted). `;` and `//` start comments.
/// `,` is whitespace. Vectors use `[...]`.
#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    pub loc: Loc,
}

#[derive(Clone, Debug)]
pub enum NodeKind {
    List(Vec<Node>),
    Symbol(String),
    Number(f64, NumberUnit),
    Str(String),
    Bool(bool),
    Keyword(String),
    Vector(Vec<Node>),
}

impl Node {
    pub fn list(&self) -> Option<&[Node]> {
        match &self.kind {
            NodeKind::List(items) => Some(items),
            _ => None,
        }
    }
    pub fn symbol(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Symbol(s) => Some(s),
            _ => None,
        }
    }
    pub fn string(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn vector(&self) -> Option<&[Node]> {
        match &self.kind {
            NodeKind::Vector(items) => Some(items),
            _ => None,
        }
    }
}

pub fn head_symbol(node: &Node) -> Option<&str> {
    node.list()
        .and_then(|items| items.first())
        .and_then(|head| head.symbol())
}

fn parse_number_unit(token: &str) -> Option<(f64, &str)> {
    let bytes = token.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    if i < len && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let mut digits = 0usize;
    while i < len && bytes[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < len && bytes[i] == b'.' {
        i += 1;
        while i < len && bytes[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if i < len && (bytes[i] == b'e' || bytes[i] == b'E') {
        let save = i;
        i += 1;
        if i < len && (bytes[i] == b'+' || bytes[i] == b'-') {
            i += 1;
        }
        let exp_start = i;
        while i < len && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == exp_start {
            i = save;
        }
    }
    let prefix = &token[..i];
    let suffix = &token[i..];
    prefix.parse::<f64>().ok().map(|v| (v, suffix))
}

fn unit_factor(unit: &str) -> Option<(f64, NumberUnit)> {
    match unit.to_ascii_lowercase().as_str() {
        "" => Some((1.0, NumberUnit::Unspecified)),
        "mm" => Some((1.0, NumberUnit::Length)),
        "cm" => Some((10.0, NumberUnit::Length)),
        "m" => Some((1000.0, NumberUnit::Length)),
        "um" => Some((0.001, NumberUnit::Length)),
        "in" => Some((25.4, NumberUnit::Length)),
        "ft" => Some((304.8, NumberUnit::Length)),
        "deg" => Some((1.0, NumberUnit::Angle)),
        "rad" => Some((180.0 / std::f64::consts::PI, NumberUnit::Angle)),
        _ => None,
    }
}

struct Reader {
    chars: Vec<char>,
    file: String,
    i: usize,
    line: usize,
    col: usize,
}

impl Reader {
    fn new(source: &str, file: &str) -> Self {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        Self {
            chars: source.chars().collect(),
            file: file.to_string(),
            i: 0,
            line: 1,
            col: 1,
        }
    }

    fn eof(&self) -> bool {
        self.i >= self.chars.len()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.i).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.i + offset).copied()
    }

    fn loc(&self) -> Loc {
        Loc::new(self.file.clone(), self.line, self.col)
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.chars.get(self.i).copied()?;
        self.i += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn skip(&mut self) {
        loop {
            let Some(ch) = self.peek() else { return };
            if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{c}' | ',') {
                self.advance();
                continue;
            }
            if ch == ';' {
                while let Some(c) = self.peek() {
                    if c == '\n' {
                        break;
                    }
                    self.advance();
                }
                continue;
            }
            if ch == '/' && self.peek_at(1) == Some('/') {
                while let Some(c) = self.peek() {
                    if c == '\n' {
                        break;
                    }
                    self.advance();
                }
                continue;
            }
            return;
        }
    }

    fn read_token(&mut self) -> String {
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            if matches!(
                ch,
                ' ' | '\t' | '\n' | '\r' | '\u{c}' | ',' | '(' | ')' | '[' | ']' | '"' | '\'' | ';'
            ) {
                break;
            }
            if ch == '/' && self.peek_at(1) == Some('/') {
                break;
            }
            out.push(ch);
            self.advance();
        }
        out
    }

    fn parse_expr(&mut self) -> Result<Node, LingError> {
        self.skip();
        let start = self.loc();
        let Some(ch) = self.peek() else {
            return Err(
                LingError::parse("PARSE_EOF", "表达式不完整：缺少一个值。", start)
                    .with_hint("在末尾补上数字、字符串或括号表达式。"),
            );
        };
        match ch {
            '(' => self.parse_list(),
            '[' => self.parse_vector(),
            ')' | ']' => Err(LingError::parse(
                "PARSE_UNEXPECTED",
                format!("意外的 '{ch}'：这里没有对应的左括号。"),
                start,
            )
            .with_hint("检查括号是否成对；向量以 '[' 开头、以 ']' 结尾。")),
            '"' | '\'' => self.parse_string(),
            ':' => self.parse_keyword(),
            '#' => self.parse_color(),
            _ => {
                let token = self.read_token();
                if token.is_empty() {
                    return Err(LingError::parse(
                        "PARSE_UNEXPECTED",
                        format!("无法解析字符 '{ch}'。"),
                        start,
                    ));
                }
                if token == "true" || token == "false" {
                    return Ok(Node {
                        kind: NodeKind::Bool(token == "true"),
                        loc: start,
                    });
                }
                if let Some((raw, unit)) = parse_number_unit(&token) {
                    let Some((factor, unit_kind)) = unit_factor(unit) else {
                        return Err(LingError::parse(
                            "PARSE_UNIT",
                            format!("未知单位 '{unit}'（出现在数字 '{token}' 中）。"),
                            start,
                        )
                        .with_hint(
                            "支持的长度单位：mm、cm、m、um、in、ft；角度单位：deg、rad。未写单位的数字会按上下文推断；默认仍是长度 mm、角度为度。",
                        ));
                    };
                    let value = raw * factor;
                    if !value.is_finite() {
                        return Err(LingError::parse(
                            "PARSE_NUMBER",
                            format!("数字 '{token}' 不是有限值。"),
                            start,
                        ));
                    }
                    return Ok(Node {
                        kind: NodeKind::Number(value, unit_kind),
                        loc: start,
                    });
                }
                Ok(Node {
                    kind: NodeKind::Symbol(token),
                    loc: start,
                })
            }
        }
    }

    fn parse_list(&mut self) -> Result<Node, LingError> {
        let start = self.loc();
        self.advance();
        let mut items = Vec::new();
        loop {
            self.skip();
            if self.eof() {
                return Err(
                    LingError::parse("PARSE_UNCLOSED", "列表没有闭合：缺少 ')'。", start)
                        .with_hint("检查括号是否成对；每个 '(' 都需要一个 ')'。"),
                );
            }
            if self.peek() == Some(')') {
                self.advance();
                return Ok(Node {
                    kind: NodeKind::List(items),
                    loc: start,
                });
            }
            items.push(self.parse_expr()?);
        }
    }

    fn parse_vector(&mut self) -> Result<Node, LingError> {
        let start = self.loc();
        self.advance();
        let mut items = Vec::new();
        loop {
            self.skip();
            if self.eof() {
                return Err(
                    LingError::parse("PARSE_UNCLOSED", "向量没有闭合：缺少 ']'。", start)
                        .with_hint("每个 '[' 都需要一个 ']'。"),
                );
            }
            match self.peek() {
                Some(']') => {
                    self.advance();
                    return Ok(Node {
                        kind: NodeKind::Vector(items),
                        loc: start,
                    });
                }
                Some(')') => {
                    return Err(LingError::parse(
                        "PARSE_MISMATCH",
                        "括号不匹配：向量里出现了 ')'。",
                        start,
                    )
                    .with_hint("应使用 ']' 结束向量。"));
                }
                _ => {
                    items.push(self.parse_expr()?);
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<Node, LingError> {
        let start = self.loc();
        let quote = self.advance().unwrap_or('"');
        let mut out = String::new();
        loop {
            let Some(ch) = self.advance() else {
                return Err(LingError::parse("PARSE_STRING", "字符串没有闭合。", start)
                    .with_hint("补上结尾的引号。"));
            };
            if ch == quote {
                break;
            }
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            let Some(esc) = self.advance() else {
                return Err(LingError::parse(
                    "PARSE_STRING",
                    "字符串转义不完整。",
                    start,
                ));
            };
            match esc {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                '0' => out.push('\0'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\'' => out.push('\''),
                'u' => {
                    let mut hex = String::new();
                    for _ in 0..4 {
                        if let Some(c) = self.peek() {
                            if c.is_ascii_hexdigit() {
                                hex.push(c);
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    if hex.len() == 4 {
                        if let Ok(n) = u32::from_str_radix(&hex, 16) {
                            if let Some(c) = char::from_u32(n) {
                                out.push(c);
                                continue;
                            }
                        }
                    }
                    out.push('u');
                }
                other => out.push(other),
            }
        }
        Ok(Node {
            kind: NodeKind::Str(out),
            loc: start,
        })
    }

    fn parse_keyword(&mut self) -> Result<Node, LingError> {
        let start = self.loc();
        self.advance();
        let name = self.read_token();
        if name.is_empty() {
            return Err(
                LingError::parse("PARSE_KEYWORD", "关键字 ':' 后面缺少名称。", start)
                    .with_hint("写法示例：:center、:r、:h。"),
            );
        }
        Ok(Node {
            kind: NodeKind::Keyword(name),
            loc: start,
        })
    }

    fn parse_color(&mut self) -> Result<Node, LingError> {
        let start = self.loc();
        let token = self.read_token();
        let valid = match token.strip_prefix('#') {
            Some(hex) => {
                (hex.len() == 3 || hex.len() == 6) && hex.chars().all(|c| c.is_ascii_hexdigit())
            }
            None => false,
        };
        if !valid {
            return Err(LingError::parse(
                "PARSE_COLOR",
                format!("颜色格式无效：'{token}'。"),
                start,
            )
            .with_hint("请使用 #RGB 或 #RRGGBB，例如 #4f7cff。"));
        }
        Ok(Node {
            kind: NodeKind::Str(token),
            loc: start,
        })
    }

    fn parse_program(&mut self) -> Result<Vec<Node>, LingError> {
        let mut forms = Vec::new();
        loop {
            self.skip();
            if self.eof() {
                break;
            }
            forms.push(self.parse_expr()?);
        }
        Ok(forms)
    }
}

pub fn parse(source: &str, file: &str) -> Result<Vec<Node>, LingError> {
    Reader::new(source, file).parse_program()
}
