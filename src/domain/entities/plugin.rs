//! An installed plugin and the permissions it declares (`SPEC.md` §16, `SECURITY.md` §9).
//!
//! Plugins are untrusted until the user authorizes them. Every declared permission
//! starts ungranted, a plugin runs only with all of them granted, and a new version
//! is reviewed again (`SECURITY.md` §9.2).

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
    trust: PluginTrust,
    permissions: Vec<Declared>,
    enabled: bool,
}

impl Plugin {
    /// A disabled plugin with every permission ungranted.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        version: impl Into<String>,
        runtime: PluginRuntime,
        trust: PluginTrust,
        permissions: Vec<PluginPermission>,
    ) -> Result<Self, PluginError> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err(PluginError::BlankId);
        }
        let version = version.into();
        if version.trim().is_empty() {
            return Err(PluginError::BlankVersion);
        }
        Ok(Self {
            id,
            name: name.into(),
            version,
            runtime,
            trust,
            permissions: ungranted(permissions)?,
            enabled: false,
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

    /// Moves to another version (an update or a rollback) with the permissions that
    /// version declares. Grants carry over only for permissions declared unchanged;
    /// anything new or changed starts ungranted, and if any permission is ungranted
    /// the plugin is disabled until the user reviews it (`SECURITY.md` §9.2).
    pub fn change_version(
        &mut self,
        version: impl Into<String>,
        permissions: Vec<PluginPermission>,
    ) -> Result<(), PluginError> {
        let version = version.into();
        if version.trim().is_empty() {
            return Err(PluginError::BlankVersion);
        }
        let mut next = ungranted(permissions)?;
        for declared in &mut next {
            declared.granted = self
                .permissions
                .iter()
                .any(|old| old.granted && old.permission == declared.permission);
        }
        self.version = version;
        self.permissions = next;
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
        self.trust
    }

    pub fn permissions(&self) -> impl Iterator<Item = &PluginPermission> {
        self.permissions.iter().map(|d| &d.permission)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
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
            "2.1.0",
            PluginRuntime::ExternalProcess,
            PluginTrust::Unverified,
            vec![start_tool(), connect()],
        )
        .expect("valid plugin")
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
        p.change_version("2.1.1", vec![start_tool(), connect()])
            .expect("valid");
        assert!(p.is_enabled());
        assert_eq!(p.version(), "2.1.1");

        // A changed scope is a new permission: ungranted, and the plugin stops.
        let wider = perm(
            PermissionKind::NetworkAccess,
            "Connect to any host",
            PermissionRisk::High,
        );
        p.change_version("3.0.0", vec![start_tool(), wider.clone()])
            .expect("valid");
        assert!(!p.is_enabled());
        assert_eq!(p.ungranted().collect::<Vec<_>>(), [&wider]);
        assert!(p.is_granted(&start_tool()));

        // A grant dropped by an earlier change is not restored by a rollback.
        p.change_version("2.1.0", vec![start_tool(), connect()])
            .expect("valid");
        assert!(!p.is_granted(&connect()));
    }

    #[test]
    fn version_change_never_grants() {
        let mut p = plugin();
        p.change_version("2.2.0", vec![start_tool(), connect()])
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
                version,
                PluginRuntime::WebAssembly,
                PluginTrust::Verified,
                perms,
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
            p.change_version(" ", vec![]),
            Err(PluginError::BlankVersion)
        );
        assert_eq!(p.version(), "2.1.0");
    }
}
