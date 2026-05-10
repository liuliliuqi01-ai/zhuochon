use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How to pick the next available key from the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolStrategy {
    /// Exhaust the first key before moving on.
    FillFirst,
    /// Cycle through keys in order.
    RoundRobin,
    /// Pick a key at random (LCG, no extra deps).
    Random,
    /// Pick the key with the fewest uses.
    LeastUsed,
}

const COOLDOWN_429: Duration = Duration::from_secs(3_600);   // rate-limited: 1 h
const COOLDOWN_402: Duration = Duration::from_secs(86_400);  // quota depleted: 24 h

#[derive(Debug)]
struct KeyEntry {
    key: String,
    use_count: u64,
    cooldown_until: Option<Instant>,
}

impl KeyEntry {
    fn is_available(&self) -> bool {
        self.cooldown_until.map_or(true, |until| Instant::now() >= until)
    }
}

#[derive(Debug)]
struct PoolInner {
    keys: Vec<KeyEntry>,
    strategy: PoolStrategy,
    robin_index: usize,
    lcg_state: u64,
}

/// Thread-safe pool of API keys with automatic cooldown on 429/402 errors.
///
/// Clone is cheap — all clones share the same underlying state.
#[derive(Debug, Clone)]
pub struct CredentialPool {
    inner: Arc<Mutex<PoolInner>>,
}

impl CredentialPool {
    pub fn new(keys: Vec<String>, strategy: PoolStrategy) -> Self {
        assert!(!keys.is_empty(), "CredentialPool requires at least one key");
        let entries = keys
            .into_iter()
            .map(|key| KeyEntry {
                key,
                use_count: 0,
                cooldown_until: None,
            })
            .collect();
        Self {
            inner: Arc::new(Mutex::new(PoolInner {
                keys: entries,
                strategy,
                robin_index: 0,
                lcg_state: 6_364_136_223_846_793_005,
            })),
        }
    }

    /// Return the next available key, or `None` if all are on cooldown.
    pub fn acquire(&self) -> Option<String> {
        let mut pool = self.inner.lock().expect("credential pool lock poisoned");
        let available: Vec<usize> = (0..pool.keys.len())
            .filter(|&i| pool.keys[i].is_available())
            .collect();
        if available.is_empty() {
            return None;
        }
        let idx = match pool.strategy {
            PoolStrategy::FillFirst => available[0],
            PoolStrategy::RoundRobin => {
                let pos = available
                    .iter()
                    .position(|&i| i >= pool.robin_index)
                    .unwrap_or(0);
                let idx = available[pos];
                pool.robin_index = idx + 1;
                if pool.robin_index >= pool.keys.len() {
                    pool.robin_index = 0;
                }
                idx
            }
            PoolStrategy::Random => {
                // Knuth LCG — fast, no deps
                pool.lcg_state = pool
                    .lcg_state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                available[(pool.lcg_state >> 33) as usize % available.len()]
            }
            PoolStrategy::LeastUsed => *available
                .iter()
                .min_by_key(|&&i| pool.keys[i].use_count)
                .unwrap(),
        };
        pool.keys[idx].use_count += 1;
        Some(pool.keys[idx].key.clone())
    }

    /// Report an HTTP error for a key so it enters the appropriate cooldown.
    ///
    /// - 429 → 1-hour cooldown
    /// - 402 → 24-hour cooldown
    pub fn report_error(&self, key: &str, status: u16) {
        let cooldown = match status {
            429 => Some(COOLDOWN_429),
            402 => Some(COOLDOWN_402),
            _ => None,
        };
        if let Some(duration) = cooldown {
            let mut pool = self.inner.lock().expect("credential pool lock poisoned");
            if let Some(entry) = pool.keys.iter_mut().find(|e| e.key == key) {
                entry.cooldown_until = Some(Instant::now() + duration);
            }
        }
    }

    /// Number of keys not currently on cooldown.
    pub fn available_count(&self) -> usize {
        let pool = self.inner.lock().expect("credential pool lock poisoned");
        pool.keys.iter().filter(|e| e.is_available()).count()
    }

    /// Total number of keys in the pool.
    pub fn total_count(&self) -> usize {
        let pool = self.inner.lock().expect("credential pool lock poisoned");
        pool.keys.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{CredentialPool, PoolStrategy};

    #[test]
    fn round_robin_cycles() {
        let pool = CredentialPool::new(
            vec!["k1".to_string(), "k2".to_string(), "k3".to_string()],
            PoolStrategy::RoundRobin,
        );
        let a = pool.acquire().unwrap();
        let b = pool.acquire().unwrap();
        let c = pool.acquire().unwrap();
        let d = pool.acquire().unwrap();
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_eq!(a, d);
    }

    #[test]
    fn fill_first_stays_on_first_key() {
        let pool = CredentialPool::new(
            vec!["k1".to_string(), "k2".to_string()],
            PoolStrategy::FillFirst,
        );
        assert_eq!(pool.acquire().unwrap(), "k1");
        assert_eq!(pool.acquire().unwrap(), "k1");
    }

    #[test]
    fn report_error_429_blocks_key() {
        let pool = CredentialPool::new(
            vec!["k1".to_string(), "k2".to_string()],
            PoolStrategy::FillFirst,
        );
        pool.report_error("k1", 429);
        // k1 is on cooldown, FillFirst should fall through to k2
        assert_eq!(pool.acquire().unwrap(), "k2");
        assert_eq!(pool.available_count(), 1);
    }

    #[test]
    fn least_used_picks_lowest_count() {
        let pool = CredentialPool::new(
            vec!["k1".to_string(), "k2".to_string()],
            PoolStrategy::LeastUsed,
        );
        pool.acquire(); // k1: 1, k2: 0
        assert_eq!(pool.acquire().unwrap(), "k2"); // picks k2 (count 0)
    }
}
