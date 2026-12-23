//! Moving one byte stream to a paired device over the pinned channel (roadmap item 11,
//! `docs/adr/0007-lan-transfer-protocol.md`).
//!
//! The receiver trusts nothing it is told: frame lengths are bounded before they are
//! read, control frames are parsed strictly, the file is named from the validated digest
//! and kept only when its bytes match it.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpStream};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, ServerConfig, ServerConnection, StreamOwned};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

pub mod listener;

use super::pairing_session::readable;
use super::presence::Deadline;
use crate::domain::entities::package_manifest::EntryPath;

/// The handshake and the offer, together, and each step of the answer.
pub const OFFER_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one read or write of the transfer may stall.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

const VERSION: u64 = 1;
const MAX_DATA: usize = 1024 * 1024;
const MAX_CONTROL: usize = 4096;
const CHUNK: usize = 64 * 1024;
/// A cautious rate for the receiver to flush and hash the whole stream before it answers.
const CHECK_BYTES_PER_SECOND: u64 = 20 * 1024 * 1024;
const MAX_NAME: usize = 100;
/// How far a capped send may run ahead after a slow moment, to make up for sleeps that
/// overshoot.
const PACE_SLACK: Duration = Duration::from_millis(50);
/// The name handed to rustls. The pinned verifier never reads it.
const PEER_NAME: &str = "migratex.transfer";

const OFFER: u8 = 1;
const ACCEPT: u8 = 2;
const REFUSE: u8 = 3;
const DATA: u8 = 4;
const DONE: u8 = 5;
const RESULT: u8 = 6;

struct Offer {
    version: u64,
    name: String,
    size: u64,
    sha256: String,
}

impl Offer {
    fn body(&self) -> Value {
        json!({
            "version": self.version,
            "name": self.name,
            "size": self.size,
            "sha256": self.sha256,
        })
    }

    fn parse(body: &[u8]) -> Result<Self, TransferError> {
        let map = object(body, &["version", "name", "size", "sha256"])?;
        Ok(Self {
            version: number(&map, "version")?,
            name: text(&map, "name")?,
            size: number(&map, "size")?,
            sha256: text(&map, "sha256")?,
        })
    }
}

/// Why the receiver would not take an offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Version,
    Name,
    TooLarge,
    /// Another transfer is under way.
    Busy,
}

impl Refusal {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Version, "version"),
        (Self::Name, "name"),
        (Self::TooLarge, "too_large"),
        (Self::Busy, "busy"),
    ];

    fn body(self) -> Value {
        let word = Self::ALL.iter().find(|(r, _)| *r == self).map(|(_, w)| w);
        json!({ "reason": word })
    }

    fn parse(body: &[u8]) -> Result<Self, TransferError> {
        let word = text(&object(body, &["reason"])?, "reason")?;
        let known = Self::ALL.iter().find(|(_, w)| *w == word);
        known.map(|(r, _)| *r).ok_or(MALFORMED)
    }
}

const MALFORMED: TransferError = TransferError::Protocol("a malformed message");

/// A control body as a JSON object.
fn fields(body: &[u8]) -> Result<Map<String, Value>, TransferError> {
    match serde_json::from_slice(body) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(MALFORMED),
    }
}

/// A control body with exactly the keys `keys`.
fn object(body: &[u8], keys: &[&str]) -> Result<Map<String, Value>, TransferError> {
    let map = fields(body)?;
    let exact = map.len() == keys.len() && keys.iter().all(|k| map.contains_key(*k));
    exact.then_some(map).ok_or(MALFORMED)
}

fn number(map: &Map<String, Value>, key: &str) -> Result<u64, TransferError> {
    map.get(key).and_then(Value::as_u64).ok_or(MALFORMED)
}

fn text(map: &Map<String, Value>, key: &str) -> Result<String, TransferError> {
    let value = map.get(key).and_then(Value::as_str);
    value.map(str::to_owned).ok_or(MALFORMED)
}

#[derive(Debug)]
pub enum TransferError {
    /// The connection or a file failed, or the peer was not the paired device.
    Io(io::Error),
    /// The peer did not follow the protocol.
    Protocol(&'static str),
    Refused(Refusal),
    /// What arrived is not what was offered; it was not kept.
    Corrupt,
    /// The sender paused it. What arrived stays, and sending again goes on from there.
    Paused,
}

impl std::fmt::Display for TransferError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Protocol(what) => write!(f, "the other PC sent {what}"),
            Self::Refused(Refusal::Version) => f.write_str("the other PC runs another version"),
            Self::Refused(Refusal::Name) => f.write_str("the other PC refused the name"),
            Self::Refused(Refusal::TooLarge) => f.write_str("the other PC has no room for it"),
            Self::Refused(Refusal::Busy) => f.write_str("the other PC is taking another transfer"),
            Self::Corrupt => f.write_str("the data did not arrive as it was sent"),
            Self::Paused => f.write_str("the transfer is paused"),
        }
    }
}

impl std::error::Error for TransferError {}

impl From<io::Error> for TransferError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// A stream that arrived whole and matched its digest.
#[derive(Debug, PartialEq, Eq)]
pub struct Received {
    pub path: PathBuf,
    /// The sender's name for it, for display.
    pub name: String,
}

fn write_frame(to: &mut impl Write, kind: u8, body: &[u8]) -> io::Result<()> {
    let length = u32::try_from(body.len()).map_err(io::Error::other)?;
    let mut header = [0; 5];
    header[..4].copy_from_slice(&length.to_be_bytes());
    header[4] = kind;
    to.write_all(&header)?;
    to.write_all(body)?;
    to.flush()
}

fn write_control(to: &mut impl Write, kind: u8, body: Value) -> io::Result<()> {
    write_frame(to, kind, body.to_string().as_bytes())
}

/// One frame's type and body, its length checked against what that type may hold.
fn read_frame(from: &mut impl Read) -> Result<(u8, Vec<u8>), TransferError> {
    let mut header = [0; 5];
    from.read_exact(&mut header)?;
    let [a, b, c, d, kind] = header;
    let length = u32::from_be_bytes([a, b, c, d]) as usize;
    let most = match kind {
        DATA => MAX_DATA,
        OFFER..=RESULT => MAX_CONTROL,
        _ => return Err(TransferError::Protocol("an unknown message")),
    };
    if length > most || (kind == DATA && length == 0) {
        return Err(TransferError::Protocol("a message of the wrong size"));
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    Ok((kind, body))
}

/// The length and SHA-256, in lowercase hex, of what `from` still holds.
fn digest(from: &mut impl Read) -> io::Result<(u64, String)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    let mut size = 0u64;
    loop {
        let read = from.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    let hex = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((size, hex))
}

/// Spaces the data of a capped send. A stall earns no burst beyond [`PACE_SLACK`]: the
/// cap is for a shared network, so it is not an average over the whole transfer.
struct Pace {
    bytes_per_second: f64,
    due: Instant,
}

impl Pace {
    fn new(mb_per_second: NonZeroU32, now: Instant) -> Self {
        Self {
            bytes_per_second: f64::from(mb_per_second.get()) * f64::from(1 << 20),
            due: now,
        }
    }

    /// How long to wait after sending `bytes` by `now`.
    fn wait(&mut self, bytes: usize, now: Instant) -> Duration {
        let earliest = now.checked_sub(PACE_SLACK).unwrap_or(now);
        self.due =
            self.due.max(earliest) + Duration::from_secs_f64(bytes as f64 / self.bytes_per_second);
        self.due.saturating_duration_since(now)
    }
}

/// A reader that ends once `cancel` is set: the hash of a large file takes long, and
/// whoever stops the session waits for it.
struct Cancellable<'a, R>(R, &'a AtomicBool);

impl<R: Read> Read for Cancellable<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.1.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.0.read(buf)
    }
}

/// The SHA-256 of the whole file at `path`, unless `cancel` is set first.
fn file_digest(path: &Path, cancel: &AtomicBool) -> io::Result<String> {
    Ok(digest(&mut Cancellable(File::open(path)?, cancel))?.1)
}

/// Sends `source`, from its beginning, as `name` to the pinned device of `config`
/// (`secure_channel::client_config`). Succeeds only when the receiver says it holds the
/// whole, matching stream. A repeated call resumes where an interrupted one stopped.
/// Setting `pause` ends the call with [`TransferError::Paused`], until the last data
/// is sent: from there the call waits for the result, which a pause would lose.
/// `limit` caps the data sent, in MB (1,048,576 bytes) a second.
pub fn send(
    peer: SocketAddr,
    config: Arc<ClientConfig>,
    source: impl Read + Seek,
    name: &str,
    pause: &Arc<AtomicBool>,
    limit: Option<NonZeroU32>,
) -> Result<(), TransferError> {
    let mut all_sent = false;
    offer_and_send(peer, config, source, name, pause, limit, &mut all_sent).map_err(|e| match e {
        // The connection the pause ended. An answer from the receiver stands.
        TransferError::Io(_) if !all_sent && pause.load(Ordering::Relaxed) => TransferError::Paused,
        e => e,
    })
}

fn offer_and_send(
    peer: SocketAddr,
    config: Arc<ClientConfig>,
    mut source: impl Read + Seek,
    name: &str,
    pause: &Arc<AtomicBool>,
    limit: Option<NonZeroU32>,
    all_sent: &mut bool,
) -> Result<(), TransferError> {
    source.seek(SeekFrom::Start(0))?;
    let (size, sha256) = digest(&mut Cancellable(&mut source, pause))?;
    let stream = TcpStream::connect_timeout(&peer, OFFER_TIMEOUT)?;
    let mut stream = Deadline::new(stream, OFFER_TIMEOUT)?;
    stream.cancel_on(pause.clone())?;
    // Reading and writing are bounded per operation from here: data takes its time.
    stream.relax(IDLE_TIMEOUT);
    let server = ServerName::try_from(PEER_NAME).map_err(io::Error::other)?;
    let connection = ClientConnection::new(config, server).map_err(io::Error::other)?;
    let mut tls = StreamOwned::new(connection, stream);

    let offer = Offer {
        version: VERSION,
        name: name.to_owned(),
        size,
        sha256,
    };
    write_control(&mut tls, OFFER, offer.body())?;
    let offset = match read_frame(&mut tls)? {
        (ACCEPT, body) => number(&object(&body, &["offset"])?, "offset")?,
        (REFUSE, body) => return Err(TransferError::Refused(Refusal::parse(&body)?)),
        _ => return Err(TransferError::Protocol("a message out of order")),
    };
    if offset > size {
        return Err(TransferError::Protocol("an offset past the end"));
    }

    source.seek(SeekFrom::Start(offset))?;
    let mut rest = source.take(size - offset);
    let mut buffer = vec![0; CHUNK];
    let mut pace = limit.map(|limit| Pace::new(limit, Instant::now()));
    loop {
        let read = rest.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        write_frame(&mut tls, DATA, &buffer[..read])?;
        if let Some(pace) = &mut pace {
            // At most one chunk's time: 1/16 s at the lowest limit.
            std::thread::sleep(pace.wait(read, Instant::now()));
        }
    }
    if pause.load(Ordering::Relaxed) {
        return Err(TransferError::Paused);
    }
    // The receiver has all of it once `done` arrives: no pause from here.
    *all_sent = true;
    tls.sock.cancel_on(Arc::default())?;
    write_control(&mut tls, DONE, json!({}))?;
    tls.sock.relax(check_time(size));
    match read_frame(&mut tls)? {
        (RESULT, body) => match object(&body, &["ok"])?.get("ok") {
            Some(Value::Bool(true)) => Ok(()),
            Some(Value::Bool(false)) => Err(TransferError::Corrupt),
            _ => Err(MALFORMED),
        },
        _ => Err(TransferError::Protocol("a message out of order")),
    }
}

/// How long the sender waits for the result: the receiver reads all of it back first.
fn check_time(size: u64) -> Duration {
    IDLE_TIMEOUT + Duration::from_secs(size / CHECK_BYTES_PER_SECOND)
}

/// Takes one transfer on an accepted connection into `folder`. `config` is
/// `secure_channel::server_config`, so only a paired device gets this far. `free`
/// gives the bytes free for `folder`: a transfer is taken only when the rest of the
/// stream and, after it, its unpacked copy fit.
pub fn receive(
    stream: TcpStream,
    config: Arc<ServerConfig>,
    folder: &Path,
    free: &dyn Fn() -> u64,
    session: &mut Session,
) -> Result<Received, TransferError> {
    let mut socket = Deadline::new(stream, OFFER_TIMEOUT)?;
    socket.cancel_on(session.cancel.clone())?;
    let connection = ServerConnection::new(config).map_err(io::Error::other)?;
    let mut tls = StreamOwned::new(connection, socket);
    let body = match read_frame(&mut tls)? {
        (OFFER, body) => body,
        _ => return Err(TransferError::Protocol("a message out of order")),
    };
    // Before anything else is asked of it: another version's offer may look different.
    if number(&fields(&body)?, "version")? != VERSION {
        return Err(refuse(&mut tls, Refusal::Version));
    }
    let offer = Offer::parse(&body)?;
    // The offer arrived in time: from here each operation has its own limit.
    tls.sock.relax(IDLE_TIMEOUT);

    let digest_is_valid = offer.sha256.len() == 64
        && offer
            .sha256
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !digest_is_valid {
        return Err(TransferError::Protocol("a malformed digest"));
    }
    if session.busy.swap(true, Ordering::AcqRel) {
        return Err(refuse(&mut tls, Refusal::Busy));
    }
    // Held as long as the session is: two sessions would append to one file, and
    // whoever serves it may still be working on what arrived.
    session.held = Some(Busy(session.busy.clone()));
    let part = folder.join(format!("{}.part", offer.sha256));
    let path = folder.join(format!("{}.stream", offer.sha256));
    // Offered again although it arrived: the sender never read the result. It is
    // checked and answered for like any other.
    if fs::symlink_metadata(&part).is_err()
        && fs::symlink_metadata(&path).is_ok_and(|held| held.is_file())
    {
        fs::rename(&path, &part)?;
    }
    let held = held_bytes(&part, offer.size)?;
    // One component and not a device name, as unpacking requires: refused now, not
    // after the whole transfer.
    if offer.name.chars().count() > MAX_NAME
        || readable(&offer.name).as_deref() != Some(offer.name.as_str())
        || offer.name.contains('/')
        || EntryPath::new(offer.name.as_str()).is_err()
    {
        return Err(refuse(&mut tls, Refusal::Name));
    }
    // Asked now, with `busy` held. The size is the peer's number.
    let need = (offer.size - held).checked_add(offer.size);
    if need.is_none_or(|need| need > free()) {
        return Err(refuse(&mut tls, Refusal::TooLarge));
    }

    let mut file = OpenOptions::new().append(true).create(true).open(&part)?;
    session.began = true;
    write_control(&mut tls, ACCEPT, json!({ "offset": held }))?;
    let mut length = held;
    loop {
        match read_frame(&mut tls)? {
            (DATA, body) => {
                length += body.len() as u64;
                if length > offer.size {
                    drop(file);
                    fs::remove_file(&part)?;
                    return Err(TransferError::Protocol("more data than it offered"));
                }
                file.write_all(&body)?;
            }
            (DONE, body) => {
                object(&body, &[])?;
                break;
            }
            _ => return Err(TransferError::Protocol("a message out of order")),
        }
    }
    if length != offer.size {
        return Err(TransferError::Protocol("less data than it offered"));
    }
    file.sync_all()?;
    drop(file);

    if file_digest(&part, &session.cancel)? != offer.sha256 {
        fs::remove_file(&part)?;
        write_control(&mut tls, RESULT, json!({ "ok": false }))?;
        close(&mut tls);
        return Err(TransferError::Corrupt);
    }
    fs::rename(&part, &path)?;
    write_control(&mut tls, RESULT, json!({ "ok": true }))?;
    close(&mut tls);
    Ok(Received {
        path,
        name: offer.name,
    })
}

/// What one receiving session shares with whoever serves it.
#[derive(Default)]
pub struct Session {
    /// Held while a transfer is under way, so sessions sharing it take one at a time.
    pub busy: Arc<AtomicBool>,
    /// Set to end the session.
    pub cancel: Arc<AtomicBool>,
    /// Whether the offer was accepted.
    pub began: bool,
    /// Releases `busy` when the session is dropped.
    held: Option<Busy>,
}

struct Busy(Arc<AtomicBool>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Tells the sender why its offer is not taken.
fn refuse(tls: &mut StreamOwned<ServerConnection, Deadline>, reason: Refusal) -> TransferError {
    let told = write_control(tls, REFUSE, reason.body());
    close(tls);
    told.map_or_else(TransferError::Io, |()| TransferError::Refused(reason))
}

/// How much of the stream is already held. Anything that cannot be its beginning is
/// removed; a link is refused, not followed.
fn held_bytes(part: &Path, size: u64) -> io::Result<u64> {
    match fs::symlink_metadata(part) {
        Ok(found) if !found.is_file() => Err(io::Error::other("the temporary file is not a file")),
        Ok(found) if found.len() > size => fs::remove_file(part).map(|()| 0),
        Ok(found) => Ok(found.len()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

/// Best effort: the answer is already written.
fn close(tls: &mut StreamOwned<ServerConnection, Deadline>) {
    tls.conn.send_close_notify();
    let _ = tls.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::networking::secure_channel::{client_config, server_config};
    use crate::infrastructure::security::device_identity::DeviceIdentity;
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    pub(super) struct Pair {
        pub(super) client: Arc<ClientConfig>,
        pub(super) server: Arc<ServerConfig>,
        pub(super) receiver: DeviceIdentity,
    }

    pub(super) fn pair() -> Pair {
        let sender = DeviceIdentity::generate("Source").expect("identity");
        let receiver = DeviceIdentity::generate("Destination").expect("identity");
        Pair {
            client: Arc::new(client_config(&sender, receiver.device_id()).expect("client config")),
            server: Arc::new(
                server_config(&receiver, &[sender.device_id().clone()]).expect("server config"),
            ),
            receiver,
        }
    }

    type Outcomes = JoinHandle<Result<Received, TransferError>>;

    /// Takes one connection into `folder`.
    fn receiving(pair: &Pair, folder: &Path, free: u64) -> (SocketAddr, Outcomes) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let address = listener.local_addr().expect("address");
        let (config, folder) = (pair.server.clone(), folder.to_owned());
        let taken = thread::spawn(move || {
            let (stream, _) = listener.accept()?;
            receive(stream, config, &folder, &|| free, &mut Session::default())
        });
        (address, taken)
    }

    /// Larger than several chunks, and no two chunks alike.
    pub(super) fn contents() -> Vec<u8> {
        (0..CHUNK * 5 + 17).map(|i| (i % 251) as u8).collect()
    }

    pub(super) fn source(dir: &Path) -> File {
        let path = dir.join("source");
        fs::write(&path, contents()).expect("source");
        File::open(path).expect("source")
    }

    pub(super) fn sha() -> String {
        digest(&mut contents().as_slice()).expect("digest").1
    }

    fn files(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("folder")
            .map(|e| e.expect("entry").file_name().into_string().expect("name"))
            .collect();
        names.sort();
        names
    }

    /// A TLS client that speaks the frames by hand.
    pub(super) fn raw(pair: &Pair, to: SocketAddr) -> StreamOwned<ClientConnection, TcpStream> {
        let stream = TcpStream::connect(to).expect("connect");
        stream
            .set_read_timeout(Some(OFFER_TIMEOUT))
            .expect("timeout");
        let name = ServerName::try_from(PEER_NAME).expect("name");
        let connection = ClientConnection::new(pair.client.clone(), name).expect("client");
        StreamOwned::new(connection, stream)
    }

    pub(super) fn offer(size: u64, sha256: &str) -> Offer {
        Offer {
            version: VERSION,
            name: "Laptop".to_owned(),
            size,
            sha256: sha256.to_owned(),
        }
    }

    pub(super) fn accepted(tls: &mut StreamOwned<ClientConnection, TcpStream>) -> u64 {
        let (kind, body) = read_frame(tls).expect("answer");
        assert_eq!(kind, ACCEPT);
        let accept = object(&body, &["offset"]).expect("accept");
        number(&accept, "offset").expect("offset")
    }

    #[test]
    fn a_stream_arrives_whole_under_its_digest() {
        let dir = tempfile::tempdir().expect("dir");
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        send(
            address,
            pair.client.clone(),
            source(dir.path()),
            "Laptop",
            &Arc::default(),
            None,
        )
        .expect("sent");
        let received = taken.join().expect("thread").expect("received");
        assert_eq!(received.name, "Laptop");
        assert_eq!(fs::read(&received.path).expect("file"), contents());
        assert_eq!(files(into.path()), [format!("{}.stream", sha())]);
    }

    /// The sender may lose the connection after the receiver kept the stream.
    #[test]
    fn a_stream_already_held_is_answered_without_sending_it_again() {
        let dir = tempfile::tempdir().expect("dir");
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        // Already held, it still has to be unpacked.
        for free in [u64::MAX, contents().len() as u64] {
            let (address, taken) = receiving(&pair, into.path(), free);
            send(
                address,
                pair.client.clone(),
                source(dir.path()),
                "Laptop",
                &Arc::default(),
                None,
            )
            .expect("sent");
            taken.join().expect("thread").expect("received");
            assert_eq!(files(into.path()), [format!("{}.stream", sha())]);
        }
    }

    #[test]
    fn an_interrupted_transfer_resumes_from_what_is_held() {
        let dir = tempfile::tempdir().expect("dir");
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        let size = contents().len() as u64;

        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let mut tls = raw(&pair, address);
        write_control(&mut tls, OFFER, offer(size, &sha()).body()).expect("offer");
        assert_eq!(accepted(&mut tls), 0);
        write_frame(&mut tls, DATA, &contents()[..CHUNK]).expect("data");
        drop(tls);
        assert!(taken.join().expect("thread").is_err());
        assert_eq!(files(into.path()), [format!("{}.part", sha())]);

        // Only the rest is wanted: room for it and the unpacked copy is enough.
        let (address, taken) = receiving(&pair, into.path(), 2 * size - CHUNK as u64);
        send(
            address,
            pair.client.clone(),
            source(dir.path()),
            "Laptop",
            &Arc::default(),
            None,
        )
        .expect("resumed");
        let received = taken.join().expect("thread").expect("received");
        assert_eq!(fs::read(received.path).expect("file"), contents());
    }

    #[test]
    fn a_limit_spaces_the_data_and_a_stall_earns_no_burst() {
        let start = Instant::now();
        let mut pace = Pace::new(NonZeroU32::MIN, start);
        let half = 1 << 19;
        assert_eq!(pace.wait(half, start), Duration::from_millis(500));
        // Sent on time: the next half takes half a second more.
        let now = start + Duration::from_millis(500);
        assert_eq!(pace.wait(half, now), Duration::from_millis(500));
        // After a long stall only the slack is made up.
        let later = start + Duration::from_secs(60);
        assert_eq!(pace.wait(half, later), Duration::from_millis(450));
    }

    #[test]
    fn a_capped_send_takes_at_least_as_long_as_the_cap_allows() {
        let dir = tempfile::tempdir().expect("dir");
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let started = Instant::now();
        send(
            address,
            pair.client.clone(),
            source(dir.path()),
            "Laptop",
            &Arc::default(),
            NonZeroU32::new(1),
        )
        .expect("sent");
        let expected = contents().len() as f64 / f64::from(1 << 20);
        assert!(
            started.elapsed() >= Duration::from_secs_f64(expected * 0.9),
            "{:?} for {expected} MB",
            started.elapsed()
        );
        taken.join().expect("thread").expect("received");
    }

    #[test]
    fn a_wrong_partial_file_is_dropped_so_a_retry_starts_clean() {
        let dir = tempfile::tempdir().expect("dir");
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        let part = into.path().join(format!("{}.part", sha()));
        fs::write(&part, vec![0xFF; CHUNK]).expect("wrong bytes");

        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let sent = send(
            address,
            pair.client.clone(),
            source(dir.path()),
            "Laptop",
            &Arc::default(),
            None,
        );
        assert!(matches!(sent, Err(TransferError::Corrupt)), "{sent:?}");
        assert!(matches!(
            taken.join().expect("thread"),
            Err(TransferError::Corrupt)
        ));
        assert!(files(into.path()).is_empty());

        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        send(
            address,
            pair.client.clone(),
            source(dir.path()),
            "Laptop",
            &Arc::default(),
            None,
        )
        .expect("clean");
        taken.join().expect("thread").expect("received");

        // A part longer than the stream cannot be its beginning.
        fs::write(&part, vec![0; contents().len() + 1]).expect("too long");
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        send(
            address,
            pair.client.clone(),
            source(dir.path()),
            "Laptop",
            &Arc::default(),
            None,
        )
        .expect("replaced");
        taken.join().expect("thread").expect("received");
    }

    #[test]
    fn an_offer_without_room_or_with_a_disguised_name_is_refused() {
        let dir = tempfile::tempdir().expect("dir");
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        let long = "n".repeat(MAX_NAME + 1);
        let size = contents().len() as u64;
        for (name, room, why) in [
            // The stream fits; its unpacked copy beside it does not.
            ("Laptop", 2 * size - 1, Refusal::TooLarge),
            ("Lap\u{202e}top", u64::MAX, Refusal::Name),
            ("", u64::MAX, Refusal::Name),
            ("a/b", u64::MAX, Refusal::Name),
            ("..", u64::MAX, Refusal::Name),
            ("CON", u64::MAX, Refusal::Name),
            (long.as_str(), u64::MAX, Refusal::Name),
        ] {
            let (address, taken) = receiving(&pair, into.path(), room);
            let sent = send(
                address,
                pair.client.clone(),
                source(dir.path()),
                name,
                &Arc::default(),
                None,
            );
            assert!(
                matches!(sent, Err(TransferError::Refused(r)) if r == why),
                "{name:?}: {sent:?}"
            );
            assert!(taken.join().expect("thread").is_err());
        }
        assert!(files(into.path()).is_empty());
    }

    #[test]
    fn a_resumed_transfer_needs_room_to_unpack_all_of_it() {
        let dir = tempfile::tempdir().expect("dir");
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        let size = contents().len() as u64;
        let held = size - 10;
        let part = into.path().join(format!("{}.part", sha()));
        fs::write(&part, &contents()[..held as usize]).expect("part");

        let need = 10 + size;
        for (free, fits) in [(need - 1, false), (need, true)] {
            let (address, taken) = receiving(&pair, into.path(), free);
            let sent = send(
                address,
                pair.client.clone(),
                source(dir.path()),
                "Laptop",
                &Arc::default(),
                None,
            );
            assert_eq!(sent.is_ok(), fits, "{free}: {sent:?}");
            assert_eq!(taken.join().expect("thread").is_ok(), fits);
        }
    }

    #[test]
    fn a_size_too_large_to_add_up_is_refused() {
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let mut tls = raw(&pair, address);
        write_control(&mut tls, OFFER, offer(u64::MAX, &sha()).body()).expect("offer");
        let (kind, _) = read_frame(&mut tls).expect("answered");
        assert_eq!(kind, REFUSE);
        assert!(matches!(
            taken.join().expect("thread"),
            Err(TransferError::Refused(Refusal::TooLarge))
        ));
    }

    #[test]
    fn a_peer_that_breaks_the_protocol_leaves_nothing_kept() {
        let into = tempfile::tempdir().expect("into");
        let pair = pair();
        let digest = sha();

        // A digest that is a path, another version, and data before the offer. Each
        // client stays open until the receiver has answered for itself.
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let mut tls = raw(&pair, address);
        write_control(&mut tls, OFFER, offer(1, "../../evil").body()).expect("offer");
        assert!(matches!(
            taken.join().expect("thread"),
            Err(TransferError::Protocol("a malformed digest"))
        ));

        // A later version's offer, shaped unlike this one's, is still told why.
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let mut tls = raw(&pair, address);
        let newer = json!({ "version": VERSION + 1, "files": [] });
        write_control(&mut tls, OFFER, newer).expect("offer");
        let (kind, body) = read_frame(&mut tls).expect("answer");
        assert_eq!(kind, REFUSE);
        assert_eq!(Refusal::parse(&body).expect("reason"), Refusal::Version);
        assert!(matches!(
            taken.join().expect("thread"),
            Err(TransferError::Refused(Refusal::Version))
        ));

        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let mut tls = raw(&pair, address);
        write_frame(&mut tls, DATA, &[1]).expect("data first");
        assert!(matches!(
            taken.join().expect("thread"),
            Err(TransferError::Protocol("a message out of order"))
        ));

        // More than was offered.
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let mut tls = raw(&pair, address);
        write_control(&mut tls, OFFER, offer(4, &digest).body()).expect("offer");
        accepted(&mut tls);
        write_frame(&mut tls, DATA, &[0; 5]).expect("data");
        assert!(matches!(
            taken.join().expect("thread"),
            Err(TransferError::Protocol("more data than it offered"))
        ));

        // Done too soon.
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        let mut tls = raw(&pair, address);
        write_control(&mut tls, OFFER, offer(4, &digest).body()).expect("offer");
        accepted(&mut tls);
        write_control(&mut tls, DONE, json!({})).expect("done");
        assert!(matches!(
            taken.join().expect("thread"),
            Err(TransferError::Protocol("less data than it offered"))
        ));
        // The empty part it began stays: it is a beginning of anything.
        assert_eq!(files(into.path()), [format!("{digest}.part")]);
    }

    #[test]
    fn the_wait_for_the_result_grows_with_the_size() {
        assert_eq!(check_time(0), IDLE_TIMEOUT);
        let ten_gigabytes = 10 * 1024 * 1024 * 1024;
        assert_eq!(
            check_time(ten_gigabytes),
            IDLE_TIMEOUT + Duration::from_secs(512)
        );
    }

    #[test]
    fn a_cancelled_session_does_not_finish_hashing() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("held");
        fs::write(&path, contents()).expect("held");
        let cancel = AtomicBool::new(false);
        assert_eq!(file_digest(&path, &cancel).expect("hashed"), sha());
        cancel.store(true, Ordering::Relaxed);
        let stopped = file_digest(&path, &cancel).map_err(|e| e.kind());
        assert_eq!(stopped, Err(io::ErrorKind::ConnectionAborted));
        assert!(path.exists(), "what arrived stays for the retry");
    }

    #[test]
    fn a_frame_is_bounded_before_its_body_is_read() {
        let frame = |length: u32, kind: u8| {
            let mut bytes = length.to_be_bytes().to_vec();
            bytes.push(kind);
            read_frame(&mut bytes.as_slice())
        };
        for (length, kind) in [
            (MAX_DATA as u32 + 1, DATA),
            (0, DATA),
            (MAX_CONTROL as u32 + 1, OFFER),
            (u32::MAX, RESULT),
            (1, 0),
            (1, RESULT + 1),
        ] {
            assert!(
                matches!(frame(length, kind), Err(TransferError::Protocol(_))),
                "{length} {kind}"
            );
        }
        // Within bounds, the body is what is missing.
        assert!(matches!(frame(1, DATA), Err(TransferError::Io(_))));
        for body in [
            &br#"{"offset":1,"more":2}"#[..],
            br#"{"other":1}"#,
            br#"[1]"#,
            b"",
        ] {
            assert!(object(body, &["offset"]).is_err(), "{body:?}");
        }
        assert!(Refusal::parse(br#"{"reason":"because"}"#).is_err());
    }

    #[test]
    fn a_device_that_is_not_paired_sends_nothing() {
        let dir = tempfile::tempdir().expect("dir");
        let into = tempfile::tempdir().expect("into");
        let stranger = DeviceIdentity::generate("Stranger").expect("identity");
        let member = DeviceIdentity::generate("Member").expect("identity");
        let receiver = DeviceIdentity::generate("Destination").expect("identity");
        // The stranger pins the right receiver; the receiver pins someone else.
        let pair = Pair {
            client: Arc::new(
                client_config(&stranger, receiver.device_id()).expect("client config"),
            ),
            server: Arc::new(
                server_config(&receiver, &[member.device_id().clone()]).expect("server config"),
            ),
            receiver,
        };
        let (address, taken) = receiving(&pair, into.path(), u64::MAX);
        assert!(
            send(
                address,
                pair.client.clone(),
                source(dir.path()),
                "x",
                &Arc::default(),
                None
            )
            .is_err()
        );
        assert!(taken.join().expect("thread").is_err());
        assert!(files(into.path()).is_empty());
    }
}
