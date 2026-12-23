use super::super::tests::{Pair, accepted, contents, offer, pair, raw, sha, source};
use super::super::{
    ACCEPT, DATA, DONE, OFFER, RESULT, Refusal, read_frame, send, write_control, write_frame,
};
use super::*;
use crate::infrastructure::networking::secure_channel::server_config;
use crate::infrastructure::security::device_identity::DeviceIdentity;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

fn listening(pair: &Pair, folder: &std::path::Path) -> (TransferListener<()>, SocketAddr) {
    serving(pair, folder, Arc::new(|_: &Received| ()))
}

fn serving<T: Send + 'static>(
    pair: &Pair,
    folder: &std::path::Path,
    after: After<T>,
) -> (TransferListener<T>, SocketAddr) {
    let socket = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
    let address = socket.local_addr().expect("address");
    let listener = TransferListener::start(
        socket,
        pair.server.clone(),
        folder.into(),
        Arc::new(|| u64::MAX),
        after,
    )
    .expect("listener");
    (listener, address)
}

fn next<T: Send + 'static>(listener: &TransferListener<T>) -> Finished<T> {
    let started = Instant::now();
    loop {
        if let Some(finished) = listener.next_finished() {
            return finished;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "nothing ended");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A transfer begun by hand and left open after its first chunk.
fn half_sent(
    pair: &Pair,
    address: SocketAddr,
) -> rustls::StreamOwned<rustls::ClientConnection, TcpStream> {
    let mut tls = raw(pair, address);
    let size = contents().len() as u64;
    write_control(&mut tls, OFFER, offer(size, &sha()).body()).expect("offer");
    accepted(&mut tls);
    write_frame(&mut tls, DATA, &contents()[..10]).expect("data");
    tls
}

#[test]
fn one_transfer_at_a_time_and_the_next_one_after_it() {
    let dir = tempfile::tempdir().expect("dir");
    let into = tempfile::tempdir().expect("into");
    let pair = pair();
    let (listener, address) = listening(&pair, into.path());

    let open = half_sent(&pair, address);
    let second = send(
        address,
        pair.client.clone(),
        source(dir.path()),
        "Laptop",
        &Arc::default(),
        None,
    );
    assert!(
        matches!(second, Err(TransferError::Refused(Refusal::Busy))),
        "{second:?}"
    );
    assert!(listener.next_finished().is_none(), "a refusal is not news");

    drop(open);
    assert!(next(&listener).is_err(), "the first one broke off");
    send(
        address,
        pair.client.clone(),
        source(dir.path()),
        "Laptop",
        &Arc::default(),
        None,
    )
    .expect("sent");
    let (received, ()) = next(&listener).expect("received");
    assert_eq!(std::fs::read(received.path).expect("file"), contents());
}

#[test]
fn closing_cuts_the_transfer_and_frees_the_port() {
    let into = tempfile::tempdir().expect("into");
    let pair = pair();
    let (listener, address) = listening(&pair, into.path());
    let _open = half_sent(&pair, address);

    let started = Instant::now();
    drop(listener);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "did not wait out the idle limit"
    );
    TcpListener::bind(address).expect("the port is free");
}

#[test]
fn a_new_list_of_paired_devices_cuts_what_is_open_and_applies_at_once() {
    let dir = tempfile::tempdir().expect("dir");
    let into = tempfile::tempdir().expect("into");
    let pair = pair();
    let (listener, address) = listening(&pair, into.path());
    let _open = half_sent(&pair, address);

    // The sender is no longer paired: the same receiver, another list.
    let others = DeviceIdentity::generate("Other").expect("identity");
    listener.set_config(Arc::new(
        server_config(&pair.receiver, &[others.device_id().clone()]).expect("config"),
    ));
    let started = Instant::now();
    assert!(next(&listener).is_err(), "cut");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(
        send(
            address,
            pair.client.clone(),
            source(dir.path()),
            "Laptop",
            &Arc::default(),
            None
        )
        .is_err()
    );

    listener.set_config(pair.server.clone());
    send(
        address,
        pair.client.clone(),
        source(dir.path()),
        "Laptop",
        &Arc::default(),
        None,
    )
    .expect("paired again");
}

#[test]
fn no_other_transfer_is_taken_until_what_arrived_is_dealt_with() {
    let dir = tempfile::tempdir().expect("dir");
    let into = tempfile::tempdir().expect("into");
    let pair = pair();
    let (release, wait) = mpsc::channel::<()>();
    let wait = Mutex::new(wait);
    let after: After<u64> = Arc::new(move |received: &Received| {
        // The first one only: a closed channel no longer waits.
        let _ = lock(&wait).recv_timeout(Duration::from_secs(10));
        std::fs::metadata(&received.path)
            .expect("still there")
            .len()
    });
    let (listener, address) = serving(&pair, into.path(), after);

    send(
        address,
        pair.client.clone(),
        source(dir.path()),
        "Laptop",
        &Arc::default(),
        None,
    )
    .expect("sent");
    let second = send(
        address,
        pair.client.clone(),
        source(dir.path()),
        "Laptop",
        &Arc::default(),
        None,
    );
    assert!(
        matches!(second, Err(TransferError::Refused(Refusal::Busy))),
        "{second:?}"
    );
    release.send(()).expect("released");
    let (_, length) = next(&listener).expect("received");
    assert_eq!(length, contents().len() as u64);
    drop(release);
    send(
        address,
        pair.client.clone(),
        source(dir.path()),
        "Laptop",
        &Arc::default(),
        None,
    )
    .expect("taken again");
}

#[test]
fn room_is_asked_for_each_transfer() {
    let dir = tempfile::tempdir().expect("dir");
    let into = tempfile::tempdir().expect("into");
    let pair = pair();
    let free = Arc::new(AtomicUsize::new(0));
    let room = free.clone();
    let socket = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
    let address = socket.local_addr().expect("address");
    let listener = TransferListener::start(
        socket,
        pair.server.clone(),
        into.path().into(),
        Arc::new(move || room.load(Ordering::Relaxed) as u64),
        Arc::new(|_: &Received| ()),
    )
    .expect("listener");

    let sent = send_all(&pair, address, dir.path());
    assert!(
        matches!(sent, Err(TransferError::Refused(Refusal::TooLarge))),
        "{sent:?}"
    );
    free.store(2 * contents().len(), Ordering::Relaxed);
    send_all(&pair, address, dir.path()).expect("room now");
    next(&listener).expect("received");
}

/// Stops the sender partway through the data, once.
struct PauseAfter {
    inner: std::fs::File,
    pause: Arc<AtomicBool>,
    seeks: usize,
    reads: usize,
}

impl std::io::Read for PauseAfter {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // The second seek starts the data.
        if self.seeks == 2 {
            self.reads += 1;
            if self.reads == 3 {
                self.pause.store(true, Ordering::Relaxed);
            }
        }
        self.inner.read(buf)
    }
}

impl std::io::Seek for PauseAfter {
    fn seek(&mut self, to: std::io::SeekFrom) -> io::Result<u64> {
        self.seeks += 1;
        self.inner.seek(to)
    }
}

#[test]
fn a_paused_send_goes_on_from_what_arrived() {
    let dir = tempfile::tempdir().expect("dir");
    let into = tempfile::tempdir().expect("into");
    let pair = pair();
    let (listener, address) = listening(&pair, into.path());
    let pause: Arc<AtomicBool> = Arc::default();
    let paused = PauseAfter {
        inner: source(dir.path()),
        pause: pause.clone(),
        seeks: 0,
        reads: 0,
    };

    let sent = send(address, pair.client.clone(), paused, "Laptop", &pause, None);
    assert!(matches!(sent, Err(TransferError::Paused)), "{sent:?}");
    assert!(next(&listener).is_err(), "the receiver saw it break off");
    let part = into.path().join(format!("{}.part", sha()));
    let held = std::fs::metadata(&part).expect("kept").len();
    assert!(held > 0 && held < contents().len() as u64, "{held}");

    send_all(&pair, address, dir.path()).expect("resumed");
    let (received, ()) = next(&listener).expect("received");
    assert_eq!(std::fs::read(received.path).expect("file"), contents());
}

/// A pause that comes while the result is awaited does not end the wait, and does not
/// pass off a connection that broke as paused.
#[test]
fn a_pause_after_the_last_data_does_not_lose_the_result() {
    let sent = paused_at_done(true);
    assert!(sent.is_ok(), "{sent:?}");
    let sent = paused_at_done(false);
    assert!(matches!(sent, Err(TransferError::Io(_))), "{sent:?}");
}

/// Sends to a receiver that pauses the sender on reading `done`, then answers, or
/// drops the connection instead.
fn paused_at_done(answers: bool) -> Result<(), TransferError> {
    let dir = tempfile::tempdir().expect("dir");
    let pair = pair();
    let socket = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
    let address = socket.local_addr().expect("address");
    let pause: Arc<AtomicBool> = Arc::default();
    let (server, at_done) = (pair.server.clone(), pause.clone());
    // A receiver that is slow with its answer, and paused at while it is.
    let receiver = thread::spawn(move || {
        let (stream, _) = socket.accept().expect("accept");
        let connection = rustls::ServerConnection::new(server).expect("connection");
        let mut tls = rustls::StreamOwned::new(connection, stream);
        assert_eq!(read_frame(&mut tls).expect("offer").0, OFFER);
        write_control(&mut tls, ACCEPT, serde_json::json!({ "offset": 0 })).expect("accept");
        while read_frame(&mut tls).expect("frame").0 != DONE {}
        at_done.store(true, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(100));
        if !answers {
            return;
        }
        write_control(&mut tls, RESULT, serde_json::json!({ "ok": true })).expect("result");
        use std::io::Write;
        tls.flush().expect("flushed");
    });

    let sent = send(
        address,
        pair.client.clone(),
        source(dir.path()),
        "Laptop",
        &pause,
        None,
    );
    receiver.join().expect("receiver");
    sent
}

/// Sends the test's source, never pausing.
fn send_all(pair: &Pair, address: SocketAddr, dir: &std::path::Path) -> Result<(), TransferError> {
    send(
        address,
        pair.client.clone(),
        source(dir),
        "Laptop",
        &Arc::default(),
        None,
    )
}

/// Run by hand, in a release build:
/// `cargo test --release a_large_loopback_transfer -- --ignored --nocapture`
#[test]
#[ignore = "moves 1 GiB; for timing by hand"]
fn a_large_loopback_transfer() {
    const MIB: usize = 1024;
    let dir = tempfile::tempdir().expect("dir");
    let into = tempfile::tempdir().expect("into");
    let path = dir.path().join("large");
    {
        use std::io::Write;
        let block: Vec<u8> = (0..1024 * 1024).map(|i| (i % 251) as u8).collect();
        let mut file = std::fs::File::create(&path).expect("source");
        for _ in 0..MIB {
            file.write_all(&block).expect("write");
        }
    }
    let pair = pair();
    let (listener, address) = listening(&pair, into.path());
    let source = std::fs::File::open(&path).expect("source");
    let started = Instant::now();
    send(
        address,
        pair.client.clone(),
        source,
        "Large",
        &Arc::default(),
        None,
    )
    .expect("sent");
    let took = started.elapsed().as_secs_f64();
    println!("{MIB} MiB in {took:.1} s: {:.0} MiB/s", MIB as f64 / took);
    next(&listener).expect("received");
}
