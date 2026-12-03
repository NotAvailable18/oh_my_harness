//! Флаг отмены хода. GUI жмёт «стоп» → оболочка поднимает флаг → цикл и чтение
//! SSE смотрят на него на каждом фрагменте, а не только между раундами.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug)]
pub struct StopFlag {
    stopped: AtomicBool,
}

impl Default for StopFlag {
    fn default() -> Self {
        Self {
            stopped: AtomicBool::new(false),
        }
    }
}

impl StopFlag {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// новый ход — новый флаг: старый «стоп» не переносится на следующий запрос
    pub fn reset(&self) {
        self.stopped.store(false, Ordering::Relaxed);
    }
}

pub type StopRef = Arc<StopFlag>;

pub fn stop_ref() -> StopRef {
    Arc::new(StopFlag::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_starts_clean_and_stays_stopped() {
        let s = stop_ref();
        assert!(!s.stopped());
        s.stop();
        assert!(s.stopped());
        // второй ход с тем же флагом должен быть чистым, иначе «стоп» липнет
        s.reset();
        assert!(!s.stopped());
    }

    #[test]
    fn flag_is_shared_between_shell_and_loop() {
        let s = stop_ref();
        let clone = s.clone();
        clone.stop();
        assert!(s.stopped(), "оболочка и цикл видят один и тот же флаг");
    }
}
