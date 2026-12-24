// Bounded LRU-like byte buffer cache for decrypted episodes.

use super::{MAX_BUFFER_ITEMS, MAX_BUFFER_TOTAL_BYTES};
use std::collections::{HashMap, VecDeque};
use std::time::Instant;
use std::sync::Arc;

pub(super) struct CachedValue<T> {
    pub(super) data: T,
    pub(super) expires_at: Instant,
}

pub(super) struct BufferCache {
    order: VecDeque<String>,
    items: HashMap<String, Arc<Vec<u8>>>,
    total_bytes: usize,
}

impl BufferCache {
    pub(super) fn new() -> Self {
        Self {
            order: VecDeque::new(),
            items: HashMap::new(),
            total_bytes: 0,
        }
    }

    pub(super) fn get(&mut self, key: &str) -> Option<Arc<Vec<u8>>> {
        let hit = self.items.get(key)?.clone();
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
            self.order.push_back(key.to_string());
        }
        Some(hit)
    }

    pub(super) fn put(&mut self, key: String, buf: Arc<Vec<u8>>) {
        let sz = buf.len();
        if sz > MAX_BUFFER_TOTAL_BYTES {
            return;
        }
        if let Some(old) = self.items.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.len());
            if let Some(pos) = self.order.iter().position(|k| k == &key) {
                self.order.remove(pos);
            }
        }
        while self.items.len() >= MAX_BUFFER_ITEMS
            || self.total_bytes.saturating_add(sz) > MAX_BUFFER_TOTAL_BYTES
        {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(removed) = self.items.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.len());
            }
        }
        self.total_bytes += sz;
        self.order.push_back(key.clone());
        self.items.insert(key, buf);
    }
}

