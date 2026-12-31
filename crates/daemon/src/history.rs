//! Buffered history writing on a background thread that sleeps when idle.

use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex, PoisonError,
    },
    thread::JoinHandle,
    time::Duration,
};

use gatekeeper_core::{
    config::Config,
    history::{History, HistoryError},
    log, paths, spool,
    spool::Entry,
};

/// Clicks this close together share one transaction.
const BATCH_WINDOW: Duration = Duration::from_millis(400);
const BATCH_MAX: usize = 64;

enum Message {
    Add(Entry),
    Finish,
}

pub struct HistoryWriter {
    sender: Sender<Message>,
    limit: Arc<AtomicU32>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl HistoryWriter {
    /// `config` tells the spaces that older links were noted under.
    pub fn start(limit: u32, config: Option<Config>) -> Self {
        let (sender, receiver) = mpsc::channel();
        let limit = Arc::new(AtomicU32::new(limit));
        let shared = limit.clone();
        let thread = std::thread::Builder::new()
            .name("history".into())
            .spawn(move || run(&receiver, &shared, config))
            .map_err(|e| log::write(&format!("history is off: {e}")))
            .ok();
        Self {
            sender,
            limit,
            thread: Mutex::new(thread),
        }
    }

    pub fn add(&self, entry: Entry) {
        if self.sender.send(Message::Add(entry)).is_err() {
            log::write("history entry lost: writer is not running");
        }
    }

    pub fn set_limit(&self, limit: u32) {
        self.limit.store(limit, Ordering::Relaxed);
    }

    /// Flush and stop. Safe to call more than once.
    pub fn finish(&self) {
        // Fails only if the thread is already gone.
        let _ = self.sender.send(Message::Finish);
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if thread.is_some_and(|t| t.join().is_err()) {
            log::write("history writer crashed");
        }
    }
}

fn run(receiver: &Receiver<Message>, limit: &AtomicU32, config: Option<Config>) {
    // First, since older links may still wait there.
    import_spool(limit.load(Ordering::Relaxed));
    if let Some(config) = config {
        let result =
            History::open(&paths::history_db()).and_then(|mut h| h.note_spaces_by_id(&config));
        if let Err(e) = result {
            log::write(&format!("spaces in the history not updated yet: {e}"));
        }
    }
    while let Ok(Message::Add(first)) = receiver.recv() {
        let mut batch = vec![first];
        let mut open = true;
        while batch.len() < BATCH_MAX {
            match receiver.recv_timeout(BATCH_WINDOW) {
                Ok(Message::Add(e)) => batch.push(e),
                Err(RecvTimeoutError::Timeout) => break,
                Ok(Message::Finish) | Err(RecvTimeoutError::Disconnected) => {
                    open = false;
                    break;
                }
            }
        }
        // The shim may have routed a link itself while we were busy.
        import_spool(limit.load(Ordering::Relaxed));
        // Opened per batch: SQLite then holds no memory while idle.
        let result = History::open(&paths::history_db())
            .and_then(|mut h| h.append(&batch, limit.load(Ordering::Relaxed)));
        if let Err(e) = result {
            log::write(&format!("{} history entries lost: {e}", batch.len()));
        }
        if !open {
            break;
        }
    }
}

fn import_spool(limit: u32) {
    let result = spool::drain::<HistoryError>(&paths::spool_file(), |entries| {
        History::open(&paths::history_db())?.append(entries, limit)
    });
    if let Err(e) = result {
        log::write(&format!("spooled history not imported yet: {e}"));
    }
}
