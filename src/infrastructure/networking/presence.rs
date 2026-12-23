//! Is a paired device there (`SPEC.md` §5, roadmap item 4)? A probe runs the pinned,
//! mutual TLS 1.3 handshake of `secure_channel` and sends no application data, so there
//! is no protocol of its own: the responder accepts a paired device and closes.
//!
//! In TLS 1.3 a client finishes its handshake before the server has checked the client's
//! certificate. The responder therefore sends `close_notify` only after accepting it,
//! and a probe succeeds only on reading that: a peer that removed the pairing answers
//! with an alert.
//!
//! One probe or one answer is bounded by a single deadline, not a timeout per socket
//! operation, so a peer that sends a byte at a time cannot hold it open. The responder
//! serves at most [`MAX_CONNECTIONS`] at once and drops the rest. Its trusted list is
//! fixed when it starts: pairing or removing a device means starting it again.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, ServerConfig, ServerConnection, StreamOwned};

/// TCP port a paired device answers probes on; pairing has its own
/// (`pairing_session::PAIRING_PORT`), whose configuration accepts any certificate.
pub const PRESENCE_PORT: u16 = 47_822;

/// The longest one probe, or one answer, may take.
pub const PRESENCE_TIMEOUT: Duration = Duration::from_secs(3);

/// Connections one listener serves at once: the responder here, and pairing's.
pub const MAX_CONNECTIONS: usize = 8;

/// How often the responder's accept loop looks for a connection and for its stop.
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);

/// The name handed to rustls. The pinned verifier never reads it.
const PEER_NAME: &str = "migratex.presence";

/// A socket whose reads and writes all end by one deadline.
pub(super) struct Deadline {
    stream: TcpStream,
    until: Instant,
    /// Once set, each operation has this long instead.
    idle: Option<Duration>,
    /// Once set, the socket is polled and this flag ends it: Windows leaves a blocked
    /// read waiting through a `shutdown` from another thread.
    cancel: Option<Arc<AtomicBool>>,
}

/// The first and the longest pause of a polled socket with nothing to do.
const POLL_FIRST: Duration = Duration::from_millis(1);
const POLL_LAST: Duration = Duration::from_millis(20);
/// How long an operation yields before its first pause, once the session is relaxed.
/// In a transfer the other end is usually ready within this. Pausing at once held a
/// 1 GiB loopback transfer to 32 MiB/s: 15,314 pauses of 3.8 ms on average, each
/// twice as long as the last up to the longest.
const POLL_SPIN: Duration = Duration::from_millis(1);

impl Deadline {
    pub(super) fn new(stream: TcpStream, timeout: Duration) -> io::Result<Self> {
        // An accepted socket inherits the listener's non-blocking mode on Windows.
        stream.set_nonblocking(false)?;
        Ok(Self {
            stream,
            until: Instant::now() + timeout,
            idle: None,
            cancel: None,
        })
    }

    /// Ends the deadline: from here every read and write has `idle` of its own, for a
    /// session whose length the data decides.
    pub(super) fn relax(&mut self, idle: Duration) {
        self.idle = Some(idle);
    }

    /// From here `cancel`, once true, ends the session within [`POLL_LAST`].
    pub(super) fn cancel_on(&mut self, cancel: Arc<AtomicBool>) -> io::Result<()> {
        self.stream.set_nonblocking(true)?;
        self.cancel = Some(cancel);
        Ok(())
    }

    /// Runs `operation` on the polled socket until it can go on, within this
    /// operation's time.
    fn polled<T>(
        &mut self,
        mut operation: impl FnMut(&mut TcpStream) -> io::Result<T>,
    ) -> io::Result<T> {
        let until = Instant::now() + self.left()?;
        // Not before: until then the peer may be anyone, and one byte a millisecond
        // would keep this thread spinning.
        let spin = if self.idle.is_some() {
            POLL_SPIN
        } else {
            Duration::ZERO
        };
        let spin_until = Instant::now() + spin;
        let mut pause = POLL_FIRST;
        loop {
            let cancelled = self.cancel.as_ref();
            if cancelled.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            match operation(&mut self.stream) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                done => return done,
            }
            if Instant::now() >= until {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if Instant::now() < spin_until {
                thread::yield_now();
                continue;
            }
            thread::sleep(pause);
            pause = (pause * 2).min(POLL_LAST);
        }
    }

    /// The time left, or `TimedOut`.
    fn left(&self) -> io::Result<Duration> {
        if let Some(idle) = self.idle {
            return Ok(idle);
        }
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(io::ErrorKind::TimedOut.into())
        } else {
            Ok(left)
        }
    }
}

impl Read for Deadline {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_some() {
            return self.polled(|stream| stream.read(buf));
        }
        self.stream.set_read_timeout(Some(self.left()?))?;
        self.stream.read(buf)
    }
}

impl Write for Deadline {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel.is_some() {
            return self.polled(|stream| stream.write(buf));
        }
        self.stream.set_write_timeout(Some(self.left()?))?;
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

/// Connects to `peer` and succeeds only when it is the pinned device of `config`
/// (`secure_channel::client_config`) and it accepts this one.
pub fn probe(peer: SocketAddr, config: Arc<ClientConfig>, timeout: Duration) -> io::Result<()> {
    let started = Instant::now();
    let stream = TcpStream::connect_timeout(&peer, timeout)?;
    let socket = Deadline::new(stream, timeout.saturating_sub(started.elapsed()))?;
    let name = ServerName::try_from(PEER_NAME).map_err(io::Error::other)?;
    let connection = ClientConnection::new(config, name).map_err(io::Error::other)?;
    let mut tls = StreamOwned::new(connection, socket);
    // `Ok(0)` is the responder's `close_notify`; an alert or a bare close is an error.
    match tls.read(&mut [0])? {
        0 => Ok(()),
        _ => Err(io::Error::other("the peer sent data to a probe")),
    }
}

/// One accepted connection: handshake, and `close_notify` when the peer is paired.
fn answer(stream: TcpStream, config: Arc<ServerConfig>, timeout: Duration) -> io::Result<()> {
    let mut socket = Deadline::new(stream, timeout)?;
    let mut connection = ServerConnection::new(config).map_err(io::Error::other)?;
    while connection.is_handshaking() {
        connection.complete_io(&mut socket)?;
    }
    connection.send_close_notify();
    while connection.wants_write() {
        connection.write_tls(&mut socket)?;
    }
    socket.stream.shutdown(Shutdown::Write)
}

/// One connection of a listener's, given back when dropped, however it ends.
pub(super) struct Slot(Arc<AtomicUsize>);

impl Slot {
    /// `None` when [`MAX_CONNECTIONS`] are already served. Only the accept loop takes
    /// slots, so the count cannot rise between the check and the add.
    pub(super) fn take(open: &Arc<AtomicUsize>) -> Option<Self> {
        if open.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            return None;
        }
        open.fetch_add(1, Ordering::Relaxed);
        Some(Self(open.clone()))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Answers probes until dropped.
pub struct Responder {
    stop: Arc<AtomicBool>,
    accepting: Option<thread::JoinHandle<()>>,
}

impl Responder {
    /// Serves `listener` with `config` (`secure_channel::server_config`: only paired
    /// devices get an answer).
    pub fn start(
        listener: TcpListener,
        config: Arc<ServerConfig>,
        timeout: Duration,
    ) -> io::Result<Self> {
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let accepting = thread::Builder::new()
            .name("presence-responder".to_owned())
            .spawn(move || {
                let open = Arc::new(AtomicUsize::new(0));
                while !stopped.load(Ordering::Relaxed) {
                    let Ok((stream, _)) = listener.accept() else {
                        // Nothing waiting, or a connection that died in the queue.
                        thread::sleep(ACCEPT_PAUSE);
                        continue;
                    };
                    let Some(slot) = Slot::take(&open) else {
                        continue;
                    };
                    let config = config.clone();
                    // A thread that cannot start drops the closure, and with it the slot.
                    let _ = thread::Builder::new()
                        .name("presence-answer".to_owned())
                        .spawn(move || {
                            let _slot = slot;
                            // A refused or broken probe is the peer's to report.
                            let _ = answer(stream, config, timeout);
                        });
                }
            })?;
        Ok(Self {
            stop,
            accepting: Some(accepting),
        })
    }
}

impl Drop for Responder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::entities::device::DeviceId;
    use crate::infrastructure::networking::secure_channel::{client_config, server_config};
    use crate::infrastructure::security::device_identity::DeviceIdentity;

    const TIMEOUT: Duration = Duration::from_secs(5);

    /// A polled socket still has its time limit, per operation once relaxed.
    #[test]
    fn a_polled_socket_with_nothing_to_read_times_out() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let _peer = TcpStream::connect(listener.local_addr().expect("address")).expect("connect");
        let (stream, _) = listener.accept().expect("accept");
        let mut socket = Deadline::new(stream, TIMEOUT).expect("socket");
        socket.cancel_on(Arc::default()).expect("polled");
        socket.relax(Duration::from_millis(100));
        for _ in 0..2 {
            let started = Instant::now();
            let read = socket.read(&mut [0]);
            assert_eq!(read.map_err(|e| e.kind()), Err(io::ErrorKind::TimedOut));
            assert!(started.elapsed() >= Duration::from_millis(100));
            assert!(started.elapsed() < TIMEOUT);
        }
    }

    fn identity(name: &str) -> DeviceIdentity {
        DeviceIdentity::generate(name).expect("test identity")
    }

    /// A responder of `server` that trusts `trusted`, on a loopback port.
    fn responder(server: &DeviceIdentity, trusted: &[DeviceId]) -> (Responder, SocketAddr) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let address = listener.local_addr().expect("address");
        let config = server_config(server, trusted).expect("server config");
        let responder = Responder::start(listener, Arc::new(config), TIMEOUT).expect("responder");
        (responder, address)
    }

    fn probe_as(client: &DeviceIdentity, pinned: &DeviceId, address: SocketAddr) -> io::Result<()> {
        let config = client_config(client, pinned).expect("client config");
        probe(address, Arc::new(config), TIMEOUT)
    }

    #[test]
    fn a_paired_device_answers_again_and_again() {
        let (server, client) = (identity("Desktop"), identity("Laptop"));
        let (_responder, address) = responder(&server, &[client.device_id().clone()]);
        for _ in 0..3 {
            probe_as(&client, server.device_id(), address).expect("present");
        }
    }

    #[test]
    fn a_peer_that_removed_the_pairing_is_not_present() {
        let (server, client) = (identity("Desktop"), identity("Laptop"));
        let (_responder, address) = responder(&server, &[]);
        assert!(probe_as(&client, server.device_id(), address).is_err());
    }

    #[test]
    fn another_device_at_the_address_is_not_the_pinned_one() {
        let (server, client, expected) = (
            identity("Desktop"),
            identity("Laptop"),
            identity("Expected"),
        );
        let (_responder, address) = responder(&server, &[client.device_id().clone()]);
        assert!(probe_as(&client, expected.device_id(), address).is_err());
    }

    #[test]
    fn nothing_listening_is_not_present() {
        let (client, server) = (identity("Laptop"), identity("Desktop"));
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let address = listener.local_addr().expect("address");
        drop(listener);
        assert!(probe_as(&client, server.device_id(), address).is_err());
    }

    /// A peer that accepts and then says nothing, or dribbles, ends at the deadline.
    #[test]
    fn a_silent_or_dribbling_peer_times_out() {
        let (client, server) = (identity("Laptop"), identity("Desktop"));
        for dribble in [false, true] {
            let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
            let address = listener.local_addr().expect("address");
            let peer = thread::spawn(move || {
                let (mut stream, _) = listener.accept().expect("accept");
                // The start of a TLS record that never completes.
                let record = [0x16, 0x03, 0x03, 0x40, 0x00];
                for byte in record.iter().chain([0u8; 40].iter()) {
                    if dribble && stream.write_all(&[*byte]).is_err() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            });
            let config = client_config(&client, server.device_id()).expect("config");
            let started = Instant::now();
            assert!(probe(address, Arc::new(config), Duration::from_millis(400)).is_err());
            assert!(
                started.elapsed() < Duration::from_millis(1_500),
                "{dribble}"
            );
            peer.join().expect("peer");
        }
    }

    #[test]
    fn a_dropped_responder_stops_answering() {
        let (server, client) = (identity("Desktop"), identity("Laptop"));
        let (responder, address) = responder(&server, &[client.device_id().clone()]);
        drop(responder);
        assert!(probe_as(&client, server.device_id(), address).is_err());
    }

    #[test]
    fn finished_answers_give_their_connections_back() {
        let (server, client) = (identity("Desktop"), identity("Laptop"));
        let (_responder, address) = responder(&server, &[client.device_id().clone()]);
        for n in 0..MAX_CONNECTIONS + 2 {
            probe_as(&client, server.device_id(), address).unwrap_or_else(|e| panic!("{n}: {e}"));
        }
    }

    /// Silent connections fill the responder; its own deadline frees them.
    #[test]
    fn the_cap_refuses_and_the_deadline_frees() {
        let (server, client) = (identity("Desktop"), identity("Laptop"));
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let address = listener.local_addr().expect("address");
        let config = server_config(&server, &[client.device_id().clone()]).expect("server config");
        let held = Duration::from_secs(2);
        let _responder = Responder::start(listener, Arc::new(config), held).expect("responder");
        let silent: Vec<TcpStream> = (0..MAX_CONNECTIONS)
            .map(|_| TcpStream::connect(address).expect("connect"))
            .collect();
        // Connections are accepted in the order they were made, so this one comes last.
        assert!(probe_as(&client, server.device_id(), address).is_err());
        thread::sleep(held + Duration::from_millis(500));
        probe_as(&client, server.device_id(), address).expect("freed");
        drop(silent);
    }
}
