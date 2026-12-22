//! The workspace's discovery backing (`ROADMAP.md` item 4, discovery wiring):
//! advertising this computer and scanning for MigrateX devices on the LAN.
//!
//! The service owns one long-lived [`Discovery`] daemon for this computer's
//! advertisement and its name-conflict monitor. Every scan runs on its own
//! short-lived daemon in a worker thread, so a slow browse never blocks
//! rendering: [`DiscoveryService::start_scan`] hands the browse to the thread
//! and [`DiscoveryService::poll`] collects the result when it is done. A
//! finished but unpollled scan is dropped by the next [`DiscoveryService::start_scan`]:
//! the workspace shows the latest scan, and the UI's `advance` polls every
//! pass, so a finished scan's results surface within one frame.
//!
//! Found devices are infrastructure records: an instance name, an address and
//! a port. They carry no trust (`SECURITY.md` §5.2: devices are not trusted
//! because they were discovered) and no compatibility claims — the pairing
//! session and the agent handshake fill those in later (roadmap item 4).
//! An instance the user ignores stays ignored for this session's scans.

use std::collections::HashSet;
use std::fmt;
use std::net::IpAddr;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::infrastructure::networking::discovery::{
    Advertisement, Discovery, DiscoveryError, FoundDevice, NameConflict, NameConflictKind,
};
use crate::infrastructure::networking::pairing_session::PAIRING_PORT;

/// Why a discovery-service operation failed.
#[derive(Debug)]
pub enum DiscoveryServiceError {
    /// A scan is already running; one scan at a time.
    ScanRunning,
    /// The mDNS daemon refused an operation.
    Discovery(DiscoveryError),
    /// A scan worker thread panicked. The next scan rebuilds the scan
    /// daemon; the advertisement daemon was never in the thread.
    Thread(String),
}

impl fmt::Display for DiscoveryServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ScanRunning => f.write_str("a scan is already running"),
            Self::Discovery(e) => write!(f, "{e}"),
            Self::Thread(why) => write!(f, "the scan worker failed: {why}"),
        }
    }
}

impl std::error::Error for DiscoveryServiceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Discovery(e) => Some(e),
            _ => None,
        }
    }
}

impl From<DiscoveryError> for DiscoveryServiceError {
    fn from(e: DiscoveryError) -> Self {
        Self::Discovery(e)
    }
}

/// What [`DiscoveryService::poll`] collected since the last call.
#[derive(Debug, Default)]
pub struct ScanPoll {
    /// The finished scan's found devices, minus ignored instances. Empty
    /// while a scan is still running or after its result was delivered.
    pub found: Vec<FoundDevice>,
    /// The failed scan's error, delivered exactly once. `None` when the
    /// scan succeeded or nothing finished since the last poll.
    pub error: Option<DiscoveryServiceError>,
}

/// One running scan: a worker thread browsing on its own daemon.
struct Scan {
    worker: JoinHandle<Result<Vec<FoundDevice>, DiscoveryServiceError>>,
}

/// The scan a workspace runs: [`DiscoveryService`], or a test's stand-in.
pub trait DeviceScan {
    /// Starts a scan of up to `timeout`. This computer's own announcement is left out
    /// while it has one; otherwise a host under its name is another device.
    fn start(&mut self, timeout: Duration) -> Result<(), DiscoveryServiceError>;

    /// The result of a started scan, once, when it has finished.
    fn finished(&mut self) -> Option<Result<Vec<FoundDevice>, DiscoveryServiceError>>;

    /// Leaves the instance `name` out of this session's scans.
    fn ignore(&mut self, instance: &str);

    /// Announces this computer as `name` on the pairing port, or stops (`None`).
    fn announce(&mut self, name: Option<&str>) -> Result<(), DiscoveryServiceError>;

    /// The name this computer is announced under now: the network changes one another
    /// device already holds. `None` while it is not announced.
    fn announced_as(&mut self) -> Option<String>;
}

impl DeviceScan for DiscoveryService {
    fn start(&mut self, timeout: Duration) -> Result<(), DiscoveryServiceError> {
        self.follow_renames();
        self.own = self.announced.iter().cloned().collect();
        self.start_scan(None, timeout)
    }

    fn finished(&mut self) -> Option<Result<Vec<FoundDevice>, DiscoveryServiceError>> {
        self.scan.as_ref()?;
        if self.is_scanning() {
            return None;
        }
        let poll = self.poll();
        Some(poll.error.map_or(Ok(poll.found), Err))
    }

    fn ignore(&mut self, instance: &str) {
        DiscoveryService::ignore(self, instance);
    }

    fn announce(&mut self, name: Option<&str>) -> Result<(), DiscoveryServiceError> {
        match name {
            Some(name) => {
                self.advertise(name, PAIRING_PORT)?;
                self.announced = Some(name.to_owned());
                self.own.insert(name.to_owned());
            }
            None => {
                self.stop_advertising();
                self.announced = None;
            }
        }
        Ok(())
    }

    fn announced_as(&mut self) -> Option<String> {
        self.follow_renames();
        self.announced.clone()
    }
}

/// The daemon renames an announcement whose name another device holds: that name is
/// theirs, and the new one is this computer's.
fn renamed(
    own: &mut HashSet<String>,
    announced: &mut Option<String>,
    conflicts: Vec<NameConflict>,
) {
    for conflict in conflicts {
        if conflict.kind == NameConflictKind::ServiceInstance && own.remove(&conflict.original) {
            if announced.as_deref() == Some(conflict.original.as_str()) {
                *announced = Some(conflict.renamed_to.clone());
            }
            own.insert(conflict.renamed_to);
        }
    }
}

/// Advertising and scanning for MigrateX devices on the LAN.
pub struct DiscoveryService {
    /// This computer's advertisement guard; dropping it unregisters.
    advertisement: Option<Advertisement>,
    /// The name it is announced under.
    announced: Option<String>,
    /// The names it was announced under during the scan under way, left out of the
    /// result: the announcement can start, or be renamed, after the scan did.
    own: HashSet<String>,
    /// The running scan, if any.
    scan: Option<Scan>,
    /// Instance names the user ignored. Ignored for this session only:
    /// a new session discovers the device again.
    ignored: HashSet<String>,
    /// This computer's daemon: the advertisement lives here, and the
    /// conflict monitor. It is never moved into a scan thread. Last, so that the advertisement
    /// unregisters before the daemon shuts down.
    discovery: Discovery,
}

impl DiscoveryService {
    /// Starts this computer's mDNS daemon.
    pub fn new() -> Result<Self, DiscoveryServiceError> {
        Ok(Self {
            discovery: Discovery::new()?,
            advertisement: None,
            announced: None,
            own: HashSet::new(),
            scan: None,
            ignored: HashSet::new(),
        })
    }

    /// Advertises this computer as a MigrateX device named `instance` on
    /// `port`. A previous advertisement is replaced. The instance name is
    /// the device's name.
    pub fn advertise(&mut self, instance: &str, port: u16) -> Result<(), DiscoveryServiceError> {
        self.advertisement = Some(self.discovery.advertise(instance, port)?);
        Ok(())
    }

    /// Stops advertising this computer.
    pub fn stop_advertising(&mut self) {
        self.advertisement = None;
    }

    /// Whether this computer is currently advertised.
    pub fn is_advertising(&self) -> bool {
        self.advertisement.is_some()
    }

    /// Browses the network for MigrateX devices for up to `timeout` on a
    /// worker thread, skipping the device named `own_instance` (this
    /// computer's advertisement, when advertising). A finished but unpollled
    /// scan is dropped. Refused while a scan is still running.
    pub fn start_scan(
        &mut self,
        own_instance: Option<&str>,
        timeout: Duration,
    ) -> Result<(), DiscoveryServiceError> {
        if self.is_scanning() {
            return Err(DiscoveryServiceError::ScanRunning);
        }
        // The old scan's result is dropped unpolled: the next scan replaces it.
        self.scan = None;
        let own = own_instance.map(str::to_string);
        self.scan = Some(Scan {
            worker: std::thread::Builder::new()
                .name("discovery-scan".into())
                .spawn(move || {
                    Discovery::new()?
                        .browse(own.as_deref(), timeout)
                        .map_err(Into::into)
                })
                .map_err(|e| DiscoveryServiceError::Thread(e.to_string()))?,
        });
        Ok(())
    }

    fn follow_renames(&mut self) {
        let conflicts = self.take_conflicts();
        renamed(&mut self.own, &mut self.announced, conflicts);
    }

    /// Whether a scan is still running.
    pub fn is_scanning(&self) -> bool {
        self.scan
            .as_ref()
            .is_some_and(|scan| !scan.worker.is_finished())
    }

    /// Collects what finished since the last call.
    pub fn poll(&mut self) -> ScanPoll {
        let Some(scan) = self.scan.take_if(|scan| scan.worker.is_finished()) else {
            return ScanPoll::default();
        };
        self.follow_renames();
        match scan.worker.join() {
            Ok(Ok(mut found)) => {
                found.retain(|d| {
                    !self.ignored.contains(&d.instance) && !self.own.contains(&d.instance)
                });
                ScanPoll { found, error: None }
            }
            Ok(Err(e)) => ScanPoll {
                found: Vec::new(),
                error: Some(e),
            },
            Err(panic) => ScanPoll {
                found: Vec::new(),
                error: Some(DiscoveryServiceError::Thread(
                    panic
                        .downcast_ref::<&str>()
                        .map(|s| (*s).to_string())
                        .or_else(|| panic.downcast_ref::<String>().cloned())
                        .unwrap_or_else(|| "unknown panic".to_string()),
                )),
            },
        }
    }

    /// Ignores the instance `name` for this session's scans.
    pub fn ignore(&mut self, instance: &str) {
        self.ignored.insert(instance.to_string());
    }

    /// Takes this computer's name-conflict reports (RFC 6762 §9) since the
    /// last call. Reports are best-effort and drain on every call.
    pub fn take_conflicts(&mut self) -> Vec<NameConflict> {
        self.discovery.take_conflicts()
    }

    /// Reports the LAN addresses discovery uses, for the workspace's
    /// connection display.
    pub fn lan_addresses(&self) -> Result<Vec<IpAddr>, DiscoveryServiceError> {
        Ok(self.discovery.lan_addresses()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::networking::discovery::Discovery;

    const SCAN_TIMEOUT: Duration = Duration::from_secs(8);
    /// Scans see every advertisement on this machine's interfaces —
    /// including the other tests' (they run in parallel). Waits must
    /// outlast the scan's own browse timeout.
    const WAIT_TIMEOUT: Duration = Duration::from_secs(30);

    /// Waits until the service's scan has finished, up to [`WAIT_TIMEOUT`].
    fn wait_for_scan(service: &mut DiscoveryService) {
        let deadline = std::time::Instant::now() + WAIT_TIMEOUT;
        while service.is_scanning() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(!service.is_scanning(), "the scan never finished");
    }

    #[test]
    fn a_scan_finds_an_advertised_device() {
        let advertiser = Discovery::new().expect("daemon");
        let _ad = advertiser
            .advertise("Discovery Service PC", 5_360)
            .expect("advertise");
        let mut service = DiscoveryService::new().expect("service");

        service
            .start_scan(Some("Never-Matches"), SCAN_TIMEOUT)
            .expect("start scan");
        wait_for_scan(&mut service);

        let poll = service.poll();
        assert!(
            poll.found
                .iter()
                .any(|d| d.instance == "Discovery Service PC"),
            "the advertisement was not found (does this environment allow multicast?): {found:?}",
            found = poll.found
        );
    }

    #[test]
    fn a_workspaces_scan_finishes_once() {
        let mut service = DiscoveryService::new().expect("service");
        assert!(service.finished().is_none(), "nothing was started");
        service.start(SCAN_TIMEOUT).expect("start scan");
        assert!(service.finished().is_none(), "still running");
        wait_for_scan(&mut service);
        assert!(matches!(service.finished(), Some(Ok(_))));
        assert!(service.finished().is_none(), "delivered once");
    }

    #[test]
    fn a_scan_leaves_out_what_this_service_announces() {
        let mut service = DiscoveryService::new().expect("service");
        let name = "Announced Own PC";
        let found = |service: &mut DiscoveryService| {
            DeviceScan::start(service, SCAN_TIMEOUT).expect("start scan");
            wait_for_scan(service);
            service.poll().found.iter().any(|d| d.instance == name)
        };
        service.announce(Some(name)).expect("announce");
        assert!(service.is_advertising());
        assert!(!found(&mut service));
        service.announce(None).expect("stop");
        assert!(!service.is_advertising());
    }

    #[test]
    fn a_scan_started_before_the_announcement_still_leaves_it_out() {
        let mut service = DiscoveryService::new().expect("service");
        let name = "Announced Late PC";
        DeviceScan::start(&mut service, SCAN_TIMEOUT).expect("start scan");
        service.announce(Some(name)).expect("announce");
        wait_for_scan(&mut service);
        // Stopped again before the result is read: the scan has seen it.
        service.announce(None).expect("stop");
        assert!(!service.poll().found.iter().any(|d| d.instance == name));
    }

    #[test]
    fn a_rename_moves_what_is_left_out_to_the_new_name() {
        let conflict = |kind| NameConflict {
            original: "PC".to_owned(),
            renamed_to: "PC (2)".to_owned(),
            kind,
            interface: "eth0".to_owned(),
        };
        let mine = || HashSet::from(["PC".to_owned()]);
        let (mut own, mut announced) = (mine(), Some("PC".to_owned()));
        renamed(
            &mut own,
            &mut announced,
            vec![conflict(NameConflictKind::HostName)],
        );
        assert_eq!((&own, announced.as_deref()), (&mine(), Some("PC")));

        renamed(
            &mut own,
            &mut announced,
            vec![conflict(NameConflictKind::ServiceInstance)],
        );
        assert_eq!(own, HashSet::from(["PC (2)".to_owned()]));
        assert_eq!(announced.as_deref(), Some("PC (2)"));

        // Someone else's rename is not followed.
        let (mut own, mut announced) = (HashSet::new(), None);
        renamed(
            &mut own,
            &mut announced,
            vec![conflict(NameConflictKind::ServiceInstance)],
        );
        assert!(own.is_empty() && announced.is_none());
    }

    #[test]
    fn a_running_scan_refuses_a_second_scan() {
        let mut service = DiscoveryService::new().expect("service");
        service.start_scan(None, SCAN_TIMEOUT).expect("start scan");
        assert!(
            matches!(
                service.start_scan(None, SCAN_TIMEOUT),
                Err(DiscoveryServiceError::ScanRunning)
            ),
            "one scan at a time"
        );
    }

    #[test]
    fn a_finished_scan_delivers_its_result_once() {
        let mut service = DiscoveryService::new().expect("service");
        service
            .start_scan(Some("Never-Matches"), SCAN_TIMEOUT)
            .expect("start scan");
        wait_for_scan(&mut service);

        let poll = service.poll();
        assert!(
            poll.error.is_none(),
            "the scan succeeded: {err:?}",
            err = poll.error
        );
        // The first delivery may carry other tests' advertisements; this
        // scan only must have run. The second poll must be empty: the
        // result was delivered once.
        assert!(service.poll().found.is_empty(), "delivered once");
    }

    #[test]
    fn an_ignored_instance_is_left_out_of_the_results() {
        let advertiser = Discovery::new().expect("daemon");
        let _ad = advertiser
            .advertise("Ignored Test PC", 5_360)
            .expect("advertise");
        let mut service = DiscoveryService::new().expect("service");
        service.ignore("Ignored Test PC");

        service
            .start_scan(Some("Never-Matches"), SCAN_TIMEOUT)
            .expect("start scan");
        wait_for_scan(&mut service);

        let poll = service.poll();
        assert!(
            !poll.found.iter().any(|d| d.instance == "Ignored Test PC"),
            "the ignored instance is filtered: {found:?}",
            found = poll.found
        );
    }

    #[test]
    fn a_finished_scan_does_not_block_a_new_scan() {
        let mut service = DiscoveryService::new().expect("service");
        service.start_scan(None, SCAN_TIMEOUT).expect("start scan");
        wait_for_scan(&mut service);
        service
            .start_scan(None, SCAN_TIMEOUT)
            .expect("the finished scan is replaced");
        assert!(service.is_scanning());
    }

    #[test]
    fn the_advertisement_lasts_until_stopped() {
        let mut service = DiscoveryService::new().expect("service");
        service
            .advertise("Advertise Test PC", 5_360)
            .expect("advertise");
        assert!(service.is_advertising());
        service
            .advertise("Advertise Test PC", 5_361)
            .expect("a new advertisement replaces the old one");
        assert!(service.is_advertising());
        service.stop_advertising();
        assert!(!service.is_advertising());
    }

    #[test]
    fn the_conflict_monitor_drains_without_conflicts() {
        let mut service = DiscoveryService::new().expect("service");
        assert!(
            service.take_conflicts().is_empty(),
            "no conflicts were raised"
        );
    }

    #[test]
    fn lan_addresses_are_reportable() {
        let service = DiscoveryService::new().expect("service");
        // Empty is fine: some environments have no usable LAN interfaces.
        let _ = service.lan_addresses().expect("addresses");
    }
}
