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
//! [`AttemptLimit`] before any handshake bytes are read.

use std::io;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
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
#[expect(
    dead_code,
    reason = "the workspace pairing flow binds it once that slice lands"
)]
pub const PAIRING_PORT: u16 = 47_821;

/// How long one socket operation of the pairing session may wait. A peer that
/// stalls mid-handshake or mid-frame costs at most this per operation.
pub const PAIRING_TIMEOUT: Duration = Duration::from_secs(10);

/// Frame magic that opens the post-handshake name exchange.
const WIRE_MAGIC: &[u8; 4] = b"MXPS";

/// Longest peer name the name frame carries.
const MAX_NAME_LEN: usize = 64;

/// What one side of a completed pairing session learned about the other.
///
/// Nothing here is trusted yet: the certificate is recorded, not pinned, and
/// the caller stores trust only after the human confirms that both displayed
/// codes match (`SECURITY.md` §5.2).
#[derive(Debug)]
pub struct PairingOffer {
    /// Identity derived from the peer's recorded certificate fingerprint.
    pub peer_id: DeviceId,
    /// The name the peer sent in the name frame.
    pub peer_name: String,
    /// The peer's certificate DER, for the caller to store on confirmation.
    pub peer_certificate: Vec<u8>,
    /// The code this side displays; the human compares it with the peer's.
    pub code: PairingCode,
}

/// Accepts one pairing attempt on `listener` and runs it to the code exchange.
///
/// The peer address is charged one attempt from `attempts` before any
/// handshake byte is read, so a flooding peer is cut off even when it never
/// completes a handshake. A refused attempt is never handed to rustls.
pub fn pair_as_server(
    listener: &TcpListener,
    identity: &DeviceIdentity,
    attempts: &mut AttemptLimit,
    now: SystemTime,
) -> Result<PairingOffer, PairingSessionError> {
    let config = pairing_server_config(identity)?;
    let (stream, peer) = listener.accept()?;
    attempts.record(&peer.ip().to_string(), now)?;
    let stream = bound(stream)?;
    let conn = rustls::ServerConnection::new(Arc::new(config)).map_err(PairingSessionError::Tls)?;
    finish(conn, stream, identity)
}

/// Connects to `peer` and runs one pairing attempt to the code exchange.
///
/// The client cannot throttle itself — the limit belongs to the listening
/// side — so this never retries: one attempt, reported or refused.
pub fn pair_as_client(
    peer: SocketAddr,
    identity: &DeviceIdentity,
) -> Result<PairingOffer, PairingSessionError> {
    let config = pairing_client_config(identity)?;
    let stream = TcpStream::connect_timeout(&peer, PAIRING_TIMEOUT)?;
    let stream = bound(stream)?;
    let name = ServerName::try_from(PEER_NAME).map_err(|_| PairingSessionError::Wire("name"))?;
    let conn =
        rustls::ClientConnection::new(Arc::new(config), name).map_err(PairingSessionError::Tls)?;
    finish(conn, stream, identity)
}

/// Applies the pairing timeout to every socket operation, so a stalled peer
/// costs one bounded wait instead of a hung session.
fn bound(stream: TcpStream) -> io::Result<TcpStream> {
    stream.set_read_timeout(Some(PAIRING_TIMEOUT))?;
    stream.set_write_timeout(Some(PAIRING_TIMEOUT))?;
    Ok(stream)
}

/// Steps both roles share once a socket exists: complete the handshake,
/// record the peer certificate, derive the exporter code, swap names. Only
/// connection construction differs between the two roles.
fn finish<C, S>(
    conn: C,
    stream: TcpStream,
    identity: &DeviceIdentity,
) -> Result<PairingOffer, PairingSessionError>
where
    C: DerefMut + Deref<Target = ConnectionCommon<S>>,
    S: SideData,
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
        peer_id,
        peer_name,
        peer_certificate,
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
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(name: &str) -> DeviceIdentity {
        DeviceIdentity::generate(name).expect("test identity")
    }
    /// The property the session exists for: both sides derive the same code
    /// from the TLS exporter, so the human comparing two screens decides the
    /// pairing, and each side records the other's identity and certificate.
    #[test]
    fn both_sides_derive_the_same_code() {
        let server_identity = identity("Desktop");
        let server_id = server_identity.device_id().clone();
        let client_identity = identity("Laptop");
        let client_id = client_identity.device_id().clone();
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let addr = listener.local_addr().expect("listener address");

        let server = std::thread::spawn(move || {
            let mut attempts = AttemptLimit::new(3, Duration::from_secs(60)).expect("limit");
            pair_as_server(
                &listener,
                &server_identity,
                &mut attempts,
                SystemTime::now(),
            )
        });
        let client = pair_as_client(addr, &client_identity).expect("client session");
        let server = server
            .join()
            .expect("server thread")
            .expect("server session");

        assert_eq!(client.code.as_str(), server.code.as_str());
        assert_eq!(client.peer_name, "Desktop");
        assert_eq!(server.peer_name, "Laptop");
        assert_eq!(client.peer_id, server_id);
        assert_eq!(server.peer_id, client_id);
        assert!(!client.peer_certificate.is_empty());
        assert!(!server.peer_certificate.is_empty());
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
