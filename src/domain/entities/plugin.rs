//! An installed plugin and the permissions it declares (`SPEC.md` §16, `SECURITY.md` §9).
//!
//! Plugins are untrusted until the user authorizes them. Every declared permission
//! starts ungranted, a plugin runs only with all of them granted, and a new version
//! is reviewed again (`SECURITY.md` §9.2). A pinned plugin is not updated; a rollback
//! returns to an earlier installed version and pins it (`SECURITY.md` §9.4, Plugins
//! mockup: "rolled back ... and pinned").

use crate::domain::errors::PluginError;

/// How the plugin runs (`SPEC.md` §16, `SECURITY.md` §9.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PluginRuntime {
    /// Trusted-code level: no memory or filesystem isolation can be assumed.
    NativeRust,
    WebAssembly,
    /// JSON-RPC over stdio.
    ExternalProcess,
}

/// Whether the plugin's source and identity were verified (`SECURITY.md` §9.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PluginTrust {
    Verified,
    Unverified,
}

/// Where a plugin comes from (`SPEC.md` §16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PluginSource {
    OfficialMarketplace,
    CommunityMarketplace,
    LocalFile,
    GitRepository,
    CustomUrl,
    CustomChannel,
}

/// Where a plugin came from and whether its publisher's signature checked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PluginOrigin {
    pub source: PluginSource,
    pub signature_valid: bool,
}

impl PluginOrigin {
    /// Verified only from the official marketplace with a valid signature. No other
    /// source is trusted automatically, whatever its signature (`SECURITY.md` §9.4: do
    /// not automatically trust community or custom repositories; the Plugins mockup
    /// shows every community plugin as Unverified).
    pub fn trust(self) -> PluginTrust {
        if self.source == PluginSource::OfficialMarketplace && self.signature_valid {
            PluginTrust::Verified
        } else {
            PluginTrust::Unverified
        }
    }
}

/// Permission categories (`SECURITY.md` §9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PermissionKind {
    FilesystemAccess,
    NetworkAccess,
    DeviceAccess,
    ProcessExecution,
    ResourceUsage,
}

/// Risk shown to the user when reviewing a permission (Plugins mockup: low, med, high).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PermissionRisk {
    Low,
    Medium,
    High,
}

/// One permission a plugin version declares, such as "Start pg_dump.exe".
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PluginPermission {
    pub kind: PermissionKind,
    /// What exactly is requested, as shown to the user.
    pub scope: String,
    pub risk: PermissionRisk,
}

/// The release channel a plugin is installed from and updated through (`SPEC.md` §16).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReleaseChannel {
    Stable,
    Beta,
    Nightly,
    Custom(ChannelName),
}

/// The name of a custom channel: not blank.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChannelName(String);

impl ChannelName {
    pub fn new(name: impl Into<String>) -> Option<Self> {
        let name = name.into();
        (!name.trim().is_empty()).then_some(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// CPU and memory limits configured for a plugin, on the Plugins mockup's sliders:
/// CPU 5 to 100 % in steps of 5, memory 64 to 2048 MB in steps of 64. The CPU
/// percentage is a share of all processors. Enforcing them differs by runtime and OS
/// (`ARCHITECTURE.md` §13); external processes are held to them through
/// `platform::abstraction::ProcessContainer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResourceLimits {
    cpu_percent: u32,
    memory_mb: u32,
}

impl ResourceLimits {
    /// `None` outside the sliders' ranges or between their steps.
    pub fn new(cpu_percent: u32, memory_mb: u32) -> Option<Self> {
        let cpu = (5..=100).contains(&cpu_percent) && cpu_percent.is_multiple_of(5);
        let memory = (64..=2048).contains(&memory_mb) && memory_mb.is_multiple_of(64);
        (cpu && memory).then_some(Self {
            cpu_percent,
            memory_mb,
        })
    }

    pub fn cpu_percent(self) -> u32 {
        self.cpu_percent
    }

    pub fn memory_mb(self) -> u32 {
        self.memory_mb
    }
}

/// A tool a plugin needs on the PC, named with the version it needs, such as
/// "PostgreSQL client tools 16" or "winget 1.8" (Plugins mockup). Not blank.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ToolDependency(String);

impl ToolDependency {
    pub fn new(name: impl Into<String>) -> Option<Self> {
        let name = name.into();
        (!name.trim().is_empty()).then_some(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What one version of a plugin brings: its version string, the permissions and
/// tools it declares, and where it came from. Each version is reviewed and trusted on
/// its own (`SECURITY.md` §9.2, §9.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginRelease {
    pub version: String,
    pub permissions: Vec<PluginPermission>,
    /// Tracked per version (`SECURITY.md` §9.4: track plugin dependencies).
    pub dependencies: Vec<ToolDependency>,
    pub origin: PluginOrigin,
}

/// What the user chose when installing a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSettings {
    pub channel: ReleaseChannel,
    pub limits: ResourceLimits,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Declared {
    permission: PluginPermission,
    granted: bool,
}

/// An installed plugin version with the user's permission grants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    id: String,
    name: String,
    version: String,
    runtime: PluginRuntime,
    origin: PluginOrigin,
    permissions: Vec<Declared>,
    dependencies: Vec<ToolDependency>,
    channel: ReleaseChannel,
    limits: ResourceLimits,
    enabled: bool,
    pinned: bool,
    /// Versions installed before, in the order they were replaced, without the
    /// current one.
    history: Vec<String>,
}

/// Longest plugin id. The id names the plugin's storage folder.
pub const MAX_ID_LEN: usize = 64;

/// Longest version, in bytes. A version comes from the plugin's source and is
/// recorded in the audit log, whose lines are bounded; the mockup's versions are short
/// labels such as "0.3.0-beta".
pub const MAX_VERSION_LEN: usize = 128;

/// Whether `id` is safe as a folder name on every supported OS, so a plugin's isolated
/// storage cannot point outside its own folder (`SECURITY.md` §9.1): 1 to
/// [`MAX_ID_LEN`] lowercase ASCII letters, digits, `-`, `_` and `.`; starting with a
/// letter or digit; not ending in `.`; and not a Windows device name such as `con` or
/// `com1`, with or without an extension.
fn is_safe_id(id: &str) -> bool {
    const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];
    let stem = id.split('.').next().unwrap_or(id);
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    (1..=MAX_ID_LEN).contains(&id.len())
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && !id.ends_with('.')
        && !DEVICES.contains(&stem)
        && !numbered("com")
        && !numbered("lpt")
}

impl Plugin {
    /// A disabled, unpinned plugin with every permission ungranted.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        runtime: PluginRuntime,
        release: PluginRelease,
        settings: PluginSettings,
    ) -> Result<Self, PluginError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(PluginError::BlankId);
        }
        if !is_safe_id(&id) {
            return Err(PluginError::UnsafeId);
        }
        check_version(&release.version)?;
        Ok(Self {
            id,
            name: name.into(),
            version: release.version,
            runtime,
            origin: release.origin,
            permissions: ungranted(release.permissions)?,
            dependencies: distinct(release.dependencies)?,
            channel: settings.channel,
            limits: settings.limits,
            enabled: false,
            pinned: false,
            history: Vec::new(),
        })
    }

    /// Records the user's grant of one declared permission.
    pub fn grant(&mut self, permission: &PluginPermission) -> Result<(), PluginError> {
        self.declared_mut(permission)?.granted = true;
        Ok(())
    }

    /// Withdraws a grant. The plugin is disabled, since it cannot run without
    /// a permission it declares.
    pub fn revoke(&mut self, permission: &PluginPermission) -> Result<(), PluginError> {
        self.declared_mut(permission)?.granted = false;
        self.enabled = false;
        Ok(())
    }

    /// Enables the plugin once every declared permission is granted
    /// (`SECURITY.md` §9.2: validate permissions before activation).
    pub fn enable(&mut self) -> Result<(), PluginError> {
        let missing: Vec<_> = self.ungranted().cloned().collect();
        if !missing.is_empty() {
            return Err(PluginError::PermissionsNotGranted(missing));
        }
        self.enabled = true;
        Ok(())
    }

    pub fn disable(&mut self) {
        self.enabled = false;
    }

    /// Updates to `release`. Refused while the plugin is pinned.
    pub fn update(&mut self, release: PluginRelease) -> Result<(), PluginError> {
        if self.pinned {
            return Err(PluginError::Pinned);
        }
        self.change_version(release)
    }

    /// Returns to `release`, a version installed earlier, and pins it so it does not
    /// update on its own.
    pub fn roll_back(&mut self, release: PluginRelease) -> Result<(), PluginError> {
        if !self.history.contains(&release.version) {
            return Err(PluginError::NotInHistory(release.version));
        }
        self.change_version(release)?;
        self.pinned = true;
        Ok(())
    }

    pub fn pin(&mut self) {
        self.pinned = true;
    }

    pub fn unpin(&mut self) {
        self.pinned = false;
    }

    pub fn is_pinned(&self) -> bool {
        self.pinned
    }

    /// Versions installed before, in the order they were replaced, without the
    /// current one.
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Moves to another version with the permissions that version declares. Grants
    /// carry over only for permissions declared unchanged; anything new or changed
    /// starts ungranted, and if any permission is ungranted the plugin is disabled
    /// until the user reviews it (`SECURITY.md` §9.2).
    /// Each version brings its own permissions and its own origin: trust is checked
    /// again for every version, as permissions are reviewed again.
    fn change_version(&mut self, release: PluginRelease) -> Result<(), PluginError> {
        let PluginRelease {
            version,
            permissions,
            dependencies,
            origin,
        } = release;
        check_version(&version)?;
        if version == self.version {
            return Err(PluginError::SameVersion);
        }
        let mut next = ungranted(permissions)?;
        let dependencies = distinct(dependencies)?;
        for declared in &mut next {
            declared.granted = self
                .permissions
                .iter()
                .any(|old| old.granted && old.permission == declared.permission);
        }
        self.history.retain(|v| *v != version);
        let previous = std::mem::replace(&mut self.version, version);
        self.history.push(previous);
        self.permissions = next;
        self.origin = origin;
        self.dependencies = dependencies;
        if self.ungranted().next().is_some() {
            self.enabled = false;
        }
        Ok(())
    }

    /// Declared permissions the user has not granted.
    pub fn ungranted(&self) -> impl Iterator<Item = &PluginPermission> {
        self.permissions
            .iter()
            .filter(|d| !d.granted)
            .map(|d| &d.permission)
    }

    pub fn is_granted(&self, permission: &PluginPermission) -> bool {
        self.permissions
            .iter()
            .any(|d| d.granted && &d.permission == permission)
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn runtime(&self) -> PluginRuntime {
        self.runtime
    }

    pub fn trust(&self) -> PluginTrust {
        self.origin.trust()
    }

    pub fn origin(&self) -> PluginOrigin {
        self.origin
    }

    pub fn permissions(&self) -> impl Iterator<Item = &PluginPermission> {
        self.permissions.iter().map(|d| &d.permission)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Tools the current version needs.
    pub fn dependencies(&self) -> &[ToolDependency] {
        &self.dependencies
    }

    pub fn channel(&self) -> &ReleaseChannel {
        &self.channel
    }

    pub fn limits(&self) -> ResourceLimits {
        self.limits
    }

    /// New limits apply from the plugin's next run, as a revoked permission does
    /// (Plugins mockup). They stay across updates and rollbacks.
    pub fn set_limits(&mut self, limits: ResourceLimits) {
        self.limits = limits;
    }

    fn declared_mut(
        &mut self,
        permission: &PluginPermission,
    ) -> Result<&mut Declared, PluginError> {
        self.permissions
            .iter_mut()
            .find(|d| &d.permission == permission)
            .ok_or_else(|| PluginError::NotDeclared(permission.clone()))
    }
}

fn check_version(version: &str) -> Result<(), PluginError> {
    if version.trim().is_empty() {
        return Err(PluginError::BlankVersion);
    }
    if version.len() > MAX_VERSION_LEN {
        return Err(PluginError::VersionTooLong);
    }
    Ok(())
}

/// The tools as declared, each once.
fn distinct(tools: Vec<ToolDependency>) -> Result<Vec<ToolDependency>, PluginError> {
    for (i, tool) in tools.iter().enumerate() {
        if tools[..i].contains(tool) {
            return Err(PluginError::DuplicateDependency(tool.clone()));
        }
    }
    Ok(tools)
}

fn ungranted(permissions: Vec<PluginPermission>) -> Result<Vec<Declared>, PluginError> {
    let mut out: Vec<Declared> = Vec::with_capacity(permissions.len());
    for permission in permissions {
        if out.iter().any(|d| d.permission == permission) {
            return Err(PluginError::DuplicatePermission(permission));
        }
        out.push(Declared {
            permission,
            granted: false,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perm(kind: PermissionKind, scope: &str, risk: PermissionRisk) -> PluginPermission {
        PluginPermission {
            kind,
            scope: scope.to_owned(),
            risk,
        }
    }

    /// Shaped like "postgres-dump" in the Plugins mockup.
    fn start_tool() -> PluginPermission {
        perm(
            PermissionKind::ProcessExecution,
            "Start fixture-dump.exe",
            PermissionRisk::Medium,
        )
    }

    fn connect() -> PluginPermission {
        perm(
            PermissionKind::NetworkAccess,
            "Connect to localhost:5432",
            PermissionRisk::Medium,
        )
    }

    fn plugin() -> Plugin {
        Plugin::new(
            "db-dump",
            "Fixture DB dump",
            PluginRuntime::ExternalProcess,
            release("2.1.0", vec![start_tool(), connect()], community()),
            settings(),
        )
        .expect("valid plugin")
    }

    fn release(
        version: &str,
        permissions: Vec<PluginPermission>,
        origin: PluginOrigin,
    ) -> PluginRelease {
        PluginRelease {
            version: version.to_owned(),
            permissions,
            dependencies: Vec::new(),
            origin,
        }
    }

    fn community() -> PluginOrigin {
        PluginOrigin {
            source: PluginSource::CommunityMarketplace,
            signature_valid: true,
        }
    }

    fn official() -> PluginOrigin {
        PluginOrigin {
            source: PluginSource::OfficialMarketplace,
            signature_valid: true,
        }
    }

    fn tool(name: &str) -> ToolDependency {
        ToolDependency::new(name).expect("named")
    }

    #[test]
    fn each_version_declares_its_own_tools() {
        let mut p = plugin();
        assert!(p.dependencies().is_empty());
        let mut next = release("2.2.0", vec![], community());
        next.dependencies = vec![tool("PostgreSQL client tools 16"), tool("winget 1.8")];
        p.update(next).expect("updated");
        assert_eq!(
            p.dependencies(),
            [tool("PostgreSQL client tools 16"), tool("winget 1.8")]
        );
        p.roll_back(release("2.1.0", vec![], community()))
            .expect("rolled back");
        assert!(p.dependencies().is_empty(), "2.1.0 declares none");
        assert_eq!(tool("winget 1.8").as_str(), "winget 1.8");
        assert_eq!(ToolDependency::new("  "), None);
    }

    #[test]
    fn a_version_is_bounded() {
        let longest = "1".repeat(MAX_VERSION_LEN);
        let mut p = plugin();
        p.update(release(&longest, vec![], community()))
            .expect("the longest version");
        let longer = "1".repeat(MAX_VERSION_LEN + 1);
        assert_eq!(
            p.update(release(&longer, vec![], community())),
            Err(PluginError::VersionTooLong)
        );
        assert_eq!(
            Plugin::new(
                "other",
                "x",
                PluginRuntime::WebAssembly,
                release(&longer, vec![], community()),
                settings()
            )
            .map(|_| ()),
            Err(PluginError::VersionTooLong)
        );
    }

    #[test]
    fn a_tool_declared_twice_is_refused() {
        let mut twice = release("2.2.0", vec![], community());
        twice.dependencies = vec![tool("winget 1.8"), tool("winget 1.8")];
        let mut p = plugin();
        assert_eq!(
            p.update(twice.clone()),
            Err(PluginError::DuplicateDependency(tool("winget 1.8")))
        );
        assert_eq!(p.version(), "2.1.0");
        twice.version = "1.0".to_owned();
        assert_eq!(
            Plugin::new("other", "x", PluginRuntime::WebAssembly, twice, settings()).map(|_| ()),
            Err(PluginError::DuplicateDependency(tool("winget 1.8")))
        );
    }

    #[test]
    fn each_version_brings_its_own_origin() {
        let unsigned = PluginOrigin {
            source: PluginSource::OfficialMarketplace,
            signature_valid: false,
        };
        let mut p = plugin();
        p.update(release("2.2.0", vec![], official()))
            .expect("updated");
        assert_eq!(p.trust(), PluginTrust::Verified);
        p.update(release("2.3.0", vec![], unsigned))
            .expect("updated");
        assert_eq!(p.trust(), PluginTrust::Unverified, "an unchecked version");
        p.roll_back(release("2.2.0", vec![], official()))
            .expect("rolled back");
        assert_eq!(p.trust(), PluginTrust::Verified);
        p.roll_back(release("2.3.0", vec![], unsigned))
            .expect("rolled back");
        assert_eq!(p.origin(), unsigned);
    }

    #[test]
    fn only_a_signed_official_plugin_is_verified() {
        use PluginSource::*;
        assert_eq!(official().trust(), PluginTrust::Verified);
        for source in [
            CommunityMarketplace,
            LocalFile,
            GitRepository,
            CustomUrl,
            CustomChannel,
        ] {
            let signed = PluginOrigin {
                source,
                signature_valid: true,
            };
            assert_eq!(signed.trust(), PluginTrust::Unverified, "{source:?}");
        }
        let unsigned = PluginOrigin {
            source: OfficialMarketplace,
            signature_valid: false,
        };
        assert_eq!(unsigned.trust(), PluginTrust::Unverified);
        assert_eq!(plugin().trust(), PluginTrust::Unverified);
        assert_eq!(plugin().origin(), community());
    }

    fn settings() -> PluginSettings {
        PluginSettings {
            channel: ReleaseChannel::Stable,
            limits: ResourceLimits::new(25, 512).expect("in range"),
        }
    }

    #[test]
    fn channel_and_limits_are_kept() {
        let mut p = plugin();
        assert_eq!(p.channel(), &ReleaseChannel::Stable);
        assert_eq!(p.limits(), ResourceLimits::new(25, 512).expect("in range"));
        let wider = ResourceLimits::new(100, 2048).expect("the maximum");
        p.set_limits(wider);
        p.update(release("2.2.0", vec![], community()))
            .expect("updated");
        assert_eq!(p.limits(), wider);
        assert_eq!(p.channel(), &ReleaseChannel::Stable);
        p.roll_back(release("2.1.0", vec![], community()))
            .expect("rolled back");
        assert_eq!(p.limits(), wider);
        assert_eq!(p.channel(), &ReleaseChannel::Stable);
        assert_eq!(ChannelName::new(" "), None);
        let team = ChannelName::new("team-qa").expect("named");
        assert_eq!(team.as_str(), "team-qa");
    }

    #[test]
    fn limits_follow_the_sliders() {
        let limits = ResourceLimits::new(5, 64).expect("the minimum");
        assert_eq!((limits.cpu_percent(), limits.memory_mb()), (5, 64));
        for (cpu, memory) in [(0, 64), (105, 64), (7, 64), (5, 0), (5, 2112), (5, 100)] {
            assert_eq!(ResourceLimits::new(cpu, memory), None, "{cpu}, {memory}");
        }
    }

    #[test]
    fn nothing_is_granted_on_install() {
        let p = plugin();
        assert!(!p.is_enabled());
        assert_eq!(p.ungranted().count(), 2);
    }

    #[test]
    fn enable_needs_every_permission() {
        let mut p = plugin();
        p.grant(&start_tool()).expect("declared");
        assert_eq!(
            p.enable(),
            Err(PluginError::PermissionsNotGranted(vec![connect()]))
        );
        assert!(!p.is_enabled());
        p.grant(&connect()).expect("declared");
        assert_eq!(p.enable(), Ok(()));
        assert!(p.is_enabled());
    }

    #[test]
    fn revoking_disables() {
        let mut p = plugin();
        p.grant(&start_tool()).expect("declared");
        p.grant(&connect()).expect("declared");
        p.enable().expect("all granted");
        p.revoke(&connect()).expect("declared");
        assert!(!p.is_enabled());
        assert!(!p.is_granted(&connect()));
        assert!(p.is_granted(&start_tool()));
    }

    #[test]
    fn undeclared_permission_cannot_be_granted() {
        let mut p = plugin();
        let wider = perm(
            PermissionKind::NetworkAccess,
            "Connect to any host",
            PermissionRisk::High,
        );
        assert_eq!(
            p.grant(&wider),
            Err(PluginError::NotDeclared(wider.clone()))
        );
        assert!(!p.is_granted(&wider));
    }

    #[test]
    fn new_version_is_reviewed_again() {
        let mut p = plugin();
        p.grant(&start_tool()).expect("declared");
        p.grant(&connect()).expect("declared");
        p.enable().expect("all granted");

        // Unchanged permissions keep their grants.
        p.update(release("2.1.1", vec![start_tool(), connect()], community()))
            .expect("valid");
        assert!(p.is_enabled());
        assert_eq!(p.version(), "2.1.1");

        // A changed scope is a new permission: ungranted, and the plugin stops.
        let wider = perm(
            PermissionKind::NetworkAccess,
            "Connect to any host",
            PermissionRisk::High,
        );
        p.update(release(
            "3.0.0",
            vec![start_tool(), wider.clone()],
            community(),
        ))
        .expect("valid");
        assert!(!p.is_enabled());
        assert_eq!(p.ungranted().collect::<Vec<_>>(), [&wider]);
        assert!(p.is_granted(&start_tool()));

        // A grant dropped by an earlier change is not restored by a rollback.
        p.roll_back(release("2.1.0", vec![start_tool(), connect()], community()))
            .expect("installed before");
        assert!(!p.is_granted(&connect()));
    }

    #[test]
    fn version_change_never_grants() {
        let mut p = plugin();
        p.update(release("2.2.0", vec![start_tool(), connect()], community()))
            .expect("valid");
        assert_eq!(p.ungranted().count(), 2);
        assert_eq!(
            p.enable(),
            Err(PluginError::PermissionsNotGranted(vec![
                start_tool(),
                connect()
            ]))
        );
    }

    #[test]
    fn invalid_plugins_are_rejected() {
        let new = |id: &str, version: &str, perms| {
            Plugin::new(
                id,
                "x",
                PluginRuntime::WebAssembly,
                release(version, perms, official()),
                settings(),
            )
            .map(|_| ())
        };
        assert_eq!(new(" ", "1.0", vec![]), Err(PluginError::BlankId));
        assert_eq!(new("a", "", vec![]), Err(PluginError::BlankVersion));
        assert_eq!(
            new("a", "1.0", vec![connect(), connect()]),
            Err(PluginError::DuplicatePermission(connect()))
        );
        let mut p = plugin();
        assert_eq!(
            p.update(release(" ", vec![], community())),
            Err(PluginError::BlankVersion)
        );
        assert_eq!(
            p.update(release("2.1.0", vec![], community())),
            Err(PluginError::SameVersion)
        );
        assert_eq!(p.version(), "2.1.0");
        assert!(p.history().is_empty());
    }

    #[test]
    fn ids_are_safe_folder_names() {
        let new = |id: &str| {
            Plugin::new(
                id,
                "x",
                PluginRuntime::ExternalProcess,
                release("1.0", vec![], community()),
                settings(),
            )
            .map(|_| ())
        };
        for good in [
            "a", "db-dump", "x_1.2", "com", "com10", "lpt", "console", "nul-tool",
        ] {
            assert_eq!(new(good), Ok(()), "{good}");
        }
        let long = "a".repeat(MAX_ID_LEN + 1);
        for bad in [
            "..", "../x", "a/b", "a\\b", "C:x", "Db", ".hidden", "-a", "a.", "con", "CON",
            "nul.txt", "com1", "lpt9.log", "aux", "prn", "a b", "é", &long,
        ] {
            assert_eq!(new(bad), Err(PluginError::UnsafeId), "{bad}");
        }
        assert_eq!(new(&"a".repeat(MAX_ID_LEN)), Ok(()));
    }

    #[test]
    fn a_pinned_plugin_is_not_updated() {
        let mut p = plugin();
        p.pin();
        assert_eq!(
            p.update(release("2.2.0", vec![start_tool(), connect()], community())),
            Err(PluginError::Pinned)
        );
        assert_eq!(p.version(), "2.1.0");
        p.unpin();
        p.update(release("2.2.0", vec![start_tool(), connect()], community()))
            .expect("unpinned");
        assert_eq!(p.version(), "2.2.0");
    }

    #[test]
    fn rollback_returns_to_an_installed_version_and_pins_it() {
        let mut p = plugin();
        p.update(release("2.2.0", vec![start_tool(), connect()], community()))
            .expect("valid");
        p.update(release("2.3.0", vec![start_tool(), connect()], community()))
            .expect("valid");
        assert_eq!(p.history(), ["2.1.0", "2.2.0"]);
        assert_eq!(
            p.roll_back(release("1.0.0", vec![], community())),
            Err(PluginError::NotInHistory("1.0.0".to_owned()))
        );
        assert!(!p.is_pinned());
        p.roll_back(release("2.1.0", vec![start_tool(), connect()], community()))
            .expect("installed before");
        assert_eq!(p.version(), "2.1.0");
        assert!(p.is_pinned());
        assert_eq!(p.history(), ["2.2.0", "2.3.0"]);
        assert_eq!(
            p.update(release("2.3.0", vec![start_tool(), connect()], community())),
            Err(PluginError::Pinned)
        );
    }
}
