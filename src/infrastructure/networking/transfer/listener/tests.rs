use super::super::tests::{Pair, accepted, contents, offer, pair, raw, sha, source};
use super::super::{DATA, OFFER, Refusal, send, write_control, write_frame};
use super::*;
use crate::infrastructure::networking::secure_channel::server_config;
use crate::infrastructure::security::device_identity::DeviceIdentity;
use std::net::{SocketAddr, TcpStream};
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
    let listener =
        TransferListener::start(socket, pair.server.clone(), folder.into(), u64::MAX, after)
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
    let second = send(address, pair.client.clone(), source(dir.path()), "Laptop");
    assert!(
        matches!(second, Err(TransferError::Refused(Refusal::Busy))),
        "{second:?}"
    );
    assert!(listener.next_finished().is_none(), "a refusal is not news");

    drop(open);
    assert!(next(&listener).is_err(), "the first one broke off");
    send(address, pair.client.clone(), source(dir.path()), "Laptop").expect("sent");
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
    assert!(send(address, pair.client.clone(), source(dir.path()), "Laptop").is_err());

    listener.set_config(pair.server.clone());
    send(address, pair.client.clone(), source(dir.path()), "Laptop").expect("paired again");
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

    send(address, pair.client.clone(), source(dir.path()), "Laptop").expect("sent");
    let second = send(address, pair.client.clone(), source(dir.path()), "Laptop");
    assert!(
        matches!(second, Err(TransferError::Refused(Refusal::Busy))),
        "{second:?}"
    );
    release.send(()).expect("released");
    let (_, length) = next(&listener).expect("received");
    assert_eq!(length, contents().len() as u64);
    drop(release);
    send(address, pair.client.clone(), source(dir.path()), "Laptop").expect("taken again");
}
