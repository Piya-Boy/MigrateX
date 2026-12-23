//! Takes transfers while the user allows it (`docs/adr/0007-lan-transfer-protocol.md`):
//! one at a time, from paired devices only. What arrived is handed to the caller's
//! `after`, which unpacks it, while no other transfer is taken; nothing is restored
//! without the user's approval.

use std::collections::HashMap;
use std::io;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rustls::ServerConfig;

use super::{Received, Session, TransferError, receive};
use crate::infrastructure::networking::presence::Slot;

/// How often the accept loop looks for a connection and for its stop.
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);

/// What a transfer that began came to: what arrived, and what the caller's `after`
/// made of it.
pub type Finished<T> = Result<(Received, T), TransferError>;

/// How many bytes the next transfer may write. Asked for each connection.
pub type Room = Arc<dyn Fn() -> u64 + Send + Sync>;

/// Run on each received stream before the next transfer is taken.
pub type After<T> = Arc<dyn Fn(&Received) -> T + Send + Sync>;

struct Shared {
    config: Mutex<Arc<ServerConfig>>,
    /// The cancel flag of each open session.
    sessions: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    /// Held by the one transfer under way.
    busy: Arc<AtomicBool>,
    stop: AtomicBool,
}

/// A lock whose holder cannot leave the value half changed.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Cuts every open connection. A sender resumes later from what arrived.
fn cut(shared: &Shared) {
    for cancel in lock(&shared.sessions).values() {
        cancel.store(true, Ordering::Relaxed);
    }
}

/// Takes transfers into its folder until dropped.
pub struct TransferListener<T> {
    shared: Arc<Shared>,
    accepting: Option<thread::JoinHandle<()>>,
    finished: Receiver<Finished<T>>,
}

impl<T: Send + 'static> TransferListener<T> {
    /// Serves `listener` with `config` (`secure_channel::server_config`: paired devices
    /// only). One transfer writes at most `room()` bytes into `folder`; unpacking it
    /// needs as much again, so `room` gives no more than half of what is free.
    pub fn start(
        listener: TcpListener,
        config: Arc<ServerConfig>,
        folder: PathBuf,
        room: Room,
        after: After<T>,
    ) -> io::Result<Self> {
        listener.set_nonblocking(true)?;
        let shared = Arc::new(Shared {
            config: Mutex::new(config),
            sessions: Mutex::new(HashMap::new()),
            busy: Arc::default(),
            stop: AtomicBool::new(false),
        });
        let (send, finished) = mpsc::channel();
        let serving = shared.clone();
        let accepting = thread::Builder::new()
            .name("transfer-listener".to_owned())
            .spawn(move || accept(&listener, &serving, &folder, &room, &after, &send))?;
        Ok(Self {
            shared,
            accepting: Some(accepting),
            finished,
        })
    }

    /// The next transfer that ended, well or not, after it was accepted.
    pub fn next_finished(&self) -> Option<Finished<T>> {
        self.finished.try_recv().ok()
    }

    /// Takes another list of paired devices without closing the port. Open connections
    /// are cut: one of them may be from a device that is no longer paired.
    pub fn set_config(&self, config: Arc<ServerConfig>) {
        *lock(&self.shared.config) = config;
        cut(&self.shared);
    }
}

fn accept<T: Send + 'static>(
    listener: &TcpListener,
    shared: &Arc<Shared>,
    folder: &std::path::Path,
    room: &Room,
    after: &After<T>,
    finished: &Sender<Finished<T>>,
) {
    let open = Arc::new(AtomicUsize::new(0));
    let mut number = 0u64;
    // Joined on the way out: a session still checking its file must not share it with
    // the sessions of a later listener.
    let mut threads: Vec<thread::JoinHandle<()>> = Vec::new();
    while !shared.stop.load(Ordering::Relaxed) {
        threads.retain(|thread| !thread.is_finished());
        let Ok((stream, _)) = listener.accept() else {
            // Nothing waiting, or a connection that died in the queue.
            thread::sleep(ACCEPT_PAUSE);
            continue;
        };
        let Some(slot) = Slot::take(&open) else {
            continue;
        };
        number += 1;
        let cancel: Arc<AtomicBool> = Arc::default();
        let config = {
            let mut sessions = lock(&shared.sessions);
            sessions.insert(number, cancel.clone());
            // Read while the list is held: `set_config` cuts whatever read the old one.
            lock(&shared.config).clone()
        };
        let (shared, folder, finished) = (shared.clone(), folder.to_owned(), finished.clone());
        let after = after.clone();
        let room = room.clone();
        let id = number;
        // A thread that cannot start drops the closure, and with it the slot.
        let spawned = thread::Builder::new()
            .name("transfer-session".to_owned())
            .spawn(move || {
                let _slot = slot;
                let mut session = Session {
                    busy: shared.busy.clone(),
                    cancel,
                    began: false,
                    ..Session::default()
                };
                let result = receive(stream, config, &folder, room(), &mut session);
                lock(&shared.sessions).remove(&id);
                // A refused or unpaired connection is the peer's to report.
                if session.began {
                    // The session, and so `busy`, is still held here.
                    let result = result.map(|received| {
                        let made = after(&received);
                        (received, made)
                    });
                    // Free before the caller hears of it: it may take another at once.
                    drop(session);
                    let _ = finished.send(result);
                }
            });
        threads.extend(spawned);
    }
    cut(shared);
    for thread in threads {
        let _ = thread.join();
    }
}

impl<T> Drop for TransferListener<T> {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

#[cfg(test)]
mod tests;
