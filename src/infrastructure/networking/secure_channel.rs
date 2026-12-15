//! TLS 1.3 channels whose only trust decision is a pinned device-certificate
//! fingerprint (`SECURITY.md` §5.2, Q-003 2026-12-13).
//!
//! A pairing or transfer session runs over these configurations: the client
//! pins the fingerprint of the exact device it intends to reach, the server
//! accepts only the fingerprints of devices the user has paired. A peer trusts
//! a certificate only when its SHA-256 fingerprint matches a pinned
//! [`DeviceId`] — no public CAs, no chains, no name checks. MigrateX therefore
//! never runs an unprotected channel: rustls refuses to build anything but
//! TLS 1.3 here.
//!
//! The local device's own identity is refused as a peer: a device cannot pair
//! or connect to itself, and a caller that hands in its own [`DeviceId`]
//! instead of the peer's gets an error before any bytes are written.
//!
//! Code guessing against a live pairing window is throttled with
//! [`AttemptLimit`] (the primitive lives in `security::pairing`, next to the
//! code it protects).
//!
//! The pairing session slice builds the actual sockets and protocol on top of
//! these configurations.

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, Error, SignatureScheme};

use crate::domain::entities::device::DeviceId;
use crate::infrastructure::security::device_identity::{DeviceIdentity, fingerprint_hex};

/// Why a secure channel could not be configured.
#[derive(Debug)]
pub enum SecureChannelError {
    /// rustls rejected the configuration (key/cert mismatch, protocol versions).
    Configuration(Error),
    /// The caller tried to use the local device's own identity as a peer.
    /// A device never pairs or connects to itself.
    OwnIdentity,
}

impl std::fmt::Display for SecureChannelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Configuration(e) => write!(f, "secure channel configuration failed: {e}"),
            Self::OwnIdentity => {
                write!(f, "the local device's own identity cannot be a peer")
            }
        }
    }
}

impl std::error::Error for SecureChannelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Configuration(e) => Some(e),
            Self::OwnIdentity => None,
        }
    }
}

/// The rustls ring provider. `ring` is the vetted crypto stack for MigrateX
/// (`SECURITY.md` §6); the ML-KEM hybrid rustls prefers is not required for
/// peer-to-peer transfer and `aws-lc-rs` is not on the dependency allowlist.
#[expect(
    deprecated,
    reason = "rustls deprecates ring only in favor of aws-lc-rs (ML-KEM), which MigrateX does not need"
)]
pub(crate) fn default_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// Client configuration for a session with one specific paired device: the
/// peer's certificate must hash to `pinned_peer`, and our own device identity
/// is presented for mutual authentication.
pub fn client_config(
    identity: &DeviceIdentity,
    pinned_peer: &DeviceId,
) -> Result<rustls::ClientConfig, SecureChannelError> {
    if pinned_peer == identity.device_id() {
        return Err(SecureChannelError::OwnIdentity);
    }
    let provider = Arc::new(default_provider());
    let verifier = PinnedServerVerifier {
        pinned: pinned_peer.clone(),
        algs: provider.signature_verification_algorithms,
    };
    // `dangerous()` is used because there is no public CA to consult: the
    // pinned fingerprint of the peer's certificate is the whole trust decision
    // (`SECURITY.md` §5.2). The custom verifier still verifies every handshake
    // signature against the presented certificate.
    rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(SecureChannelError::Configuration)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_client_auth_cert(
            vec![CertificateDer::from(identity.certificate_der().to_vec())],
            key_der(identity),
        )
        .map_err(SecureChannelError::Configuration)
}

/// Server configuration for a session that accepts only `trusted_devices`:
/// each must have completed pairing, so its fingerprint is in the trust store.
pub fn server_config(
    identity: &DeviceIdentity,
    trusted_devices: &[DeviceId],
) -> Result<rustls::ServerConfig, SecureChannelError> {
    if trusted_devices.iter().any(|id| id == identity.device_id()) {
        return Err(SecureChannelError::OwnIdentity);
    }
    let provider = Arc::new(default_provider());
    let verifier = PinnedClientVerifier {
        trusted: trusted_devices.to_vec(),
        algs: provider.signature_verification_algorithms,
    };
    rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(SecureChannelError::Configuration)?
        .with_client_cert_verifier(Arc::new(verifier))
        .with_single_cert(
            vec![CertificateDer::from(identity.certificate_der().to_vec())],
            key_der(identity),
        )
        .map_err(SecureChannelError::Configuration)
}

fn key_der(identity: &DeviceIdentity) -> PrivateKeyDer<'static> {
    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.private_key_pkcs8()))
}

/// Client-side verifier: the server's certificate is accepted only when it
/// hashes to the pinned peer [`DeviceId`]. Nothing else is consulted —
/// intermediates, server name and time are irrelevant for a self-signed
/// certificate whose exact bytes were pinned at pairing.
#[derive(Debug)]
struct PinnedServerVerifier {
    pinned: DeviceId,
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinnedServerVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if fingerprint_hex(end_entity) == self.pinned.as_str() {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(Error::General(
                "peer certificate is not the pinned device certificate".into(),
            ))
        }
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

/// Server-side verifier: the client's certificate is accepted only when it
/// hashes to a trusted (paired) [`DeviceId`]. Client authentication is
/// mandatory, so an anonymous peer never reaches the protocol.
#[derive(Debug)]
struct PinnedClientVerifier {
    trusted: Vec<DeviceId>,
    algs: WebPkiSupportedAlgorithms,
}

impl ClientCertVerifier for PinnedClientVerifier {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        // No CA names are advertised: trust is a pinned fingerprint of the
        // exact certificate, not a name under an issuer.
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        let pinned = fingerprint_hex(end_entity);
        if self.trusted.iter().any(|id| id.as_str() == pinned) {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(Error::General(
                "peer certificate is not a paired device certificate".into(),
            ))
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::{ClientConnection, Connection, ProtocolVersion, ServerConnection};
    use std::collections::VecDeque;
    use std::io::{self, Read, Write};
    use std::time::{Duration, Instant};

    /// A whole handshake must settle within this long, so a broken exchange
    /// can never hang the test.
    const DEADLINE: Duration = Duration::from_secs(10);

    const PING: &[u8] = b"ping-over-tls";
    const PONG: &[u8] = b"pong-over-tls";

    /// Non-blocking in-memory byte pipe, one direction. Reads return
    /// `WouldBlock` while the peer has sent nothing, so a single thread can
    /// pump both sides of a handshake in alternation.
    struct Duplex {
        inbox: VecDeque<u8>,
        peer: VecDeque<u8>,
    }

    impl Duplex {
        /// Push straight into the peer's inbox (the peer is only reachable
        /// from this thread, so the pump moves bytes itself).
        fn feed_peer(&mut self, peer: &mut Duplex) {
            peer.inbox.extend(self.peer.drain(..));
        }
    }

    impl Read for Duplex {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            let n = self.inbox.len().min(buf.len());
            for (slot, byte) in buf.iter_mut().zip(self.inbox.drain(..n)) {
                *slot = byte;
            }
            if n == 0 {
                // Not an error for rustls: `read_tls` maps `WouldBlock` to
                // "nothing new", and `complete_io` pauses on it.
                Err(io::ErrorKind::WouldBlock.into())
            } else {
                Ok(n)
            }
        }
    }

    impl Write for Duplex {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.peer.extend(buf.iter().copied());
            Ok(buf.len())
        }

        /// rustls fragments one record per chunk; a real socket writes them
        /// all, and so must the pipe — otherwise a queued fatal alert after a
        /// first chunk never reaches the peer.
        fn write_vectored(&mut self, bufs: &[io::IoSlice<'_>]) -> io::Result<usize> {
            let mut total = 0;
            for buf in bufs {
                self.peer.extend(buf.iter().copied());
                total += buf.len();
            }
            Ok(total)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn duplex_pair() -> (Duplex, Duplex) {
        (
            Duplex {
                inbox: VecDeque::new(),
                peer: VecDeque::new(),
            },
            Duplex {
                inbox: VecDeque::new(),
                peer: VecDeque::new(),
            },
        )
    }

    /// Run both sides of a handshake to completion on this thread, alternating
    /// pumps. Returns the first error either side raised, if any. `complete_io`
    /// flushes a queued fatal alert before surfacing the verifier error, so
    /// the peer fails fast instead of spinning on `WouldBlock`.
    fn handshake(
        client: &mut Connection,
        server: &mut Connection,
        cs: &mut Duplex,
        ss: &mut Duplex,
    ) -> (io::Result<()>, io::Result<()>) {
        let deadline = Instant::now() + DEADLINE;
        let (mut c_err, mut s_err) = (Ok(()), Ok(()));
        loop {
            if Instant::now() >= deadline {
                panic!("handshake did not settle within {DEADLINE:?}");
            }
            if c_err.is_ok() {
                match client.complete_io(cs) {
                    Ok(_) => {}
                    // Blocked on the peer's next record: not a failure, the
                    // cross-feed below delivers it. A finished side blocks on
                    // read forever and stays finished.
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => c_err = Err(e),
                }
            }
            if s_err.is_ok() {
                match server.complete_io(ss) {
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => s_err = Err(e),
                }
            }
            cs.feed_peer(ss);
            ss.feed_peer(cs);
            let c_done = c_err.is_err() || !client.is_handshaking();
            let s_done = s_err.is_err() || !server.is_handshaking();
            if c_done && s_done {
                break;
            }
        }
        (c_err, s_err)
    }

    fn peers() -> (DeviceIdentity, DeviceIdentity) {
        let a = DeviceIdentity::generate("pairing-test-a").expect("identity");
        let b = DeviceIdentity::generate("pairing-test-b").expect("identity");
        (a, b)
    }

    /// Name presented to rustls. The pinned-fingerprint verifier ignores it,
    /// but the API requires one.
    const TEST_PEER_NAME: &str = "migratex.pairing.test";

    fn server_name() -> ServerName<'static> {
        ServerName::try_from(TEST_PEER_NAME.to_string()).expect("valid DNS name")
    }

    fn client_conn(a: &DeviceIdentity, pinned: &DeviceId) -> Connection {
        Connection::from(
            ClientConnection::new(
                Arc::new(client_config(a, pinned).expect("client config")),
                server_name(),
            )
            .expect("client connection"),
        )
    }

    fn server_conn(b: &DeviceIdentity, trusted: &[DeviceId]) -> Connection {
        Connection::from(
            ServerConnection::new(Arc::new(server_config(b, trusted).expect("server config")))
                .expect("server connection"),
        )
    }

    /// Pull `want` decrypted bytes from `conn`'s peer, driving the TLS record
    /// layer manually: each pass reads one record, processes it, then drains
    /// the plaintext. `Reader::read` returns `WouldBlock` when nothing is
    /// buffered, which ends the inner drain.
    fn receive(conn: &mut Connection, stream: &mut Duplex, want: usize) -> io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(want);
        let mut buf = [0u8; 4096];
        while out.len() < want {
            conn.read_tls(stream)?;
            conn.process_new_packets()
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            while out.len() < want {
                match conn.reader().read(&mut buf) {
                    Ok(n) if n > 0 => out.extend_from_slice(&buf[..n]),
                    Ok(_) => break,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(out)
    }

    #[test]
    fn paired_devices_establish_a_tls13_channel() {
        let (a, b) = peers();
        let (mut client, mut server) = (
            client_conn(&a, b.device_id()),
            server_conn(&b, &[a.device_id().clone()]),
        );
        let (mut cs, mut ss) = duplex_pair();
        let (client_out, server_out) = handshake(&mut client, &mut server, &mut cs, &mut ss);
        client_out.expect("client handshake");
        server_out.expect("server handshake");
    }

    #[test]
    fn the_negotiated_version_is_tls13_and_each_side_pins_the_other() {
        let (a, b) = peers();
        let (mut client, mut server) = (
            client_conn(&a, b.device_id()),
            server_conn(&b, &[a.device_id().clone()]),
        );
        let (mut cs, mut ss) = duplex_pair();
        let (client_out, server_out) = handshake(&mut client, &mut server, &mut cs, &mut ss);
        client_out.expect("client handshake");
        server_out.expect("server handshake");

        assert_eq!(
            client.protocol_version(),
            Some(ProtocolVersion::TLSv1_3),
            "only TLS 1.3 is offered"
        );
        let seen_by_client = client.peer_certificates().expect("server certificate");
        assert_eq!(
            fingerprint_hex(seen_by_client[0].as_ref()),
            b.device_id().as_str()
        );
        let seen_by_server = server.peer_certificates().expect("client certificate");
        assert_eq!(
            fingerprint_hex(seen_by_server[0].as_ref()),
            a.device_id().as_str()
        );
    }

    #[test]
    fn encrypted_data_flows_both_ways_after_handshake() {
        let (a, b) = peers();
        let (mut client, mut server) = (
            client_conn(&a, b.device_id()),
            server_conn(&b, &[a.device_id().clone()]),
        );
        let (mut cs, mut ss) = duplex_pair();
        let (client_out, server_out) = handshake(&mut client, &mut server, &mut cs, &mut ss);
        client_out.expect("client handshake");
        server_out.expect("server handshake");

        client.writer().write_all(PING).expect("write ping");
        while client.wants_write() {
            client.write_tls(&mut cs).expect("flush ping record");
        }
        cs.feed_peer(&mut ss);
        assert_eq!(
            receive(&mut server, &mut ss, PING.len()).expect("receive ping"),
            PING
        );

        server.writer().write_all(PONG).expect("write pong");
        while server.wants_write() {
            server.write_tls(&mut ss).expect("flush pong record");
        }
        ss.feed_peer(&mut cs);
        assert_eq!(
            receive(&mut client, &mut cs, PONG.len()).expect("receive pong"),
            PONG
        );
    }

    #[test]
    fn a_client_pinning_the_wrong_device_is_refused() {
        let (a, b) = peers();
        let stranger = DeviceIdentity::generate("stranger-device").expect("identity");
        let mut client = client_conn(&a, stranger.device_id());
        let mut server = server_conn(&b, &[a.device_id().clone()]);
        let (mut cs, mut ss) = duplex_pair();
        let (client_out, server_out) = handshake(&mut client, &mut server, &mut cs, &mut ss);
        // The client aborts on the foreign certificate; the server sees the
        // client's fatal alert.
        client_out.expect_err("client must refuse the stranger's certificate");
        server_out.expect_err("server must fail on the client's alert");
    }

    #[test]
    fn an_unpaired_client_is_refused_by_the_server() {
        let (a, b) = peers();
        let mut client = client_conn(&a, b.device_id());
        // The server side has an empty trust store.
        let mut server = server_conn(&b, &[]);
        let (mut cs, mut ss) = duplex_pair();
        let (client_out, server_out) = handshake(&mut client, &mut server, &mut cs, &mut ss);
        // The server rejects the untrusted certificate and sends a fatal alert
        // before failing.
        server_out.expect_err("server must refuse the unpaired client");
        // The client's own side of the handshake completed; it fails only when
        // it processes the alert.
        client_out.expect("client handshake completes before the alert");
        client.read_tls(&mut cs).expect("read the fatal alert");
        assert!(
            client.process_new_packets().is_err(),
            "the client must reject the fatal alert"
        );
    }

    #[test]
    fn the_local_identity_is_refused_at_configuration_time() {
        let (a, b) = peers();
        assert!(
            matches!(
                client_config(&a, a.device_id()),
                Err(SecureChannelError::OwnIdentity)
            ),
            "a device must not pin itself as its peer"
        );
        assert!(matches!(
            server_config(&a, &[a.device_id().clone(), b.device_id().clone()]),
            Err(SecureChannelError::OwnIdentity)
        ));
    }
}
