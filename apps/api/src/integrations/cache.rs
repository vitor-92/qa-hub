//! A small in-process cache with a time to live and a size bound, used for
//! the status of Jira issues shown on case and execution pages.

use std::{
    collections::HashMap,
    hash::Hash,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct TtlCache<K, V> {
    entries: Mutex<HashMap<K, (Instant, V)>>,
    ttl: Duration,
    capacity: usize,
}

impl<K: Eq + Hash + Clone, V: Clone> TtlCache<K, V> {
    #[must_use]
    pub fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl,
            capacity: capacity.max(1),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<K, (Instant, V)>> {
        // A panic while holding the lock leaves a map that is still valid.
        self.entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The value, unless it is missing or older than the TTL.
    pub fn get(&self, key: &K) -> Option<V> {
        self.get_at(key, Instant::now())
    }

    fn get_at(&self, key: &K, now: Instant) -> Option<V> {
        let entries = self.lock();
        entries
            .get(key)
            .filter(|(stored, _)| now.saturating_duration_since(*stored) < self.ttl)
            .map(|(_, value)| value.clone())
    }

    pub fn insert(&self, key: K, value: V) {
        self.insert_at(key, value, Instant::now());
    }

    fn insert_at(&self, key: K, value: V, now: Instant) {
        let mut entries = self.lock();
        if entries.len() >= self.capacity && !entries.contains_key(&key) {
            entries.retain(|_, (stored, _)| now.saturating_duration_since(*stored) < self.ttl);
            // Still full: drop the oldest entry.
            if entries.len() >= self.capacity
                && let Some(oldest) = entries
                    .iter()
                    .min_by_key(|(_, (stored, _))| *stored)
                    .map(|(key, _)| key.clone())
            {
                entries.remove(&oldest);
            }
        }
        entries.insert(key, (now, value));
    }

    /// Drops every entry the predicate selects, e.g. one workspace's.
    pub fn remove_where(&self, predicate: impl Fn(&K) -> bool) {
        self.lock().retain(|key, _| !predicate(key));
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_expire_after_the_ttl() {
        let cache = TtlCache::new(Duration::from_secs(60), 10);
        let start = Instant::now();
        cache.insert_at("PAY-1", 1, start);
        assert_eq!(
            cache.get_at(&"PAY-1", start + Duration::from_secs(59)),
            Some(1)
        );
        assert_eq!(
            cache.get_at(&"PAY-1", start + Duration::from_secs(60)),
            None
        );
    }

    #[test]
    fn stays_within_its_capacity() {
        let cache = TtlCache::new(Duration::from_secs(60), 2);
        let start = Instant::now();
        cache.insert_at("a", 1, start);
        cache.insert_at("b", 2, start + Duration::from_secs(1));
        cache.insert_at("c", 3, start + Duration::from_secs(2));
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get_at(&"a", start + Duration::from_secs(2)), None);
        assert_eq!(cache.get_at(&"c", start + Duration::from_secs(2)), Some(3));
    }

    #[test]
    fn removes_selected_entries() {
        let cache = TtlCache::new(Duration::from_secs(60), 10);
        cache.insert(("w1", "PAY-1"), 1);
        cache.insert(("w2", "PAY-1"), 2);
        cache.remove_where(|(workspace, _)| *workspace == "w1");
        assert_eq!(cache.get(&("w1", "PAY-1")), None);
        assert_eq!(cache.get(&("w2", "PAY-1")), Some(2));
    }
}
