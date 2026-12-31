//! Keeps clicks from getting lost while the daemon is stopping.

use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use crate::app::Pending;

/// A click for the popup, with the time it arrived.
pub type Click = (Pending, Instant);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Clicks on their way from the pipe threads to the UI thread. Empty (`None`)
/// once the UI has stopped.
pub struct Inbox(Mutex<Option<VecDeque<Click>>>);

impl Inbox {
    pub fn new() -> Self {
        Self(Mutex::new(Some(VecDeque::new())))
    }

    /// Hand a click over, or get it back if the UI has stopped.
    pub fn push(&self, click: Click) -> Result<(), Box<Pending>> {
        match lock(&self.0).as_mut() {
            Some(queue) => {
                queue.push_back(click);
                Ok(())
            }
            None => Err(Box::new(click.0)),
        }
    }

    pub fn pop(&self) -> Option<Click> {
        lock(&self.0).as_mut()?.pop_front()
    }

    /// Accept nothing more and return what was never shown.
    pub fn close(&self) -> Vec<Click> {
        lock(&self.0).take().unwrap_or_default().into()
    }
}

/// Counts work that must finish before the process may exit.
#[derive(Default)]
pub struct Work {
    running: Mutex<usize>,
    done: Condvar,
}

/// Work is running for as long as this lives.
pub struct Busy(Arc<Work>);

impl Work {
    pub fn begin(self: &Arc<Self>) -> Busy {
        *lock(&self.running) += 1;
        Busy(self.clone())
    }

    /// Returns whether everything finished in time.
    pub fn wait(&self, timeout: Duration) -> bool {
        let (running, _) = self
            .done
            .wait_timeout_while(lock(&self.running), timeout, |n| *n > 0)
            .unwrap_or_else(PoisonError::into_inner);
        *running == 0
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        *lock(&self.0.running) -= 1;
        self.0.done.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(url: &str) -> Click {
        let pending = Pending {
            request: Default::default(),
            url: url.into(),
            cause: crate::app::Cause::Again,
            space: None,
        };
        (pending, Instant::now())
    }

    #[test]
    fn a_closed_inbox_returns_unshown_clicks_and_refuses_new_ones() {
        let inbox = Inbox::new();
        for url in ["a", "b", "c"] {
            inbox.push(click(url)).unwrap();
        }
        assert_eq!(inbox.pop().unwrap().0.url, "a");
        let left: Vec<_> = inbox.close().into_iter().map(|(p, _)| p.url).collect();
        assert_eq!(left, ["b", "c"]);
        assert_eq!(inbox.push(click("d")).unwrap_err().url, "d");
        assert!(inbox.pop().is_none() && inbox.close().is_empty());
    }

    #[test]
    fn waits_for_running_work_but_not_forever() {
        let work = Arc::new(Work::default());
        assert!(work.wait(Duration::ZERO));
        let busy = work.begin();
        assert!(!work.wait(Duration::from_millis(10)));
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            drop(busy);
        });
        assert!(work.wait(Duration::from_secs(10)));
        thread.join().unwrap();
    }
}
