//! Lightweight thread-safe TTL cache (used for badges, activity charts, etc.).

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct TtlCache<K, V> {
    ttl: Duration,
    inner: Arc<Mutex<HashMap<K, (V, Instant)>>>,
}

impl<K: Eq + Hash + Clone, V: Clone> TtlCache<K, V> {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        let mut map = self.inner.lock().ok()?;
        if let Some((val, expires_at)) = map.get(key) {
            if Instant::now() < *expires_at {
                return Some(val.clone());
            }
            map.remove(key);
        }
        None
    }

    pub fn insert(&self, key: K, value: V) {
        if let Ok(mut map) = self.inner.lock() {
            let now = Instant::now();
            if map.len() > 2048 {
                map.retain(|_, (_, exp)| now < *exp);
            }
            map.insert(key, (value, now + self.ttl));
        }
    }

    pub fn remove(&self, key: &K) {
        if let Ok(mut map) = self.inner.lock() {
            map.remove(key);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut map) = self.inner.lock() {
            map.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_and_expires() {
        let cache = TtlCache::new(Duration::from_millis(20));
        cache.insert("k".to_string(), 42);
        assert_eq!(cache.get(&"k".to_string()), Some(42));
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(cache.get(&"k".to_string()), None);
    }
}
