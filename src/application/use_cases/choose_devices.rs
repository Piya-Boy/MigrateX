//! Choose the source and destination of a migration (`SPEC.md` §11 step 1, the wizard's
//! New Migration step).
//!
//! The route checks judge the pair on the last known device information. The step
//! may be left only when both devices are chosen, different, and online, and the user
//! approved starting the agent on that same destination.

use crate::application::services::workspace::DeviceSummary;

/// How a route check came out (`Passed`, `Review`, `Blocked`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Passed,
    /// Allowed, with something for the user to look at later.
    Review,
    Blocked,
}

/// Destinations need more than this much free space, in GB.
pub const MIN_FREE_GB: u64 = 100;

/// The four route checks of a source and destination pair, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteChecks {
    pub different: CheckStatus,
    pub online: CheckStatus,
    /// `Review` for a Windows 10 to Windows 11 upgrade: some applications are
    /// re-checked in the Preview step. Never blocks.
    pub os: CheckStatus,
    pub storage: CheckStatus,
}

/// Judges a pair; a missing device is neither online nor roomy.
pub fn route_checks(src: Option<&DeviceSummary>, dst: Option<&DeviceSummary>) -> RouteChecks {
    let status = |ok: bool| {
        if ok {
            CheckStatus::Passed
        } else {
            CheckStatus::Blocked
        }
    };
    let same = matches!((src, dst), (Some(s), Some(d)) if s.id == d.id);
    let online = src.is_some_and(|s| s.online) && dst.is_some_and(|d| d.online);
    RouteChecks {
        different: status(!same),
        online: status(online),
        os: if is_windows_upgrade(src, dst) {
            CheckStatus::Review
        } else {
            CheckStatus::Passed
        },
        storage: status(dst.is_some_and(|d| d.free_gb.is_some_and(|gb| gb > MIN_FREE_GB))),
    }
}

/// Windows 10 to Windows 11.
pub fn is_windows_upgrade(src: Option<&DeviceSummary>, dst: Option<&DeviceSummary>) -> bool {
    src.is_some_and(|s| s.os.contains("Windows 10"))
        && dst.is_some_and(|d| d.os.contains("Windows 11"))
}

/// Why the step cannot be left yet, the first that applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupBlocker {
    NotChosen,
    SameDevice,
    SourceOffline,
    DestinationOffline,
    AgentNotApproved,
}

/// The user's picks on the step: device ids, and the destination the user approved
/// starting the agent on. Approval belongs to that destination only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceChoice {
    pub source: Option<String>,
    pub destination: Option<String>,
    pub agent_approved_for: Option<String>,
}

impl DeviceChoice {
    /// Whether the agent is approved on the chosen destination.
    pub fn agent_approved(&self) -> bool {
        self.destination.is_some() && self.agent_approved_for == self.destination
    }

    /// The first reason the step cannot be left, if any.
    pub fn blocker(&self, devices: &[DeviceSummary]) -> Option<SetupBlocker> {
        let find = |id: &Option<String>| {
            id.as_deref()
                .and_then(|id| devices.iter().find(|d| d.id == id))
        };
        let (Some(src), Some(dst)) = (find(&self.source), find(&self.destination)) else {
            return Some(SetupBlocker::NotChosen);
        };
        if src.id == dst.id {
            Some(SetupBlocker::SameDevice)
        } else if !src.online {
            Some(SetupBlocker::SourceOffline)
        } else if !dst.online {
            Some(SetupBlocker::DestinationOffline)
        } else if !self.agent_approved() {
            Some(SetupBlocker::AgentNotApproved)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::services::workspace::{DeviceKind, DeviceRole};

    fn device(id: &str, os: &str, online: bool, free_gb: u64) -> DeviceSummary {
        DeviceSummary {
            id: id.into(),
            name: id.to_uppercase(),
            kind: DeviceKind::Desktop,
            role: DeviceRole::Source,
            address: String::new(),
            connection: "LAN".into(),
            online,
            os: os.into(),
            build: String::new(),
            agent: String::new(),
            snapshot: String::new(),
            free_gb: Some(free_gb),
            seen: "Now".into(),
            trusted: true,
        }
    }

    fn choice(src: &str, dst: &str, approved: Option<&str>) -> DeviceChoice {
        DeviceChoice {
            source: Some(src.into()),
            destination: Some(dst.into()),
            agent_approved_for: approved.map(Into::into),
        }
    }

    #[test]
    fn route_checks_follow_the_pair() {
        let old = device("a", "Windows 10 Pro 22H2", true, 194);
        let new = device("b", "Windows 11 Pro 23H2", true, 914);
        let full = device("c", "Windows 10 Pro", false, 100);
        let checks = route_checks(Some(&old), Some(&new));
        assert_eq!(
            checks,
            RouteChecks {
                different: CheckStatus::Passed,
                online: CheckStatus::Passed,
                os: CheckStatus::Review,
                storage: CheckStatus::Passed,
            }
        );
        let checks = route_checks(Some(&old), Some(&full));
        assert_eq!(checks.online, CheckStatus::Blocked);
        assert_eq!(checks.os, CheckStatus::Passed);
        // Exactly 100 GB free is not enough.
        assert_eq!(checks.storage, CheckStatus::Blocked);
        assert_eq!(
            route_checks(Some(&old), Some(&old)).different,
            CheckStatus::Blocked
        );
        let none = route_checks(None, None);
        assert_eq!(none.different, CheckStatus::Passed);
        assert_eq!(none.online, CheckStatus::Blocked);
        assert_eq!(none.storage, CheckStatus::Blocked);
    }

    #[test]
    fn the_step_needs_two_online_devices_and_the_agent_approved_on_that_destination() {
        let devices = [
            device("a", "Windows 10", true, 194),
            device("b", "Windows 11", true, 914),
            device("c", "Windows 11", false, 300),
            device("d", "Windows 11", true, 1590),
        ];
        let blocker = |c: DeviceChoice| c.blocker(&devices);
        assert_eq!(
            blocker(DeviceChoice::default()),
            Some(SetupBlocker::NotChosen)
        );
        assert_eq!(
            blocker(choice("a", "x", None)),
            Some(SetupBlocker::NotChosen)
        );
        assert_eq!(
            blocker(choice("a", "a", None)),
            Some(SetupBlocker::SameDevice)
        );
        assert_eq!(
            blocker(choice("c", "b", None)),
            Some(SetupBlocker::SourceOffline)
        );
        assert_eq!(
            blocker(choice("a", "c", None)),
            Some(SetupBlocker::DestinationOffline)
        );
        assert_eq!(
            blocker(choice("a", "b", None)),
            Some(SetupBlocker::AgentNotApproved)
        );
        assert_eq!(blocker(choice("a", "b", Some("b"))), None);
        // Approval of another destination does not carry over.
        assert_eq!(
            blocker(choice("a", "d", Some("b"))),
            Some(SetupBlocker::AgentNotApproved)
        );
        assert!(!DeviceChoice::default().agent_approved());
    }
}
