//! mDNS service discovery (`SPEC.md` §5, `SECURITY.md` §5.1, Q-003
//! 2026-12-13).
//!
//! MigrateX devices advertise a `_migratex._tcp.local.` service so other
//! devices on the network can find them without an address. Networks that
//! block multicast fall back to manual connection by IP, which stays
//! available.
//!
//! Discovery finds a device; it never trusts one (`SECURITY.md` §5.2): a
//! found record carries only what the Devices and Discovery pages show —
//! the instance name, an address, and the port — and pairing stays a
//! separate, user-approved step. Found records are plain data: no
//! credentials, no trust, no capability claims.
//!
//! The advertisement uses the daemon's automatic interface addresses
//! (`enable_addr_auto`), so advertising does not need this computer's
//! LAN address. The daemon still knows which addresses it uses:
//! [`Discovery::lan_addresses`] reports them for the Discovery page.
//! The daemon also resolves host-name conflicts itself (RFC 6762 §9);
//! [`Discovery::take_conflicts`] drains those reports so the user sees
//! the renamed device instead of two identical entries.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use mdns_sd::{
    DaemonEvent, DaemonStatus, DnsNameChange, RRType, RecvTimeoutError, RunningState, ScopedIp,
    ServiceDaemon, ServiceEvent, ServiceInfo, instance_name_unescaped,
};

/// The service type every MigrateX device advertises and browses for. The
/// service label `_migratex` stays within the 15-byte cap of RFC 6763 §7.2.
pub const SERVICE_TYPE: &str = "_migratex._tcp.local.";

/// The DNS host name the advertisement uses. `enable_addr_auto` lets the
/// daemon announce the real interface addresses regardless; the daemon
/// resolves host-name conflicts itself (RFC 6762 §9).
const HOST_NAME: &str = "migratex.local.";

/// Why a discovery operation failed.
#[derive(Debug)]
pub enum DiscoveryError {
    /// The mDNS daemon refused an operation (start, register, browse,
    /// stop).
    Daemon(mdns_sd::Error),
    /// The discovery channel ended unexpectedly: the daemon stopped while
    /// a browse was running.
    Disconnected,
    /// The daemon did not answer a status request within its grace
    /// period, so interface data could not be read.
    Unresponsive,
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Daemon(e) => write!(f, "mDNS discovery failed: {e}"),
            Self::Disconnected => write!(f, "the mDNS daemon stopped during the browse"),
            Self::Unresponsive => write!(f, "the mDNS daemon did not answer a status request"),
        }
    }
}

impl std::error::Error for DiscoveryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Daemon(e) => Some(e),
            Self::Disconnected | Self::Unresponsive => None,
        }
    }
}

/// One device found on the network. Never carries trust
/// (`SECURITY.md` §5.2: do not trust devices solely because they were
/// discovered).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundDevice {
    /// The instance name the device advertises: its device name.
    pub instance: String,
    /// An address the device announced. IPv4 is preferred when the device
    /// announced both families.
    pub address: IpAddr,
    /// The port the device's agent listens on.
    pub port: u16,
}

/// The local device's discovery handle: one mDNS daemon thread serving
/// advertisement and browsing. Hold it where the application layer runs;
/// dropping it stops the daemon.
pub struct Discovery {
    daemon: ServiceDaemon,
    /// The daemon's event monitor, watched for name-change reports. The
    /// daemon delivers events best-effort (a full channel drops them),
    /// so [`Discovery::take_conflicts`] drains it on every call.
    monitor: mdns_sd::Receiver<DaemonEvent>,
}

impl Discovery {
    /// Starts the mDNS daemon thread and subscribes to its event
    /// monitor, which reports name conflicts (RFC 6762 §9).
    pub fn new() -> Result<Self, DiscoveryError> {
        let daemon = ServiceDaemon::new().map_err(DiscoveryError::Daemon)?;
        let monitor = daemon.monitor().map_err(DiscoveryError::Daemon)?;
        Ok(Self { daemon, monitor })
    }

    /// Advertises this computer as a MigrateX device named `instance` on
    /// `port`. The instance name is the device's name; dots in it are
    /// escaped by the daemon. The returned guard unregisters the service
    /// when dropped, so the advertisement ends with it.
    pub fn advertise(&self, instance: &str, port: u16) -> Result<Advertisement, DiscoveryError> {
        let info = ServiceInfo::new(SERVICE_TYPE, instance, HOST_NAME, "", port, None)
            .map_err(DiscoveryError::Daemon)?
            .enable_addr_auto();
        self.daemon
            .register(info.clone())
            .map_err(DiscoveryError::Daemon)?;
        Ok(Advertisement {
            daemon: self.daemon.clone(),
            fullname: info.get_fullname().to_string(),
        })
    }

    /// Browses the network for MigrateX devices for up to `timeout`,
    /// skipping our own advertisement when `own_instance` names it. Each
    /// device is reported once, ordered by instance name so results are
    /// deterministic. Devices already in the daemon's cache resolve
    /// quickly; a device that just came online is found within the
    /// timeout.
    pub fn browse(
        &self,
        own_instance: Option<&str>,
        timeout: Duration,
    ) -> Result<Vec<FoundDevice>, DiscoveryError> {
        let receiver = self
            .daemon
            .browse(SERVICE_TYPE)
            .map_err(DiscoveryError::Daemon)?;
        let deadline = Instant::now() + timeout;
        let mut found: HashMap<String, FoundDevice> = HashMap::new();
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match receiver.recv_timeout(remaining) {
                Ok(ServiceEvent::ServiceResolved(info)) => {
                    if let Some(record) = record_from_resolved(&info, own_instance) {
                        found.entry(record.instance.clone()).or_insert(record);
                    }
                }
                // SearchStarted, ServiceFound, ServiceRemoved and
                // SearchStopped carry no address to record.
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return Err(DiscoveryError::Disconnected),
            }
        }
        self.daemon
            .stop_browse(SERVICE_TYPE)
            .map_err(DiscoveryError::Daemon)?;
        let mut devices: Vec<FoundDevice> = found.into_values().collect();
        devices.sort_by(|a, b| a.instance.cmp(&b.instance));
        Ok(devices)
    }

    /// Reports the LAN addresses the daemon's discovery sockets use, as
    /// of when the daemon handled the request: every non-loopback address
    /// of the enabled interfaces, IPv4 before IPv6, each family sorted.
    /// Empty when no usable interface is up. An address can still miss a
    /// recently added interface until the daemon's next interface check.
    pub fn lan_addresses(&self) -> Result<Vec<IpAddr>, DiscoveryError> {
        let receiver = self.daemon.status().map_err(DiscoveryError::Daemon)?;
        let running: RunningState = match receiver.recv_timeout(Duration::from_secs(2)) {
            Ok(DaemonStatus::Running(state)) => state,
            // `DaemonStatus` is `#[non_exhaustive]`: a shutdown or any
            // other status the crate adds means this daemon stopped
            // serving discovery.
            Ok(_) | Err(RecvTimeoutError::Disconnected) => {
                return Err(DiscoveryError::Disconnected);
            }
            Err(RecvTimeoutError::Timeout) => return Err(DiscoveryError::Unresponsive),
        };
        let mut addresses: Vec<IpAddr> = running
            .enabled_intfs()
            .iter()
            .flat_map(|intf| {
                intf.ipv4()
                    .into_iter()
                    .chain(intf.ipv6())
                    .flat_map(|membership| membership.addrs().iter().copied())
            })
            .filter(|addr| !addr.is_loopback())
            .collect();
        addresses.sort();
        addresses.dedup();
        Ok(addresses)
    }

    /// Takes the name-conflict reports (RFC 6762 §9) that arrived since
    /// the last call, draining the daemon's monitor. Reports are
    /// best-effort: the daemon's monitor channel is fixed-size and drops
    /// events when full, so the UI should drain on every pass.
    pub fn take_conflicts(&self) -> Vec<NameConflict> {
        let mut drained = Vec::new();
        while let Ok(event) = self.monitor.try_recv() {
            drained.push(event);
        }
        conflicts_from_events(drained)
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        // Best effort: the daemon thread must not outlive the handle.
        let _ = self.daemon.shutdown();
    }
}

/// A name conflict the daemon resolved (RFC 6762 §9). The daemon renamed
/// this device because another device already used the name; the user
/// should see that, not two identical device entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameConflict {
    /// The instance name the daemon had advertised before the conflict.
    pub original: String,
    /// The name the daemon renamed the advertisement to (RFC 6762 §9:
    /// the conflict suffix). This is the name other devices now see.
    pub renamed_to: String,
    /// What clashed and how the daemon renamed it.
    pub kind: NameConflictKind,
    /// The interface the daemon performed the rename on.
    pub interface: String,
}

/// What kind of name clashed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameConflictKind {
    /// Another device advertised the same service instance name; the
    /// advertisement was renamed.
    ServiceInstance,
    /// Another device used the same DNS host name; the host name was
    /// renamed.
    HostName,
    /// Any other renaming the daemon reports.
    Other,
}

/// Maps a daemon name-change event onto a [`NameConflict`]. The daemon
/// emits `NameChange` only when a conflict resolution renamed a record
/// (RFC 6762 §9), so every such event is a conflict report. Events of
/// other kinds (search lifecycle, announcements) never reach the user
/// and are dropped upstream: they carry nothing the user must act on.
fn conflict_from_change(change: &DnsNameChange) -> NameConflict {
    let kind = match change.rr_type {
        RRType::SRV => NameConflictKind::ServiceInstance,
        RRType::A | RRType::AAAA => NameConflictKind::HostName,
        _ => NameConflictKind::Other,
    };
    NameConflict {
        original: instance_name_unescaped(&change.original),
        renamed_to: instance_name_unescaped(&change.new_name),
        kind,
        interface: change.intf_name.clone(),
    }
}

/// Reduces daemon events to their conflict reports, keeping arrival
/// order. Pure so tests can pin it against real event values.
fn conflicts_from_events(events: Vec<DaemonEvent>) -> Vec<NameConflict> {
    events
        .into_iter()
        .filter_map(|event| match event {
            DaemonEvent::NameChange(change) => Some(conflict_from_change(&change)),
            _ => None,
        })
        .collect()
}

/// The guard for a running advertisement: unregisters the service when
/// dropped, so the device stops being discoverable with it.
pub struct Advertisement {
    daemon: ServiceDaemon,
    fullname: String,
}

impl Drop for Advertisement {
    fn drop(&mut self) {
        // Best effort: a failed unregister leaves a stale record that
        // other devices expire on their own (RFC 6762 TTL).
        let _ = self.daemon.unregister(&self.fullname);
    }
}

/// Maps one resolved mDNS service onto a [`FoundDevice`]. Returns `None`
/// for our own advertisement (skipped by `own_instance`) and for records
/// with no usable address. This is the whole trust-relevant mapping, kept
/// pure so tests can pin it.
fn record_from_resolved(
    info: &mdns_sd::ResolvedService,
    own_instance: Option<&str>,
) -> Option<FoundDevice> {
    let instance = instance_name_unescaped(&info.fullname);
    if Some(instance.as_str()) == own_instance {
        return None;
    }
    let address = pick_address(&info.addresses)?;
    Some(FoundDevice {
        instance,
        address,
        port: info.port,
    })
}

/// Picks the record's address: the first IPv4 if any, otherwise the first
/// address the set holds.
fn pick_address(addresses: &HashSet<ScopedIp>) -> Option<IpAddr> {
    let chosen = addresses
        .iter()
        .find(|ip| matches!(ip, ScopedIp::V4(_)))
        .or_else(|| addresses.iter().next())?;
    Some(chosen.to_ip_addr())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdns_sd::ResolvedService;
    use std::net::Ipv4Addr;

    /// Builds a resolved record the way the daemon delivers it: through the
    /// public `ServiceInfo` API, since `ResolvedService` itself is
    /// `#[non_exhaustive]` and cannot be constructed outside the crate.
    fn resolved_info(instance: &str, address: Ipv4Addr, port: u16) -> ResolvedService {
        ServiceInfo::new(
            SERVICE_TYPE,
            instance,
            "migratex.local.",
            IpAddr::V4(address),
            port,
            None,
        )
        .expect("valid service info")
        .as_resolved_service()
    }

    #[test]
    fn the_service_type_stays_within_the_rfc_6763_label_cap() {
        assert!(SERVICE_TYPE.starts_with('_') && SERVICE_TYPE.ends_with(".local."));
        let label = SERVICE_TYPE
            .trim_start_matches('_')
            .split('.')
            .next()
            .expect("service label");
        assert!(label.len() <= 15, "service label must be 15 bytes or fewer");
    }

    #[test]
    fn a_resolved_service_maps_to_a_found_record() {
        let info = resolved_info("Workstation", Ipv4Addr::new(192, 168, 1, 20), 5_350);
        let record = record_from_resolved(&info, None).expect("record");
        assert_eq!(record.instance, "Workstation");
        assert_eq!(record.address, IpAddr::from([192, 168, 1, 20]));
        assert_eq!(record.port, 5_350);
    }

    #[test]
    fn the_own_advertisement_is_never_reported() {
        let info = resolved_info("This PC", Ipv4Addr::new(192, 168, 1, 5), 5_350);
        assert!(record_from_resolved(&info, Some("This PC")).is_none());
        assert!(record_from_resolved(&info, None).is_some());
    }

    #[test]
    fn a_dot_in_the_instance_name_round_trips_through_the_escaping() {
        let info = resolved_info("L.A. PC", Ipv4Addr::new(192, 168, 1, 7), 5_350);
        assert!(
            info.fullname.contains(r"L\.A\. PC"),
            "the daemon escapes dots in the fullname: {}",
            info.fullname
        );
        let record = record_from_resolved(&info, None).expect("record");
        assert_eq!(record.instance, "L.A. PC", "the readable name is recovered");
    }

    #[test]
    fn a_record_without_addresses_is_skipped() {
        let info = ServiceInfo::new(SERVICE_TYPE, "Headless", "migratex.local.", "", 5_350, None)
            .expect("valid service info")
            .as_resolved_service();
        assert!(
            info.addresses.is_empty(),
            "the empty-ip placeholder gives no addresses"
        );
        assert!(record_from_resolved(&info, None).is_none());
    }

    #[test]
    fn an_ipv4_address_beats_an_ipv6_address() {
        let mut addresses = HashSet::new();
        let iface = mdns_sd::InterfaceId {
            name: "test0".to_string(),
            index: 1,
        };
        addresses.insert(ScopedIp::from(IpAddr::V6(
            "fe80::1".parse().expect("valid address"),
        )));
        addresses.insert(ScopedIp::V4(mdns_sd::ScopedIpV4::new(
            Ipv4Addr::new(192, 168, 1, 30),
            iface,
        )));
        assert_eq!(
            pick_address(&addresses),
            Some(IpAddr::from([192, 168, 1, 30])),
            "IPv4 is preferred over IPv6, whichever order the set iterates"
        );
    }

    /// A real advertisement on this machine's interfaces, found by a peer
    /// daemon in the same process. Fails when the environment blocks
    /// multicast; the failure message says so.
    #[test]
    fn an_advertised_device_is_found_by_a_browsing_peer() {
        let advertiser = Discovery::new().expect("daemon");
        let browser = Discovery::new().expect("daemon");
        let _ad = advertiser
            .advertise("Discovery Test PC", 5_350)
            .expect("advertise");
        let found = browser
            .browse(Some("Never-Matches"), Duration::from_secs(8))
            .expect("browse");
        assert!(
            found.iter().any(|d| d.instance == "Discovery Test PC"),
            "the advertisement was not found (does this environment allow multicast?): {found:?}"
        );
    }

    /// A name-change report as the daemon delivers it: a rename of the
    /// record type it had to change.
    fn name_change(rr_type: RRType) -> DnsNameChange {
        DnsNameChange {
            original: "Conflict Test PC".to_string(),
            new_name: "Conflict Test PC (2)".to_string(),
            rr_type,
            intf_name: "test0".to_string(),
        }
    }

    #[test]
    fn rename_reports_map_by_record_type() {
        let conflicts = conflicts_from_events(vec![
            DaemonEvent::NameChange(name_change(RRType::SRV)),
            DaemonEvent::NameChange(name_change(RRType::A)),
            DaemonEvent::NameChange(name_change(RRType::AAAA)),
            DaemonEvent::NameChange(name_change(RRType::PTR)),
        ]);
        assert_eq!(conflicts.len(), 4, "every rename is a conflict report");
        assert_eq!(conflicts[0].kind, NameConflictKind::ServiceInstance);
        assert_eq!(conflicts[1].kind, NameConflictKind::HostName);
        assert_eq!(conflicts[2].kind, NameConflictKind::HostName);
        assert_eq!(conflicts[3].kind, NameConflictKind::Other);
        for (original, renamed) in conflicts.iter().map(|c| (&c.original, &c.renamed_to)) {
            assert_eq!(original, "Conflict Test PC");
            assert_eq!(renamed, "Conflict Test PC (2)");
            assert_ne!(original, renamed);
        }
        assert!(
            conflicts.iter().all(|c| c.interface == "test0"),
            "the report names the interface the daemon renamed on"
        );
    }

    #[test]
    fn events_without_a_rename_are_not_conflict_reports() {
        let conflicts = conflicts_from_events(vec![
            DaemonEvent::Announce(
                SERVICE_TYPE.to_string(),
                "Neighbor PC._migratex._tcp.local.".to_string(),
            ),
            DaemonEvent::IpAdd(IpAddr::from([192, 168, 1, 9])),
            DaemonEvent::Respond(SERVICE_TYPE.to_string()),
        ]);
        assert!(
            conflicts.is_empty(),
            "search lifecycle and announcement events are not conflicts: {conflicts:?}"
        );
    }

    /// The daemon knows this computer's real LAN addresses.
    #[test]
    fn the_daemon_reports_usable_lan_addresses() {
        let discovery = Discovery::new().expect("daemon");
        let addresses = discovery.lan_addresses().expect("status");
        assert!(
            !addresses.is_empty(),
            "the daemon has no usable interface (does this machine have a LAN address?)"
        );
        assert!(
            addresses.iter().all(|addr| !addr.is_loopback()),
            "loopback addresses are never LAN addresses: {addresses:?}"
        );
        assert!(
            addresses.windows(2).all(|w| w[0] < w[1]),
            "addresses are sorted with IPv4 before IPv6, without duplicates: {addresses:?}"
        );
    }

    /// Two devices advertising the same instance name: the daemon
    /// resolves the clash itself (RFC 6762 §9) and reports the rename.
    /// Both daemons live in this process, on this machine's interfaces.
    /// The first advertisement is given time to announce, so the second
    /// daemon's probe gets an answer; two peers probing simultaneously
    /// never answer each other. The ports differ because identical SRV
    /// rdata is not a conflict under RFC 6762 §9. Fails when the
    /// environment blocks multicast; the failure message says so.
    #[test]
    fn a_clashing_instance_name_is_resolved_and_reported() {
        let first = Discovery::new().expect("daemon");
        let second = Discovery::new().expect("daemon");
        let _ad_first = first
            .advertise("Conflict Test PC", 5_350)
            .expect("advertise");
        // The first daemon must be announced before the second one probes.
        std::thread::sleep(Duration::from_secs(3));
        let _ad_second = second
            .advertise("Conflict Test PC", 5_351)
            .expect("advertise");

        let deadline = Instant::now() + Duration::from_secs(12);
        let mut reported = Vec::new();
        while Instant::now() < deadline && reported.is_empty() {
            for discovery in [&first, &second] {
                reported.extend(discovery.take_conflicts());
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        assert!(
            reported.iter().any(|c| {
                c.original == "Conflict Test PC"
                    && c.kind == NameConflictKind::ServiceInstance
                    && c.renamed_to != c.original
            }),
            "no daemon reported the instance-name conflict (does this \
             environment allow multicast?): {reported:?}"
        );
    }
}
