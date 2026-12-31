pub const DEFAULT_COLOR: &str = "#5b8def";
pub const DEFAULT_BACKGROUND: &str = "#f4f6fb";

const NAMED: &[(&str, &str)] = &[
    ("black", "#000000"),
    ("white", "#ffffff"),
    ("red", "#ef4444"),
    ("orange", "#f97316"),
    ("yellow", "#eab308"),
    ("lime", "#84cc16"),
    ("green", "#22c55e"),
    ("teal", "#14b8a6"),
    ("cyan", "#06b6d4"),
    ("blue", "#3b82f6"),
    ("indigo", "#6366f1"),
    ("purple", "#a855f7"),
    ("pink", "#ec4899"),
    ("rose", "#f43f5e"),
    ("brown", "#92400e"),
    ("gray", "#6b7280"),
    ("grey", "#6b7280"),
    ("silver", "#c0c0c0"),
    ("gold", "#d4af37"),
    ("navy", "#1e3a8a"),
    ("coral", "#ff7f50"),
    ("ivory", "#fffff0"),
];

pub fn color_names() -> Vec<&'static str> {
    NAMED.iter().map(|(n, _)| *n).collect()
}

pub fn normalize_color(input: &str) -> Option<String> {
    let s = input.trim().to_ascii_lowercase();
    if let Some((_, hex)) = NAMED.iter().find(|(name, _)| *name == s) {
        return Some((*hex).to_string());
    }
    let hex = s.strip_prefix('#')?;
    if hex.len() == 3 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut out = String::from("#");
        for c in hex.chars() {
            out.push(c);
            out.push(c);
        }
        return Some(out);
    }
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("#{hex}"));
    }
    None
}

pub fn hex_to_rgb(input: &str) -> [u8; 3] {
    let hex = normalize_color(input).unwrap_or_else(|| DEFAULT_COLOR.to_string());
    let r = u8::from_str_radix(&hex[1..3], 16).unwrap_or(0);
    let g = u8::from_str_radix(&hex[3..5], 16).unwrap_or(0);
    let b = u8::from_str_radix(&hex[5..7], 16).unwrap_or(0);
    [r, g, b]
}
