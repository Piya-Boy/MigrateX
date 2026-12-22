//! Starts a plugin's program in an AppContainer with no capabilities, inside its job
//! (ADR 0006, `SECURITY.md` §9.1, §9.3). One of the files allowed to contain `unsafe`
//! code (ADR 0003, amended).
//!
//! The container denies by default: the process reaches only what is granted to its
//! identity or to restricted application packages, has no network, and may not start
//! processes.
#![expect(
    unsafe_code,
    reason = "Win32 AppContainer, access rights and process calls through windows-sys (ADR 0003)"
)]

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr;
use std::sync::{Mutex, PoisonError};

use sha2::{Digest, Sha256};
use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HANDLE, HANDLE_FLAG_INHERIT, LocalFree,
    SetHandleInformation,
};
use windows_sys::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GetNamedSecurityInfoW, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW,
    SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, FreeSid, PSECURITY_DESCRIPTOR, PSID, SECURITY_CAPABILITIES,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
};
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
    PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_JOB_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

use super::{WindowsAdapter, job};
use crate::platform::abstraction::{Contained, Launch, ProcessContainer};

/// `winbase.h`: the new process may not create processes. `windows-sys` lacks it.
const CHILD_PROCESS_RESTRICTED: u32 = 1;

/// `winbase.h`: opt out of what Windows opens to all application packages (a "less
/// privileged" AppContainer). Without it the process can read the user's registry.
const ALL_APPLICATION_PACKAGES_OPT_OUT: u32 = 1;

/// How long stopping waits for the process to be gone.
const STOP_WAIT_MS: u32 = 5_000;

/// The containers with a running process. A container's profile is shared by name, so
/// one plugin runs once at a time.
static RUNNING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

impl ProcessContainer for WindowsAdapter {
    fn launch(&self, launch: &Launch<'_>) -> io::Result<Contained> {
        start(launch, &job::limited_job(launch.limits)?)
    }
}

/// The container's name: the plugin id may not fit the 64 characters or the character
/// set Windows allows, so it is hashed.
pub(super) fn container_name(plugin_id: &str) -> String {
    let digest = Sha256::digest(plugin_id.as_bytes());
    let hex: String = digest.iter().take(24).map(|b| format!("{b:02x}")).collect();
    format!("MigrateX.Plugin.{hex}")
}

/// Starts the program in the plugin's container and in `job`.
pub(super) fn start(launch: &Launch<'_>, job: &OwnedHandle) -> io::Result<Contained> {
    let container = Container::open(container_name(launch.plugin_id))?;
    let program_folder = launch
        .program
        .parent()
        .ok_or_else(|| io::Error::other("the program has no folder"))?;
    // Only folders MigrateX owns for this plugin get new access rights (ADR 0006).
    let read = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;
    grant(program_folder, &container, read)?;
    grant(
        launch.storage,
        &container,
        read | FILE_GENERIC_WRITE | DELETE,
    )?;

    let (child_stdin, stdin) = io::pipe()?;
    let (stdout, child_stdout) = io::pipe()?;
    let child_stderr = File::options().write(true).open("NUL")?;
    // The child's ends only, and closed here as soon as the process has them.
    let handles: [HANDLE; 3] = [
        child_stdin.as_raw_handle(),
        child_stdout.as_raw_handle(),
        child_stderr.as_raw_handle(),
    ];
    for handle in handles {
        // SAFETY: the handle is open and owned by one of the values above.
        check(unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) })?;
    }

    // These must outlive `CreateProcessW`: the attribute list only points to them.
    let capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: container.sid,
        ..SECURITY_CAPABILITIES::default()
    };
    let jobs: [HANDLE; 1] = [job.as_raw_handle()];
    let child_policy = CHILD_PROCESS_RESTRICTED;
    let packages_policy = ALL_APPLICATION_PACKAGES_OPT_OUT;
    let mut attributes = Attributes::new(5)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities)?;
    attributes.set(
        PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
        &packages_policy,
    )?;
    // In the job from its first moment, so it never runs without the limits.
    attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles)?;
    // No processes of its own: in this container they fail to start anyway, and a
    // permission for one named program could not be held to that program.
    attributes.set(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &child_policy)?;

    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb =
        u32::try_from(size_of::<STARTUPINFOEXW>()).map_err(io::Error::other)?;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = handles[0];
    startup.StartupInfo.hStdOutput = handles[1];
    startup.StartupInfo.hStdError = handles[2];
    startup.lpAttributeList = attributes.list();

    let program = wide(launch.program.as_os_str())?;
    // A Windows path cannot contain a quote.
    let mut quoted = OsString::from("\"");
    quoted.push(launch.program);
    quoted.push("\"");
    let mut command_line = wide(&quoted)?;
    let folder = wide(launch.storage.as_os_str())?;
    let environment = environment()?;
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: every string is NUL-terminated and alive, the command line is writable,
    // the environment block ends in two NULs, `startup` is an initialised
    // STARTUPINFOEXW whose attribute list and the values it points to are alive, and
    // `process` is writable.
    let created = unsafe {
        CreateProcessW(
            program.as_ptr(),
            command_line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            // Detached: a console would need the console host, a process of its own.
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | DETACHED_PROCESS,
            environment.as_ptr().cast(),
            folder.as_ptr(),
            &startup.StartupInfo,
            &mut process,
        )
    };
    check(created)?;
    // SAFETY: the call succeeded, so both are new handles that nothing else owns.
    let (process, _thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(process.hProcess),
            OwnedHandle::from_raw_handle(process.hThread),
        )
    };
    Ok(Contained {
        stdin: Box::new(stdin),
        stdout: Box::new(stdout),
        guard: Box::new(Running {
            job: Some(job.try_clone()?),
            process,
            _container: container,
        }),
    })
}

/// A started process. Dropping it ends the job, then removes the container's profile.
struct Running {
    job: Option<OwnedHandle>,
    process: OwnedHandle,
    _container: Container,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Closing the last handle to the job ends every process in it.
        self.job = None;
        // SAFETY: the process handle is open.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), STOP_WAIT_MS) };
    }
}

/// A plugin's AppContainer profile, held while its process runs and removed after, so
/// that the folder Windows gives it does not keep data outside the plugin's storage.
struct Container {
    name: String,
    wide: Vec<u16>,
    sid: PSID,
}

// SAFETY: `sid` points to memory this value alone owns and frees; it is only read.
unsafe impl Send for Container {}

impl Container {
    fn open(name: String) -> io::Result<Self> {
        let wide = wide(OsStr::new(&name))?;
        let first = RUNNING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_default()
            .insert(name.clone());
        if !first {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "the plugin is already running",
            ));
        }
        // Built before the profile, so every failure releases the name.
        let mut container = Self {
            name,
            wide,
            sid: ptr::null_mut(),
        };
        let text = container.wide.as_ptr();
        // SAFETY: the strings are NUL-terminated, there are no capabilities, and `sid`
        // is writable.
        let mut result = unsafe {
            CreateAppContainerProfile(text, text, text, ptr::null(), 0, &mut container.sid)
        };
        // A profile left by a run that did not end cleanly is used again.
        if result == (0x8007_0000 | ERROR_ALREADY_EXISTS).cast_signed() {
            // SAFETY: as above.
            result = unsafe { DeriveAppContainerSidFromAppContainerName(text, &mut container.sid) };
        }
        if result < 0 {
            return Err(io::Error::other(format!(
                "Windows could not create the plugin's container (0x{result:08x})"
            )));
        }
        Ok(container)
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        // SAFETY: the name is NUL-terminated. A profile that cannot be removed now is
        // used again at the next start.
        unsafe { DeleteAppContainerProfile(self.wide.as_ptr()) };
        if !self.sid.is_null() {
            // SAFETY: the SID came from one of the two calls above, which say to free
            // it with `FreeSid`.
            unsafe { FreeSid(self.sid) };
        }
        if let Some(running) = RUNNING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            running.remove(&self.name);
        }
    }
}

/// Memory that Windows allocated and `LocalFree` releases.
struct Local(*mut core::ffi::c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: the pointer is null or came from a call that says to use `LocalFree`.
        unsafe { LocalFree(self.0) };
    }
}

/// Gives the container `rights` on `folder` and what is in it, replacing what it had.
fn grant(folder: &Path, container: &Container, rights: u32) -> io::Result<()> {
    let path = wide(folder.as_os_str())?;
    let mut old: *mut ACL = ptr::null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: the path is NUL-terminated and the two results are writable.
    let status = unsafe {
        GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut old,
            ptr::null_mut(),
            &mut descriptor,
        )
    };
    succeeded(status)?;
    // `old` points into the descriptor.
    let _descriptor = Local(descriptor);
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: rights,
        grfAccessMode: SET_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: container.sid.cast(),
            ..TRUSTEE_W::default()
        },
    };
    let mut new: *mut ACL = ptr::null_mut();
    // SAFETY: one initialised entry with a live SID, the folder's ACL, a writable result.
    succeeded(unsafe { SetEntriesInAclW(1, &entry, old, &mut new) })?;
    let _new = Local(new.cast());
    // SAFETY: the path is NUL-terminated and `new` is the ACL just built; only the
    // access list is changed.
    succeeded(unsafe {
        SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            new,
            ptr::null(),
        )
    })
}

/// A process attribute list. The values set on it must outlive its use.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0;
        // SAFETY: a null list asks for the size, which the call writes.
        unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), count, 0, &mut size) };
        // Words, for the alignment the list needs.
        let mut words = vec![0_usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: the buffer holds at least `size` bytes.
        check(unsafe {
            InitializeProcThreadAttributeList(words.as_mut_ptr().cast(), count, 0, &mut size)
        })?;
        // Only an initialised list is ever deleted.
        Ok(Self(words))
    }

    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.0.as_mut_ptr().cast()
    }

    fn set<T>(&mut self, attribute: u32, value: &T) -> io::Result<()> {
        // SAFETY: the list is initialised with room for the attribute, and the pointer
        // and size describe `value`, which the caller keeps alive while the list is used.
        check(unsafe {
            UpdateProcThreadAttribute(
                self.list(),
                0,
                attribute as usize,
                ptr::from_ref(value).cast(),
                size_of::<T>(),
                ptr::null_mut(),
                ptr::null(),
            )
        })
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: `new` returns only initialised lists.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

/// `SystemRoot`, which programs need to start, and `LOCALAPPDATA`, without which Windows
/// does not create a container process; Windows points the latter, `TEMP` and `TMP` into
/// the container's own folder. Nothing else of the host's environment is passed on.
fn environment() -> io::Result<Vec<u16>> {
    let mut block = Vec::new();
    for name in ["LOCALAPPDATA", "SystemRoot"] {
        let value =
            std::env::var_os(name).ok_or_else(|| io::Error::other(format!("{name} is not set")))?;
        let mut entry = OsString::from(name);
        entry.push("=");
        entry.push(value);
        block.extend(wide(&entry)?);
    }
    block.push(0);
    Ok(block)
}

/// `text` as NUL-terminated UTF-16.
fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut units: Vec<u16> = text.encode_wide().collect();
    if units.contains(&0) {
        return Err(io::Error::other("a path contains a NUL character"));
    }
    units.push(0);
    Ok(units)
}

/// A call that returns 0 on failure and sets the last error.
fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// A call that returns its error code.
fn succeeded(status: u32) -> io::Result<()> {
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status.cast_signed()));
    }
    Ok(())
}

/// The plugin host and a real container together. Each test uses its own plugin id and
/// its own copy of the test plugin, so it creates its own profile, which is removed
/// when the host is dropped, and changes rights only on temporary folders.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::*;
    use crate::domain::entities::plugin::{PermissionKind, Plugin, ResourceLimits};
    use crate::plugins::runtime::Method;
    use crate::plugins::runtime::host::tests::{fake, plugin_named};
    use crate::plugins::runtime::host::{HostError, PluginHost};

    const TIMEOUT: Duration = Duration::from_secs(20);

    /// The folders of one test plugin.
    struct Installed {
        dir: tempfile::TempDir,
        program: PathBuf,
        storage: PathBuf,
    }

    fn install() -> Installed {
        let dir = tempfile::tempdir().expect("tempdir");
        let (bin, storage) = (dir.path().join("bin"), dir.path().join("storage"));
        fs::create_dir(&bin).expect("bin");
        fs::create_dir(&storage).expect("storage");
        let program = bin.join("plugin.exe");
        fs::copy(fake(), &program).expect("copy");
        Installed {
            dir,
            program,
            storage,
        }
    }

    fn unique(permissions: &[PermissionKind]) -> Plugin {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = format!(
            "test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        plugin_named(&id, permissions)
    }

    fn start(
        installed: &Installed,
        plugin: &Plugin,
        timeout: Duration,
    ) -> Result<PluginHost, HostError> {
        PluginHost::start(
            plugin,
            &installed.program,
            &installed.storage,
            timeout,
            &WindowsAdapter,
        )
    }

    fn call(host: &mut PluginHost, method: &str) -> Value {
        host.call(&Method::new(method).expect("method"), None)
            .unwrap_or_else(|e| panic!("{method}: {e}"))
    }

    fn profile(plugin: &Plugin) -> PathBuf {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA"))
            .join("Packages")
            .join(container_name(plugin.id()))
    }

    #[test]
    fn a_plugin_reaches_its_own_folders_and_nothing_else() {
        let installed = install();
        let other = install();
        let outside = installed.dir.path().join("outside");
        fs::create_dir(&outside).expect("outside");
        fs::write(outside.join("secret.txt"), "fixture").expect("secret");
        fs::write(other.storage.join("other.txt"), "fixture").expect("other");
        // A link the plugin could have left in its storage: granting rights on the
        // storage must not reach through it.
        junction(&installed.storage.join("link"), &outside);
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        let port = listener.local_addr().expect("address").port();
        fs::write(
            installed.storage.join("probe.txt"),
            format!(
                "{}\n{}\n{port}",
                outside.join("secret.txt").display(),
                other.storage.join("other.txt").display()
            ),
        )
        .expect("probe");

        // The other plugin runs first, so that its folder has its own rights.
        let neighbour = unique(&[]);
        let _neighbour = start(&other, &neighbour, TIMEOUT).expect("neighbour");
        let plugin = unique(&[]);
        let mut host = start(&installed, &plugin, TIMEOUT).expect("start");
        assert_eq!(
            call(&mut host, "probe"),
            json!({
                "write_storage": true,
                "read_outside": false,
                "read_other_plugin": false,
                "read_through_link": false,
                "write_program_folder": false,
                "connect_loopback": false,
                // `ERROR_CHILD_PROCESS_BLOCKED`.
                "start_process": 367,
            })
        );
        let names = call(&mut host, "env");
        for name in names.as_array().expect("names") {
            let name = name.as_str().expect("name");
            assert!(
                ["SystemRoot", "LOCALAPPDATA", "TEMP", "TMP"].contains(&name),
                "the host's environment leaked: {name}"
            );
        }
        fs::write(installed.storage.join("here"), "").expect("marker");
        assert_eq!(call(&mut host, "cwd"), json!(true));
    }

    /// `mklink /J`: unlike a symbolic link, a junction needs no privilege.
    fn junction(link: &Path, target: &Path) {
        let made = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .expect("mklink");
        assert!(made.status.success(), "junction");
    }

    #[test]
    fn a_storage_folder_that_is_a_link_is_refused() {
        let mut installed = install();
        let elsewhere = installed.dir.path().join("elsewhere");
        fs::create_dir(&elsewhere).expect("folder");
        installed.storage = installed.dir.path().join("linked");
        junction(&installed.storage, &elsewhere);
        let error = start(&installed, &unique(&[]), TIMEOUT)
            .err()
            .expect("refused");
        assert!(matches!(error, HostError::LinkedStorage), "{error}");
    }

    #[test]
    fn a_plugin_that_times_out_is_ended() {
        let installed = install();
        // With this file present the plugin writes to it instead of answering.
        let beat = installed.storage.join("beat");
        fs::write(&beat, "").expect("marker");
        let mut host = start(&installed, &unique(&[]), Duration::from_secs(5)).expect("start");
        let method = Method::new("echo").expect("method");
        let error = host.call(&method, None).expect_err("never answers");
        assert!(matches!(error, HostError::Timeout), "{error}");
        // The host still exists: stopping the plugin is what ended its process.
        let length = || fs::metadata(&beat).expect("beat").len();
        thread::sleep(Duration::from_millis(200));
        let stopped = length();
        assert!(stopped > 0, "the plugin's process never ran");
        thread::sleep(Duration::from_millis(500));
        assert_eq!(length(), stopped, "it is still running");
    }

    /// The parent must not keep the child's ends of the pipes, or the end of the
    /// plugin's output would never be seen.
    #[test]
    fn a_plugin_that_exits_is_seen_to_have_ended() {
        let installed = install();
        let mut host = start(&installed, &unique(&[]), TIMEOUT).expect("start");
        let method = Method::new("exit").expect("method");
        let error = host.call(&method, None).expect_err("gone");
        assert!(matches!(error, HostError::Closed), "{error}");
    }

    /// A plugin that answers whether it could open the user's environment variables in
    /// the registry. It lives here because it needs `unsafe` code.
    const REGISTRY_PROBE: &str = r##"
use std::io::{BufRead, Write};

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(key: isize, sub: *const u16, options: u32, access: u32, out: *mut isize) -> u32;
}

fn main() {
    let name: Vec<u16> = "Environment\0".encode_utf16().collect();
    let mut key = 0;
    // HKEY_CURRENT_USER, KEY_READ.
    let status = unsafe { RegOpenKeyExW(-2147483647, name.as_ptr(), 0, 0x20019, &mut key) };
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).unwrap();
    println!(r#"{{"jsonrpc":"2.0","id":1,"result":{}}}"#, status == 0);
    std::io::stdout().flush().unwrap();
    std::io::stdin().lock().read_line(&mut line).unwrap();
}
"##;

    #[test]
    fn a_plugin_cannot_read_the_users_registry() {
        let installed = install();
        let source = installed.dir.path().join("probe.rs");
        fs::write(&source, REGISTRY_PROBE).expect("source");
        let built = Command::new("rustc")
            .arg("--edition=2024")
            .arg("-o")
            .arg(&installed.program)
            .arg(&source)
            .status()
            .expect("rustc runs");
        assert!(built.success(), "the probe builds");
        let mut host = start(&installed, &unique(&[]), TIMEOUT).expect("start");
        assert_eq!(call(&mut host, "registry"), json!(false));
    }

    #[test]
    fn memory_above_the_limit_is_refused() {
        for (megabytes, allowed) in [(128, false), (1024, true)] {
            let installed = install();
            let mut plugin = unique(&[]);
            plugin.set_limits(ResourceLimits::new(100, megabytes).expect("limits"));
            let mut host = start(&installed, &plugin, TIMEOUT).expect("start");
            assert_eq!(
                call(&mut host, "allocate"),
                json!(allowed),
                "{megabytes} MB"
            );
        }
    }

    #[test]
    fn the_profile_lives_only_while_the_one_process_runs() {
        let installed = install();
        let plugin = unique(&[]);
        let mut host = start(&installed, &plugin, TIMEOUT).expect("start");
        call(&mut host, "echo");
        assert!(profile(&plugin).exists(), "no profile");
        let second = start(&installed, &plugin, TIMEOUT).err().expect("second");
        assert!(
            matches!(&second, HostError::Start(e) if e.kind() == io::ErrorKind::AlreadyExists),
            "{second}"
        );
        // The refused start did not take the running one's profile away.
        assert!(profile(&plugin).exists());
        drop(host);
        let deadline = Instant::now() + TIMEOUT;
        while profile(&plugin).exists() {
            assert!(Instant::now() < deadline, "the profile remains");
            thread::sleep(Duration::from_millis(50));
        }
        start(&installed, &plugin, TIMEOUT).expect("again");
    }

    #[test]
    fn a_process_that_cannot_join_the_job_is_not_started() {
        let installed = install();
        // A file handle is not a job.
        let file = File::create(installed.dir.path().join("file")).expect("file");
        let program = installed.program.canonicalize().expect("program");
        let launch = Launch {
            plugin_id: &format!("test-{}-nojob", std::process::id()),
            program: &program,
            storage: &installed.storage,
            limits: unique(&[]).limits(),
        };
        assert!(super::start(&launch, &OwnedHandle::from(file)).is_err());
        // Nothing is running the program, so it can be removed.
        fs::remove_file(&installed.program).expect("not in use");
    }
}
