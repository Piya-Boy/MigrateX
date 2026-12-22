//! The first pairing session: real sockets and the code exchange on the TLS
//! 1.3 configurations of `secure_channel` (Q-016 answer (b), 2026-12-15).
//!
//! Nothing is pinned yet when two devices pair, so this session runs a
//! *pairing-mode* TLS configuration: each side accepts the peer's certificate
//! without trusting it and only records it. What authenticates the session is
//! the code both sides derive from the TLS 1.3 exporter
//! (`export_keying_material`) — the code is never transmitted, and a relayed
//! session shows the human two different codes. Trust is stored only after
//! the human confirms the two screens match; this module never writes a trust
//! store (`SECURITY.md` §5.2).
//!
//! The listener throttles pairing attempts per peer address with
//! [`AttemptLimit`] before any handshake bytes are read, serves a few at once, and
//! holds one offer at a time for the human.

use std::io;
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;
use std::time::{Duration, SystemTime};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    ClientConfig, ConnectionCommon, DigitallySignedStruct, Error, ServerConfig, SideData,
    SignatureScheme,
};

use crate::domain::entities::device::DeviceId;
use crate::infrastructure::security::device_identity::{DeviceIdentity, fingerprint_hex};
use crate::infrastructure::security::pairing::{
    AttemptLimit, AttemptLimitError, EXPORTER_LABEL, EXPORTER_SECRET_LEN, PairingCode,
};

use super::presence::{Deadline, Slot};
use super::secure_channel::default_provider;

/// Why a pairing session failed.
#[derive(Debug)]
pub enum PairingSessionError {
    /// The TLS configuration or handshake failed.
    Tls(Error),
    /// The socket layer failed (bind, connect, timeout).
    Io(io::Error),
    /// The peer presented no certificate, so there is nothing to compare or
    /// trust after the human confirms.
    NoPeerCertificate,
    /// The attempt limiter refused the peer address (spent attempts, or the
    /// limiter itself was misconfigured).
    AttemptLimit(AttemptLimitError),
    /// The peer sent a name frame this side will not accept.
    Wire(&'static str),
    /// The peer is this device: pairing a device with itself is refused.
    SelfPairing,
}

impl std::fmt::Display for PairingSessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tls(e) => write!(f, "pairing session TLS failure: {e}"),
            Self::Io(e) => write!(f, "pairing session socket failure: {e}"),
            Self::NoPeerCertificate => write!(f, "the peer presented no certificate"),
            Self::AttemptLimit(e) => write!(f, "attempt limit refused the session: {e}"),
            Self::Wire(reason) => write!(f, "the peer sent an unusable frame: {reason}"),
            Self::SelfPairing => write!(f, "a device cannot pair with itself"),
        }
    }
}

impl std::error::Error for PairingSessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Tls(e) => Some(e),
            Self::Io(e) => Some(e),
            Self::NoPeerCertificate => None,
            Self::AttemptLimit(e) => Some(e),
            Self::Wire(_) => None,
            Self::SelfPairing => None,
        }
    }
}

impl From<io::Error> for PairingSessionError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<AttemptLimitError> for PairingSessionError {
    fn from(e: AttemptLimitError) -> Self {
        Self::AttemptLimit(e)
    }
}

/// Name presented to rustls. The pairing-mode verifier ignores it — trust is
/// decided by the code comparison, not by a name — but the API requires one.
const PEER_NAME: &str = "migratex.pairing.session";

/// Client-side pairing-mode verifier: every certificate is accepted because
/// there is nothing to pin yet. The peer's certificate is recorded after the
/// handshake and is only acted on after the human confirms the code match.
#[derive(Debug)]
struct PairingServerVerifier {
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PairingServerVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        // Nothing is trusted during pairing; the exporter-bound code is the
        // authentication and the human compares it before any trust is stored.
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// Server-side pairing-mode verifier: any client certificate is accepted and
/// recorded, for the same reason as [`PairingServerVerifier`]. Client
/// authentication is mandatory so the recorded identity always exists.
#[derive(Debug)]
struct PairingClientVerifier {
    algs: WebPkiSupportedAlgorithms,
}

impl ClientCertVerifier for PairingClientVerifier {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }

    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }
}

fn pairing_client_config(identity: &DeviceIdentity) -> Result<ClientConfig, PairingSessionError> {
    let provider = Arc::new(default_provider());
    let verifier = PairingServerVerifier {
        algs: provider.signature_verification_algorithms,
    };
    rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(PairingSessionError::Tls)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_client_auth_cert(
            vec![CertificateDer::from(identity.certificate_der().to_vec())],
            private_key(identity),
        )
        .map_err(PairingSessionError::Tls)
}

fn pairing_server_config(identity: &DeviceIdentity) -> Result<ServerConfig, PairingSessionError> {
    let provider = Arc::new(default_provider());
    let verifier = PairingClientVerifier {
        algs: provider.signature_verification_algorithms,
    };
    rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(PairingSessionError::Tls)?
        .with_client_cert_verifier(Arc::new(verifier))
        .with_single_cert(
            vec![CertificateDer::from(identity.certificate_der().to_vec())],
            private_key(identity),
        )
        .map_err(PairingSessionError::Tls)
}

fn private_key(identity: &DeviceIdentity) -> PrivateKeyDer<'static> {
    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.private_key_pkcs8()))
}

/// TCP port both sides of a pairing session use. Such a session is attempted
/// once, on the same link as transfer, so a fixed port keeps the flow free of
/// a port exchange. A closed port refuses the pairing attempt, never silently.
pub const PAIRING_PORT: u16 = 47_821;

/// How long one whole pairing session may take, on either side: a peer that stalls or
/// drips costs no more.
pub const PAIRING_TIMEOUT: Duration = Duration::from_secs(10);

/// Frame magic that opens the post-handshake name exchange.
const WIRE_MAGIC: &[u8; 4] = b"MXPS";

/// Longest peer name the name frame carries.
const MAX_NAME_LEN: usize = 64;

/// What one side of a completed pairing session learned about the other.
///
/// Nothing here is trusted yet: `peer_id` is the certificate's fingerprint, not yet
/// pinned, and the caller stores trust only after the human confirms that both displayed
/// codes match (`SECURITY.md` §5.2).
#[derive(Debug)]
pub struct PairingOffer {
    /// Where the peer connected from, or was connected to.
    pub peer_address: IpAddr,
    /// Identity derived from the peer's recorded certificate fingerprint.
    pub peer_id: DeviceId,
    /// The name the peer sent in the name frame.
    pub peer_name: String,
    /// The code this side displays; the human compares it with the peer's.
    pub code: PairingCode,
}

/// Pairing attempts one address may make in [`ATTEMPT_WINDOW`].
pub const PAIRING_ATTEMPTS: u32 = 5;

/// The window [`PAIRING_ATTEMPTS`] are counted in.
const ATTEMPT_WINDOW: Duration = Duration::from_secs(60);

/// How often the accept loop looks for a connection and for its stop.
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);

/// Takes pairing attempts until dropped. An offer is only what a peer sent: nothing is
/// trusted before the human compares the codes.
pub struct PairingListener {
    stop: Arc<AtomicBool>,
    accepting: Option<thread::JoinHandle<()>>,
    offers: Receiver<PairingOffer>,
}

impl PairingListener {
    /// Serves `listener` as `identity`. One whole session may take `timeout`.
    pub fn start(
        listener: TcpListener,
        identity: Arc<DeviceIdentity>,
        timeout: Duration,
    ) -> Result<Self, PairingSessionError> {
        let config = Arc::new(pairing_server_config(&identity)?);
        let mut attempts = AttemptLimit::new(PAIRING_ATTEMPTS, ATTEMPT_WINDOW)?;
        listener.set_nonblocking(true)?;
        let (offer, offers) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let accepting = thread::Builder::new()
            .name("pairing-listener".to_owned())
            .spawn(move || {
                let open = Arc::new(AtomicUsize::new(0));
                while !stopped.load(Ordering::Relaxed) {
                    let Ok((stream, peer)) = listener.accept() else {
                        // Nothing waiting, or a connection that died in the queue.
                        thread::sleep(ACCEPT_PAUSE);
                        continue;
                    };
                    let peer = peer.ip().to_string();
                    if attempts.record(&peer, SystemTime::now()).is_err() {
                        continue;
                    }
                    let Some(slot) = Slot::take(&open) else {
                        continue;
                    };
                    let (config, identity) = (config.clone(), identity.clone());
                    let offer: SyncSender<PairingOffer> = offer.clone();
                    // A thread that cannot start drops the closure, and with it the slot.
                    let _ = thread::Builder::new()
                        .name("pairing-session".to_owned())
                        .spawn(move || {
                            let _slot = slot;
                            // A refused or broken attempt is the peer's to report. An
                            // offer nobody has room or ears for is dropped.
                            if let Ok(session) = serve(stream, config, &identity, timeout) {
                                let _ = offer.try_send(session);
                            }
                        });
                }
            })?;
        Ok(Self {
            stop,
            accepting: Some(accepting),
            offers,
        })
    }

    /// The offer waiting for the human, once.
    pub fn next_offer(&self) -> Option<PairingOffer> {
        self.offers.try_recv().ok()
    }
}

impl Drop for PairingListener {
    /// Frees the port. A session still running has nobody to hand its offer to.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

/// One accepted connection, to the code exchange.
fn serve(
    stream: TcpStream,
    config: Arc<ServerConfig>,
    identity: &DeviceIdentity,
    timeout: Duration,
) -> Result<PairingOffer, PairingSessionError> {
    let address = stream.peer_addr()?.ip();
    let socket = Deadline::new(stream, timeout)?;
    let conn = rustls::ServerConnection::new(config).map_err(PairingSessionError::Tls)?;
    finish(conn, socket, address, identity)
}

/// Connects to `peer` and runs one pairing attempt to the code exchange.
///
/// The client cannot throttle itself — the limit belongs to the listening
/// side — so this never retries: one attempt, reported or refused.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the Discovery page's Pair device calls it in the next slice"
    )
)]
pub fn pair_as_client(
    peer: SocketAddr,
    identity: &DeviceIdentity,
) -> Result<PairingOffer, PairingSessionError> {
    let config = pairing_client_config(identity)?;
    let stream = TcpStream::connect_timeout(&peer, PAIRING_TIMEOUT)?;
    let stream = Deadline::new(stream, PAIRING_TIMEOUT)?;
    let name = ServerName::try_from(PEER_NAME).map_err(|_| PairingSessionError::Wire("name"))?;
    let conn =
        rustls::ClientConnection::new(Arc::new(config), name).map_err(PairingSessionError::Tls)?;
    finish(conn, stream, peer.ip(), identity)
}

/// Steps both roles share once a socket exists: complete the handshake,
/// record the peer certificate, derive the exporter code, swap names. Only
/// connection construction differs between the two roles.
fn finish<C, S, T>(
    conn: C,
    stream: T,
    peer_address: IpAddr,
    identity: &DeviceIdentity,
) -> Result<PairingOffer, PairingSessionError>
where
    C: DerefMut + Deref<Target = ConnectionCommon<S>>,
    S: SideData,
    T: io::Read + io::Write,
{
    let mut tls = rustls::StreamOwned::new(conn, stream);
    while tls.conn.is_handshaking() {
        tls.conn.complete_io(&mut tls.sock)?;
    }
    let peer_certificate = tls
        .conn
        .peer_certificates()
        .and_then(|chain| chain.first())
        .map(|cert| cert.to_vec())
        .ok_or(PairingSessionError::NoPeerCertificate)?;
    let peer_id = DeviceId::new(fingerprint_hex(&peer_certificate))
        .ok_or(PairingSessionError::Wire("empty fingerprint"))?;
    if peer_id == *identity.device_id() {
        return Err(PairingSessionError::SelfPairing);
    }
    let mut secret = [0u8; EXPORTER_SECRET_LEN];
    tls.conn
        .export_keying_material(&mut secret[..], EXPORTER_LABEL, None)
        .map_err(PairingSessionError::Tls)?;
    let peer_name = exchange_names(&mut tls, identity.name())?;
    Ok(PairingOffer {
        peer_address,
        peer_id,
        peer_name,
        code: PairingCode::from_session_secret(&secret),
    })
}

/// Sends this side's name and reads the peer's, in one frame each.
fn exchange_names<S: io::Read + io::Write>(
    stream: &mut S,
    own_name: &str,
) -> Result<String, PairingSessionError> {
    write_name(stream, own_name)?;
    read_name(stream)
}

/// Writes `MXPS`, a one-byte length, then the name. A name longer than the
/// frame can carry is a programming error, refused rather than truncated:
/// truncation would show the human a different device name than the peer sent.
fn write_name<S: io::Write>(stream: &mut S, name: &str) -> Result<(), PairingSessionError> {
    let len = u8::try_from(name.len())
        .ok()
        .filter(|len| usize::from(*len) <= MAX_NAME_LEN)
        .ok_or(PairingSessionError::Wire("own name too long"))?;
    stream.write_all(WIRE_MAGIC)?;
    stream.write_all(&[len])?;
    stream.write_all(name.as_bytes())?;
    stream.flush()?;
    Ok(())
}

/// Reads the peer's name frame and rejects anything that is not one.
fn read_name<S: io::Read>(stream: &mut S) -> Result<String, PairingSessionError> {
    let mut header = [0u8; 5];
    stream.read_exact(&mut header)?;
    if &header[..4] != WIRE_MAGIC {
        return Err(PairingSessionError::Wire("bad magic"));
    }
    let len = usize::from(header[4]);
    if len == 0 || len > MAX_NAME_LEN {
        return Err(PairingSessionError::Wire("bad name length"));
    }
    let mut name = vec![0u8; len];
    stream.read_exact(&mut name)?;
    let name = String::from_utf8(name).map_err(|_| PairingSessionError::Wire("name not utf-8"))?;
    readable(&name).ok_or(PairingSessionError::Wire("unreadable name"))
}

/// A peer's name as it may be shown: unverified network text, so nothing in it may
/// reorder, hide, or break the lines around it. `None` when nothing is left.
fn readable(name: &str) -> Option<String> {
    let shown: String = name
        .chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
                        | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
                )
        })
        .collect();
    let shown = shown.trim();
    (!shown.is_empty()).then(|| shown.to_owned())
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn identity(name: &str) -> DeviceIdentity {
        DeviceIdentity::generate(name).expect("test identity")
    }
    /// The property the session exists for: both sides derive the same code
    /// from the TLS exporter, so the human comparing two screens decides the
    /// pairing, and each side records the other's identity and certificate.
    /// A listener of `name` on a loopback port.
    fn listening(name: &str) -> (PairingListener, SocketAddr, DeviceId) {
        let identity = identity(name);
        let id = identity.device_id().clone();
        let socket = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let address = socket.local_addr().expect("listener address");
        let listener =
            PairingListener::start(socket, Arc::new(identity), PAIRING_TIMEOUT).expect("listener");
        (listener, address, id)
    }

    fn offer(listener: &PairingListener) -> PairingOffer {
        let started = Instant::now();
        loop {
            if let Some(offer) = listener.next_offer() {
                return offer;
            }
            assert!(started.elapsed() < PAIRING_TIMEOUT, "no offer");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The property the session exists for: both sides derive the same code
    /// from the TLS exporter, so the human comparing two screens decides the
    /// pairing, and each side records the other's identity and certificate.
    #[test]
    fn both_sides_derive_the_same_code() {
        let (listener, address, server_id) = listening("Desktop");
        let client_identity = identity("Laptop");
        let client = pair_as_client(address, &client_identity).expect("client session");
        let server = offer(&listener);

        assert_eq!(client.code.as_str(), server.code.as_str());
        assert_eq!(client.peer_name, "Desktop");
        assert_eq!(server.peer_name, "Laptop");
        assert_eq!(client.peer_id, server_id);
        assert_eq!(&server.peer_id, client_identity.device_id());
        assert!(listener.next_offer().is_none(), "once");
    }

    /// One offer waits for the human; what arrives meanwhile is dropped, and an address
    /// that keeps asking is cut off.
    #[test]
    fn one_offer_waits_and_an_address_runs_out_of_attempts() {
        let (listener, address, _) = listening("Desktop");
        for _ in 0..PAIRING_ATTEMPTS {
            pair_as_client(address, &identity("Laptop")).expect("allowed");
        }
        assert!(pair_as_client(address, &identity("Flood")).is_err());
        offer(&listener);
        thread::sleep(Duration::from_millis(200));
        assert!(
            listener.next_offer().is_none(),
            "the later ones were dropped"
        );
    }

    #[test]
    fn a_dropped_listener_frees_its_port_and_takes_nobody() {
        let (listener, address, _) = listening("Desktop");
        drop(listener);
        assert!(pair_as_client(address, &identity("Laptop")).is_err());
        TcpListener::bind(address).expect("the port is free");
    }

    #[test]
    fn a_name_cannot_disguise_what_is_shown() {
        assert_eq!(
            readable(" Lap\u{202e}top\r\n\u{200b} ").as_deref(),
            Some("Laptop")
        );
        assert_eq!(readable("เครื่องของฉัน").as_deref(), Some("เครื่องของฉัน"));
        for unreadable in ["", "  ", "\u{202e}\u{2066}\n"] {
            assert_eq!(readable(unreadable), None, "{unreadable:?}");
        }
        let mut frame = io::Cursor::new(b"MXPS\x03\xe2\x80\xae".to_vec());
        assert!(matches!(
            read_name(&mut frame),
            Err(PairingSessionError::Wire("unreadable name"))
        ));
    }

    #[test]
    fn the_name_frame_round_trips() {
        let mut buf = Vec::new();
        write_name(&mut buf, "Laptop").expect("write name");
        let mut frame = io::Cursor::new(buf);
        assert_eq!(read_name(&mut frame).expect("read name"), "Laptop");
    }

    #[test]
    fn a_name_frame_with_bad_magic_is_refused() {
        let frame = b"XXXX\x05Lapto".to_vec();
        assert!(matches!(
            read_name(&mut io::Cursor::new(frame)),
            Err(PairingSessionError::Wire(_))
        ));
    }

    #[test]
    fn a_name_frame_with_an_empty_or_oversized_length_is_refused() {
        let mut empty = b"MXPS".to_vec();
        empty.push(0);
        assert!(matches!(
            read_name(&mut io::Cursor::new(empty)),
            Err(PairingSessionError::Wire(_))
        ));
        let mut oversized = b"MXPS".to_vec();
        oversized.push(u8::try_from(MAX_NAME_LEN).expect("fits") + 1);
        assert!(matches!(
            read_name(&mut io::Cursor::new(oversized)),
            Err(PairingSessionError::Wire(_))
        ));
    }

    #[test]
    fn an_own_name_longer_than_the_frame_is_refused_unwritten() {
        let mut buf = Vec::new();
        let long = "x".repeat(MAX_NAME_LEN + 1);
        assert!(matches!(
            write_name(&mut buf, &long),
            Err(PairingSessionError::Wire(_))
        ));
        assert!(buf.is_empty(), "a refused name must not half-write a frame");
    }
}
