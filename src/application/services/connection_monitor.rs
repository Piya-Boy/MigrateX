//! Which paired devices are reachable now (roadmap item 4). A round probes every paired
//! device with an address on a worker thread, over the pinned TLS handshake
//! (`infrastructure::networking::presence`), and the caller takes the results without
//! blocking. Only that handshake sets a device Online: a discovery announcement is
//! unauthenticated and at most says where to look. A device that cannot be probed (not
//! paired, no address, or an id that is no certificate fingerprint, as a device entered
//! by hand has) is Offline.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::Duration;

use rustls::ClientConfig;

use crate::application::services::device_registry::{DeviceRegistry, RegisteredDevice};
use crate::domain::entities::device::{ConnectionStatus, DeviceId, TrustState};
use crate::infrastructure::networking::presence::{PRESENCE_PORT, PRESENCE_TIMEOUT, probe};
use crate::infrastructure::networking::secure_channel::client_config;
use crate::infrastructure::security::device_identity::DeviceIdentity;

/// Hex digits of a SHA-256 certificate fingerprint, which is what a paired device's id is.
pub const FINGERPRINT_LEN: usize = 64;

/// Where to probe one paired device.
struct Target {
    id: DeviceId,
    address: SocketAddr,
    config: Arc<ClientConfig>,
}

/// A round under way: the devices being probed, and where their results arrive.
struct Round {
    probed: Vec<DeviceId>,
    results: Receiver<Vec<(DeviceId, ConnectionStatus)>>,
}

/// Probes paired devices, one round at a time.
pub struct ConnectionMonitor {
    port: u16,
    timeout: Duration,
    round: Option<Round>,
}

impl Default for ConnectionMonitor {
    fn default() -> Self {
        Self::new(PRESENCE_PORT, PRESENCE_TIMEOUT)
    }
}

impl ConnectionMonitor {
    pub fn new(port: u16, timeout: Duration) -> Self {
        Self {
            port,
            timeout,
            round: None,
        }
    }

    /// Starts a round over `registry`'s devices, and sets the ones that cannot be probed
    /// Offline at once. `address` gives the address to try for a device; without one the
    /// registry's own is used. Returns `false`, changing nothing, while a round runs.
    pub fn start(
        &mut self,
        registry: &mut DeviceRegistry,
        identity: &DeviceIdentity,
        address: impl Fn(&RegisteredDevice) -> Option<Ipv4Addr>,
    ) -> bool {
        if self.round.is_some() {
            return false;
        }
        let mut targets = Vec::new();
        let mut unreachable = Vec::new();
        // The first device is this computer.
        for registered in registry.devices().iter().skip(1) {
            let id = &registered.device.id;
            let paired = registered.device.trust == TrustState::Trusted
                && id.as_str().len() == FINGERPRINT_LEN
                && id.as_str().bytes().all(|b| b.is_ascii_hexdigit());
            let target = address(registered)
                .or(registered.address)
                .filter(|_| paired)
                .and_then(|ip| {
                    Some(Target {
                        id: id.clone(),
                        address: SocketAddr::from((ip, self.port)),
                        config: Arc::new(client_config(identity, id).ok()?),
                    })
                });
            match target {
                Some(target) => targets.push(target),
                None => unreachable.push(id.clone()),
            }
        }
        for id in unreachable {
            // Read from the registry just above, so it is there.
            let _ = registry.set_status(&id, ConnectionStatus::Offline);
        }
        let probed = targets.iter().map(|t| t.id.clone()).collect();
        let (sender, results) = channel();
        let timeout = self.timeout;
        // A worker that cannot start drops the sender, and `poll` ends the round.
        let _ = thread::Builder::new()
            .name("connection-monitor".to_owned())
            .spawn(move || {
                // Side by side: a round lasts one timeout, however many are away.
                let found = thread::scope(|scope| {
                    let probes: Vec<_> = targets
                        .into_iter()
                        .map(|t| {
                            let id = t.id.clone();
                            (id, scope.spawn(move || probe(t.address, t.config, timeout)))
                        })
                        .collect();
                    probes
                        .into_iter()
                        .map(|(id, probe)| {
                            let status = match probe.join() {
                                Ok(Ok(())) => ConnectionStatus::Online,
                                _ => ConnectionStatus::Offline,
                            };
                            (id, status)
                        })
                        .collect()
                });
                // Nobody is left to tell when the monitor was dropped.
                let _ = sender.send(found);
            });
        self.round = Some(Round { probed, results });
        true
    }

    /// Records a finished round in `registry`; `false` while it runs or when none does.
    /// A round that died (its worker could not start, or panicked) leaves every device it
    /// was probing Offline. A device removed since the round started is ignored.
    pub fn poll(&mut self, registry: &mut DeviceRegistry) -> bool {
        let Some(round) = &self.round else {
            return false;
        };
        let found = match round.results.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => round
                .probed
                .iter()
                .map(|id| (id.clone(), ConnectionStatus::Offline))
                .collect(),
        };
        self.round = None;
        for (id, status) in found {
            let _ = registry.set_status(&id, status);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::time::Instant;

    use super::*;
    use crate::domain::entities::device::{Device, DeviceRole};
    use crate::infrastructure::networking::presence::Responder;
    use crate::infrastructure::networking::secure_channel::server_config;

    const TIMEOUT: Duration = Duration::from_secs(5);

    fn identity(name: &str) -> DeviceIdentity {
        DeviceIdentity::generate(name).expect("test identity")
    }

    fn stored(id: &DeviceId, trust: TrustState, address: Option<Ipv4Addr>) -> RegisteredDevice {
        RegisteredDevice {
            device: Device {
                id: id.clone(),
                name: "Peer".to_owned(),
                role: DeviceRole::Destination,
                // As a stored file may claim.
                status: ConnectionStatus::Online,
                trust,
            },
            address,
            connection: None,
            capabilities: None,
        }
    }

    fn status(registry: &DeviceRegistry, id: &DeviceId) -> ConnectionStatus {
        registry.get(id).expect("registered").device.status
    }

    fn finish(monitor: &mut ConnectionMonitor, registry: &mut DeviceRegistry) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !monitor.poll(registry) {
            assert!(Instant::now() < deadline, "the round never ended");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_round_reports_only_the_paired_device_that_answers() {
        let (own, paired, manual_like) = (identity("Me"), identity("Desk"), identity("Away"));
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().expect("address").port();
        let config = server_config(&paired, &[own.device_id().clone()]).expect("server");
        let _responder = Responder::start(listener, Arc::new(config), TIMEOUT).expect("responder");

        let manual = DeviceId::new("manual-1").expect("id");
        let untrusted = identity("Stranger").device_id().clone();
        let mut registry = DeviceRegistry::new("Me", None);
        let here = Some(Ipv4Addr::LOCALHOST);
        registry
            .load_stored(
                vec![
                    stored(paired.device_id(), TrustState::Trusted, here),
                    // Nothing answers as this one: the responder is another device.
                    stored(manual_like.device_id(), TrustState::Trusted, here),
                    stored(&manual, TrustState::Trusted, here),
                    stored(&untrusted, TrustState::Untrusted, here),
                ],
                2,
            )
            .expect("load");
        for id in [paired.device_id(), &manual, &untrusted] {
            assert_eq!(
                status(&registry, id),
                ConnectionStatus::Offline,
                "a stored Online does not count"
            );
        }
        for id in [&manual, &untrusted] {
            registry
                .set_status(id, ConnectionStatus::Online)
                .expect("set");
        }

        let mut monitor = ConnectionMonitor::new(port, TIMEOUT);
        assert!(monitor.start(&mut registry, &own, |_| None));
        assert_eq!(status(&registry, &manual), ConnectionStatus::Offline);
        assert_eq!(status(&registry, &untrusted), ConnectionStatus::Offline);
        assert!(
            !monitor.start(&mut registry, &own, |_| None),
            "one at a time"
        );
        finish(&mut monitor, &mut registry);
        assert_eq!(
            status(&registry, paired.device_id()),
            ConnectionStatus::Online
        );
        assert_eq!(
            status(&registry, manual_like.device_id()),
            ConnectionStatus::Offline
        );
        assert!(!monitor.poll(&mut registry), "nothing is running");

        // The address to try can come from discovery; the handshake still decides.
        let elsewhere = Ipv4Addr::new(127, 0, 0, 2);
        assert!(monitor.start(&mut registry, &own, |_| Some(elsewhere)));
        finish(&mut monitor, &mut registry);
        assert_eq!(
            status(&registry, paired.device_id()),
            ConnectionStatus::Offline
        );
    }

    #[test]
    fn a_round_that_died_leaves_its_devices_offline() {
        let peer = identity("Desk");
        let mut registry = DeviceRegistry::new("Me", None);
        registry
            .load_stored(vec![stored(peer.device_id(), TrustState::Trusted, None)], 1)
            .expect("load");
        registry
            .set_status(peer.device_id(), ConnectionStatus::Online)
            .expect("set");
        let mut monitor = ConnectionMonitor::default();
        let (sender, results) = channel();
        drop(sender);
        monitor.round = Some(Round {
            probed: vec![peer.device_id().clone()],
            results,
        });
        assert!(monitor.poll(&mut registry));
        assert_eq!(
            status(&registry, peer.device_id()),
            ConnectionStatus::Offline
        );
    }
}
