use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use sha2::{Digest, Sha256};

use crate::error::LingError;
use crate::parser::{parse, Node};

pub const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;
const MAX_USED_FILES: usize = 64;

/// Locate the directory that holds `lib/` and `web/`.
/// Checks LINGMO_HOME, the executable and its ancestors, the current directory,
/// and finally the compile-time package directory.
pub fn find_package_root() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(home) = std::env::var("LINGMO_HOME") {
        candidates.push(PathBuf::from(home));
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut current = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..6 {
            let Some(path) = current else { break };
            candidates.push(path.clone());
            current = path.parent().map(|p| p.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    for candidate in candidates {
        if candidate.join("lib").is_dir() || candidate.join("web").is_dir() {
            return candidate;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub struct LoadedFile {
    pub file: PathBuf,
    pub forms: Vec<Node>,
    pub source: String,
    pub hash: String,
}

pub struct Loader {
    pub package_root: PathBuf,
    pub base_dir: PathBuf,
    root_file: PathBuf,
    cache: HashMap<PathBuf, Rc<LoadedFile>>,
    used: BTreeMap<PathBuf, String>,
    read_roots: Vec<PathBuf>,
}

pub fn hash_text(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())
}

impl Loader {
    pub fn new(package_root: PathBuf, base_dir: PathBuf, root_file: PathBuf) -> Self {
        let mut read_roots = vec![package_root.clone(), base_dir.clone()];
        if root_file != Path::new("<inline>") {
            if let Some(dir) = root_file.parent() {
                read_roots.push(dir.to_path_buf());
            }
        }
        let read_roots = read_roots
            .into_iter()
            .map(|p| fs::canonicalize(&p).unwrap_or(p))
            .collect::<Vec<_>>();
        Self {
            package_root,
            base_dir,
            root_file,
            cache: HashMap::new(),
            used: BTreeMap::new(),
            read_roots,
        }
    }

    fn resolve_candidates(&self, spec: &str, from_file: Option<&Path>) -> Vec<PathBuf> {
        let from_dir = from_file
            .filter(|p| *p != Path::new("<inline>"))
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| self.base_dir.clone());
        let has_ling_ext = spec.ends_with(".ling");
        let bare = !spec.contains('/') && !spec.contains('\\') && !has_ling_ext;
        let mut out: Vec<PathBuf> = Vec::new();
        let mut push_unique = |candidate: PathBuf| {
            if !out.contains(&candidate) {
                out.push(candidate);
            }
        };
        if Path::new(spec).is_absolute() {
            push_unique(PathBuf::from(spec));
            return out;
        }
        if bare {
            push_unique(self.package_root.join("lib").join(format!("{spec}.ling")));
            push_unique(self.package_root.join("lib").join(spec));
        }
        push_unique(from_dir.join(spec));
        if !has_ling_ext {
            push_unique(from_dir.join(format!("{spec}.ling")));
        }
        push_unique(self.package_root.join(spec));
        if !has_ling_ext {
            push_unique(self.package_root.join(format!("{spec}.ling")));
        }
        out
    }

    fn read_checked(&self, path: &Path) -> Result<Option<String>, LingError> {
        let canonical = match fs::canonicalize(path) {
            Ok(p) => p,
            Err(_) => return Ok(None),
        };
        if !self
            .read_roots
            .iter()
            .any(|root| canonical.starts_with(root))
        {
            return Err(LingError::new(
                "LOAD_FORBIDDEN",
                format!("拒绝读取 {}：路径不在允许的库目录内。", canonical.display()),
            )
            .with_hint("把库文件放到模型目录或 LingMo 的 lib/ 目录下。"));
        }
        let metadata = match fs::metadata(&canonical) {
            Ok(m) => m,
            Err(_) => return Ok(None),
        };
        if !metadata.is_file() {
            return Ok(None);
        }
        if metadata.len() as usize > MAX_SOURCE_BYTES {
            return Err(LingError::new(
                "LOAD_TOO_LARGE",
                format!("库文件过大（{} 字节）：{}", metadata.len(), path.display()),
            )
            .with_hint("单个模型/库文件应小于 2 MB。"));
        }
        match fs::read_to_string(&canonical) {
            Ok(source) => Ok(Some(source)),
            Err(err) => Err(LingError::new(
                "LOAD_ERROR",
                format!("无法以 UTF-8 读取 {}：{err}", canonical.display()),
            )),
        }
    }

    pub fn load(
        &mut self,
        spec: &str,
        from_file: Option<&Path>,
    ) -> Result<Rc<LoadedFile>, LingError> {
        let candidates = self.resolve_candidates(spec, from_file);
        let mut found: Option<PathBuf> = None;
        let mut source: Option<String> = None;
        for candidate in &candidates {
            if let Some(text) = self.read_checked(candidate)? {
                found = Some(fs::canonicalize(candidate).unwrap_or_else(|_| candidate.clone()));
                source = Some(text);
                break;
            }
        }
        let Some(found) = found else {
            return Err(
                LingError::new("LOAD_ERROR", format!("找不到被 use 的文件 '{spec}'。")).with_hint(
                    format!(
                        "已尝试：{}。标准库可直接写 (use \"std\")。",
                        candidates
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect::<Vec<_>>()
                            .join("、")
                    ),
                ),
            );
        };
        let source = source.unwrap_or_default();
        if self.cache.contains_key(&found) {
            let entry = self.cache.get(&found).unwrap().clone();
            self.used.insert(found, entry.hash.clone());
            return Ok(entry);
        }
        if self.used.len() >= MAX_USED_FILES {
            return Err(LingError::new(
                "LOAD_TOO_MANY",
                format!("被 use 的文件超过 {MAX_USED_FILES} 个。"),
            )
            .with_hint("合并或减少库依赖。"));
        }
        let forms = parse(&source, &found.to_string_lossy())?;
        let hash = hash_text(&source);
        let entry = Rc::new(LoadedFile {
            file: found.clone(),
            forms,
            source,
            hash,
        });
        self.used.insert(found.clone(), entry.hash.clone());
        self.cache.insert(found, entry.clone());
        Ok(entry)
    }

    pub fn used_files(&self) -> Vec<(PathBuf, String)> {
        self.used
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    pub fn source_of(&self, file: &Path) -> Option<&str> {
        self.cache.get(file).map(|f| f.source.as_str())
    }

    #[allow(dead_code)]
    pub fn root_file(&self) -> &Path {
        &self.root_file
    }
}
