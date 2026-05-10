use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};

/// Default max iterations shared across all agents in a session.
pub const DEFAULT_BUDGET: u32 = 90;

/// A shared iteration budget that can be passed to child agents.
///
/// All clones produced by [`child`](Self::child) share the same atomic counter,
/// so sub-agents cannot exceed the global cap even when nested.
///
/// ```
/// # use runtime::budget::IterationBudget;
/// let budget = IterationBudget::new(10);
/// let child_budget = budget.child();          // shares counter
/// assert!(budget.try_consume());              // 9 remaining
/// assert_eq!(child_budget.remaining(), 9);   // child sees same count
/// ```
#[derive(Clone, Debug)]
pub struct IterationBudget {
    used: Arc<AtomicU32>,
    limit: u32,
}

impl IterationBudget {
    pub fn new(limit: u32) -> Self {
        Self {
            used: Arc::new(AtomicU32::new(0)),
            limit,
        }
    }

    /// Create a child budget that shares this counter and limit.
    /// Use this when spawning a sub-agent so all agents count against one cap.
    pub fn child(&self) -> Self {
        Self {
            used: Arc::clone(&self.used),
            limit: self.limit,
        }
    }

    /// Consume one slot. Returns `true` if a slot was available, `false` if exhausted.
    pub fn try_consume(&self) -> bool {
        // Optimistically increment; roll back if we overshot.
        let prev = self.used.fetch_add(1, Ordering::Relaxed);
        if prev >= self.limit {
            self.used.fetch_sub(1, Ordering::Relaxed);
            false
        } else {
            true
        }
    }

    pub fn remaining(&self) -> u32 {
        self.limit
            .saturating_sub(self.used.load(Ordering::Relaxed))
    }

    pub fn used(&self) -> u32 {
        self.used.load(Ordering::Relaxed)
    }

    pub fn limit(&self) -> u32 {
        self.limit
    }
}

impl Default for IterationBudget {
    fn default() -> Self {
        Self::new(DEFAULT_BUDGET)
    }
}

#[cfg(test)]
mod tests {
    use super::IterationBudget;

    #[test]
    fn exhausts_at_limit() {
        let b = IterationBudget::new(3);
        assert!(b.try_consume());
        assert!(b.try_consume());
        assert!(b.try_consume());
        assert!(!b.try_consume());
        assert_eq!(b.remaining(), 0);
    }

    #[test]
    fn child_shares_counter() {
        let parent = IterationBudget::new(2);
        let child = parent.child();
        assert!(parent.try_consume());
        assert_eq!(child.remaining(), 1);
        assert!(child.try_consume());
        assert!(!parent.try_consume());
    }
}
