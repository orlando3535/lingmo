use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use crate::value::Value;

pub type EnvRef = Rc<RefCell<Env>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvKind {
    Root,
    Part,
    Component,
    Block,
}

pub struct Env {
    pub vars: HashMap<String, Value>,
    pub parent: Option<EnvRef>,
    pub kind: EnvKind,
    pub file: Option<PathBuf>,
}

pub fn new_env(parent: Option<EnvRef>, kind: EnvKind, file: Option<PathBuf>) -> EnvRef {
    Rc::new(RefCell::new(Env {
        vars: HashMap::new(),
        parent,
        kind,
        file,
    }))
}

pub fn env_define(env: &EnvRef, name: impl Into<String>, value: Value) {
    env.borrow_mut().vars.insert(name.into(), value);
}

pub fn env_lookup(env: &EnvRef, name: &str) -> Option<Value> {
    let mut cursor = Some(env.clone());
    while let Some(current) = cursor {
        let borrowed = current.borrow();
        if let Some(value) = borrowed.vars.get(name) {
            return Some(value.clone());
        }
        cursor = borrowed.parent.clone();
    }
    None
}

pub fn env_names(env: &EnvRef) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor = Some(env.clone());
    while let Some(current) = cursor {
        let borrowed = current.borrow();
        for name in borrowed.vars.keys() {
            if seen.insert(name.clone()) {
                out.push(name.clone());
            }
        }
        cursor = borrowed.parent.clone();
    }
    out
}

pub fn env_info(env: &EnvRef) -> (EnvKind, Option<PathBuf>) {
    let borrowed = env.borrow();
    (borrowed.kind, borrowed.file.clone())
}
