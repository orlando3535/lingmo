use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use serde_json::Value as JsonValue;

use crate::kernel::SolidShape;
use crate::model::{Mesh, PartRange};
use crate::value::ParamRecord;

pub struct ModelEntry {
    pub id: String,
    pub result: JsonValue,
    pub mesh: Mesh,
    pub params: Vec<ParamRecord>,
    pub solid: Option<SolidShape>,
    pub part_ranges: Vec<PartRange>,
}

struct Inner {
    entries: HashMap<String, Arc<ModelEntry>>,
    order: VecDeque<String>,
    max: usize,
}

pub struct Store {
    inner: Mutex<Inner>,
}

impl Store {
    pub fn new(max: usize) -> Self {
        Self {
            inner: Mutex::new(Inner {
                entries: HashMap::new(),
                order: VecDeque::new(),
                max: max.max(1),
            }),
        }
    }

    pub fn insert(&self, entry: ModelEntry) -> Arc<ModelEntry> {
        let id = entry.id.clone();
        let entry = Arc::new(entry);
        let mut inner = self.inner.lock().unwrap();
        if inner.entries.contains_key(&id) {
            inner.entries.insert(id.clone(), entry.clone());
            return entry;
        }
        inner.entries.insert(id.clone(), entry.clone());
        inner.order.push_back(id);
        while inner.order.len() > inner.max {
            if let Some(old) = inner.order.pop_front() {
                inner.entries.remove(&old);
            }
        }
        entry
    }

    pub fn get(&self, id: &str) -> Option<Arc<ModelEntry>> {
        let inner = self.inner.lock().unwrap();
        inner.entries.get(id).cloned()
    }
}
