//! Tracks authentication failures without logging out, erasing credentials, or
//! invalidating an unrelated, newer login when an old request finally finishes.
use crate::{host::HostError, source::SourceError};
use miaobb_native_core::infrastructure::bilibili::BilibiliError;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(crate) struct SessionHealth(AtomicU64);

impl SessionHealth {
    pub fn revision(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }
    pub fn replaced(&self) {
        let _ = self
            .0
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |rev| {
                Some((rev & !1).wrapping_add(2))
            });
    }
    pub fn observe(&self, revision: u64, error: &HostError) {
        if matches!(
            error,
            HostError::Source(SourceError::NotAuthenticated)
                | HostError::Source(SourceError::Bilibili(
                    BilibiliError::NotAuthenticated | BilibiliError::Api { code: -101, .. }
                ))
        ) {
            let _ = self.0.compare_exchange(
                revision,
                revision | 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }
    pub fn rejection(&self) -> Option<u64> {
        let rev = self.revision();
        (rev & 1 == 1).then_some(rev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_late_auth_error_cannot_reject_a_replacement_session() {
        let signal = SessionHealth::default();
        let initial = signal.revision();
        signal.observe(initial, &HostError::InvalidPayload);
        assert_eq!(signal.rejection(), None);
        let err = HostError::Source(SourceError::NotAuthenticated);
        signal.observe(initial, &err);
        let previous = signal.rejection().unwrap();
        signal.observe(previous, &err);
        assert_eq!(signal.rejection(), Some(previous));
        signal.replaced();
        signal.observe(initial, &err);
        signal.observe(previous, &err);
        assert_eq!(signal.rejection(), None);
        signal.observe(signal.revision(), &err);
        assert_ne!(signal.rejection().unwrap(), previous);
    }
}
