//! Snapshot-based undo/redo history mirrored from `src/lib/canvas/history.ts`.

pub struct SnapshotHistory<T> {
    past: Vec<T>,
    future: Vec<T>,
    present: T,
    saved_key: Option<String>,
    key_of: Box<dyn Fn(&T) -> String>,
    limit: usize,
    merge_window_ms: f64,
    now: Box<dyn Fn() -> f64>,
    last_coalesce_key: Option<String>,
    last_checkpoint_at: f64,
}

impl<T> SnapshotHistory<T> {
    pub fn new(
        initial: T,
        key_of: impl Fn(&T) -> String + 'static,
        limit: usize,
        merge_window_ms: f64,
        now: impl Fn() -> f64 + 'static,
    ) -> Self {
        let saved_key = Some(key_of(&initial));
        Self {
            past: Vec::new(),
            future: Vec::new(),
            present: initial,
            saved_key,
            key_of: Box::new(key_of),
            limit,
            merge_window_ms,
            now: Box::new(now),
            last_coalesce_key: None,
            last_checkpoint_at: 0.0,
        }
    }

    pub fn reset(&mut self, initial: T, saved: bool) {
        self.past.clear();
        self.future.clear();
        self.present = initial;
        self.last_coalesce_key = None;
        self.last_checkpoint_at = 0.0;
        if saved {
            self.saved_key = Some((self.key_of)(&self.present));
        }
    }

    pub fn mark_saved(&mut self) {
        self.saved_key = Some((self.key_of)(&self.present));
    }

    pub fn current(&self) -> &T {
        &self.present
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.saved_key.as_deref() != Some((self.key_of)(&self.present).as_str())
    }

    pub fn checkpoint(&mut self, next: T, coalesce_key: Option<&str>) -> bool {
        if (self.key_of)(&next) == (self.key_of)(&self.present) {
            return false;
        }
        let coalesce_key = coalesce_key
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_string);
        let now = (self.now)();
        let merge = coalesce_key.is_some()
            && coalesce_key == self.last_coalesce_key
            && now - self.last_checkpoint_at <= self.merge_window_ms
            && !self.past.is_empty();
        if !merge {
            self.past.push(std::mem::replace(&mut self.present, next));
            if self.past.len() > self.limit {
                self.past.remove(0);
            }
        } else {
            self.present = next;
        }
        self.future.clear();
        self.last_coalesce_key = coalesce_key;
        self.last_checkpoint_at = now;
        true
    }

    pub fn undo(&mut self) -> Option<&T> {
        if !self.can_undo() {
            return None;
        }
        let previous = self.past.pop()?;
        self.future
            .push(std::mem::replace(&mut self.present, previous));
        self.last_coalesce_key = None;
        self.last_checkpoint_at = 0.0;
        Some(&self.present)
    }

    pub fn redo(&mut self) -> Option<&T> {
        if !self.can_redo() {
            return None;
        }
        let next = self.future.pop()?;
        self.past.push(std::mem::replace(&mut self.present, next));
        self.last_coalesce_key = None;
        self.last_checkpoint_at = 0.0;
        Some(&self.present)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn undo_redo_and_dirty_tracking() {
        let clock = Rc::new(Cell::new(0.0));
        let clock_for_history = clock.clone();
        let mut history = SnapshotHistory::new(
            "a".to_string(),
            |value| value.clone(),
            100,
            1200.0,
            move || clock_for_history.get(),
        );
        assert!(!history.is_dirty());
        assert!(history.checkpoint("b".into(), None));
        assert!(history.is_dirty());
        assert_eq!(history.undo(), Some(&"a".to_string()));
        assert!(!history.is_dirty());
        assert_eq!(history.redo(), Some(&"b".to_string()));
        assert!(history.is_dirty());
        history.mark_saved();
        assert!(!history.is_dirty());
    }

    #[test]
    fn coalesces_within_window_and_respects_limit() {
        let clock = Rc::new(Cell::new(0.0));
        let clock_for_history = clock.clone();
        let mut history = SnapshotHistory::new(
            0,
            |value| value.to_string(),
            2,
            1000.0,
            move || clock_for_history.get(),
        );
        assert!(history.checkpoint(1, Some("typing")));
        clock.set(500.0);
        assert!(history.checkpoint(2, Some("typing")));
        assert_eq!(history.undo(), Some(&0));
        assert_eq!(history.redo(), Some(&2));
        clock.set(5000.0);
        assert!(history.checkpoint(3, Some("typing")));
        assert!(history.checkpoint(4, Some("typing")));
        assert!(history.checkpoint(5, Some("typing")));
        // 3, 4, 5 coalesce into a single undo step back to 2.
        assert_eq!(history.undo(), Some(&2));
        assert_eq!(history.undo(), Some(&0));
        assert_eq!(history.undo(), None);
    }
}
