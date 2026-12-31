use serde_json::{json, Value as JsonValue};

/// A source location. `file` uses `<inline>` for anonymous sources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loc {
    pub file: String,
    pub line: usize,
    pub col: usize,
}

impl Loc {
    pub fn new(file: impl Into<String>, line: usize, col: usize) -> Self {
        Self {
            file: file.into(),
            line,
            col,
        }
    }
}

/// Structured engine error. Every error has a stable machine code and an
/// optional repair hint, because the primary consumer is an LLM agent.
#[derive(Clone, Debug)]
pub struct LingError {
    pub code: String,
    pub message: String,
    pub hint: Option<String>,
    pub loc: Option<Loc>,
    pub phase: &'static str,
    pub details: Option<JsonValue>,
}

impl LingError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            hint: None,
            loc: None,
            phase: "eval",
            details: None,
        }
    }

    pub fn parse(code: impl Into<String>, message: impl Into<String>, loc: Loc) -> Self {
        Self::new(code, message).with_loc(loc).with_phase("parse")
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_loc(mut self, loc: Loc) -> Self {
        self.loc = Some(loc);
        self
    }

    pub fn with_phase(mut self, phase: &'static str) -> Self {
        self.phase = phase;
        self
    }

    pub fn with_details(mut self, details: JsonValue) -> Self {
        self.details = Some(details);
        self
    }

    pub fn attach_loc(mut self, loc: &Loc) -> Self {
        if self.loc.is_none() {
            self.loc = Some(loc.clone());
        }
        self
    }

    pub fn to_json(&self) -> JsonValue {
        let mut obj = json!({
            "code": self.code,
            "message": self.message,
            "phase": self.phase,
        });
        if let Some(hint) = &self.hint {
            obj["hint"] = json!(hint);
        }
        if let Some(loc) = &self.loc {
            obj["file"] = json!(loc.file);
            obj["line"] = json!(loc.line);
            obj["col"] = json!(loc.col);
        }
        if let Some(details) = &self.details {
            obj["details"] = details.clone();
        }
        obj
    }
}

impl std::fmt::Display for LingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)?;
        if let Some(loc) = &self.loc {
            write!(f, " ({}:{}:{})", loc.file, loc.line, loc.col)?;
        }
        if let Some(hint) = &self.hint {
            write!(f, "\n  提示：{hint}")?;
        }
        Ok(())
    }
}

impl std::error::Error for LingError {}

pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (m, n) = (a.len(), b.len());
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut cur = vec![0; n + 1];
    for i in 1..=m {
        cur[0] = i;
        for j in 1..=n {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[n]
}

/// Suggest a likely intended symbol when the edit distance is small.
pub fn suggest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let lower = name.to_lowercase();
    let mut best: Option<(usize, &str)> = None;
    let mut seen = std::collections::HashSet::new();
    for cand in candidates {
        if cand == name || !seen.insert(cand) {
            continue;
        }
        let cand_lower = cand.to_lowercase();
        let d = levenshtein(&lower, &cand_lower);
        let limit = 2usize.max(lower.chars().count().max(cand.chars().count()) / 3);
        if d <= limit {
            match best {
                Some((bd, _)) if bd <= d => {}
                _ => best = Some((d, cand)),
            }
        }
    }
    best.map(|(_, s)| s.to_string())
}

pub fn snippet_for(source: &str, line: usize) -> String {
    if line == 0 {
        return String::new();
    }
    let lines: Vec<&str> = source.lines().collect();
    if lines.is_empty() {
        return String::new();
    }
    let idx = (line - 1).min(lines.len() - 1);
    let from = idx.saturating_sub(1);
    let to = (idx + 1).min(lines.len() - 1);
    let width = (to + 1).to_string().len();
    let mut out = Vec::new();
    for i in from..=to {
        let marker = if i == idx { '>' } else { ' ' };
        out.push(format!(
            "{marker} {:>width$} | {}",
            i + 1,
            lines[i],
            width = width
        ));
    }
    out.join("\n")
}
