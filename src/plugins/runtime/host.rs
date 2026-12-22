//! Runs one external-process plugin and calls it over its stdio (`SECURITY.md` §9.3).
//!
//! The program is started directly, never through a shell, with no arguments and its
//! storage folder as working directory, by a [`ProcessContainer`], which cuts it off
//! from the user's files and network and holds it to the plugin's limits (ADR 0006).
//! Every reply is read with the bounds and checks of the message layer, a call ends by
//! its timeout even when the plugin stops reading, and anything but the awaited reply or
//! a notification (which is ignored) stops the plugin. The host offers plugins no
//! methods, so a plugin that declares access to files, the network or devices is not
//! started.

use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{MAX_FRAME_BYTES, Message, Method, RequestId, RpcError, decode, encode};
use crate::domain::entities::plugin::{PermissionKind, Plugin, PluginRuntime};
use crate::platform::abstraction::{Contained, Launch, ProcessContainer};

/// Why a plugin could not be started or called.
#[derive(Debug)]
pub enum HostError {
    /// The user has not enabled the plugin, so its permissions are not granted.
    NotEnabled,
    /// The plugin is not an external process.
    NotAProcess,
    /// The program is not an absolute path, is a script a shell would run, or shares its
    /// folder with the storage the plugin can write.
    UnsafeProgram,
    /// The storage folder is a link. Whatever it leads to would be handed to the plugin.
    LinkedStorage,
    /// The plugin declares access that nothing can give it yet.
    Unavailable(PermissionKind),
    /// The process could not be started.
    Start(io::Error),
    /// The message to send is too long.
    Encode,
    /// The plugin refused the call; it keeps running.
    Refused(RpcError),
    /// No reply in time. The plugin was stopped.
    Timeout,
    /// The plugin sent something else than a reply. It was stopped.
    Protocol(&'static str),
    /// The plugin is no longer running.
    Closed,
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotEnabled => f.write_str("the plugin is not enabled"),
            Self::NotAProcess => f.write_str("the plugin is not an external process"),
            Self::UnsafeProgram => f.write_str("the plugin's program cannot be run safely"),
            Self::LinkedStorage => f.write_str("the plugin's storage folder is a link"),
            Self::Unavailable(kind) => {
                let access = match kind {
                    PermissionKind::FilesystemAccess => "files",
                    PermissionKind::NetworkAccess => "the network",
                    PermissionKind::DeviceAccess => "devices",
                    PermissionKind::ProcessExecution | PermissionKind::ResourceUsage => "that",
                };
                write!(f, "plugins cannot be given access to {access} yet")
            }
            Self::Start(e) => write!(f, "the plugin could not be started: {e}"),
            Self::Encode => f.write_str("the message for the plugin is too long"),
            // The plugin's own words stay out: they are untrusted and unbounded.
            Self::Refused(e) => write!(f, "the plugin refused the call (code {})", e.code()),
            Self::Timeout => f.write_str("the plugin did not answer in time and was stopped"),
            Self::Protocol(why) => write!(f, "the plugin was stopped: {why}"),
            Self::Closed => f.write_str("the plugin is not running"),
        }
    }
}

impl std::error::Error for HostError {}

/// A batch or command script runs through `cmd.exe`, a shell.
fn is_script(program: &Path) -> bool {
    program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"))
}

/// A running plugin. Dropping it stops the process.
pub struct PluginHost {
    /// Ends the whole process tree when dropped; `None` once stopped.
    guard: Option<Box<dyn Send>>,
    /// `None` once stopped.
    pipes: Option<Pipes>,
    timeout: Duration,
    next_id: i64,
}

/// The threads that write to and read from the process, so that neither can hold a call
/// past its timeout.
struct Pipes {
    to_plugin: SyncSender<String>,
    from_plugin: Receiver<Vec<u8>>,
}

impl PluginHost {
    /// Starts `program`, the installed executable of `plugin`, in its storage `folder`,
    /// contained by `container`. Each call to it may take `timeout`. `program`'s folder
    /// must be one MigrateX owns for this plugin: the plugin may read all of it.
    pub fn start(
        plugin: &Plugin,
        program: &Path,
        folder: &Path,
        timeout: Duration,
        container: &dyn ProcessContainer,
    ) -> Result<Self, HostError> {
        if !plugin.is_enabled() {
            return Err(HostError::NotEnabled);
        }
        if plugin.runtime() != PluginRuntime::ExternalProcess {
            return Err(HostError::NotAProcess);
        }
        let mut child_processes = false;
        for permission in plugin.permissions() {
            match permission.kind {
                PermissionKind::ProcessExecution => child_processes = true,
                // The limits always apply.
                PermissionKind::ResourceUsage => {}
                kind => return Err(HostError::Unavailable(kind)),
            }
        }
        if !program.is_absolute() {
            return Err(HostError::UnsafeProgram);
        }
        // The file the name leads to: a trailing dot or a link could hide a script.
        let target = program.canonicalize().map_err(HostError::Start)?;
        if is_script(&target) {
            return Err(HostError::UnsafeProgram);
        }
        // A plugin can write its storage, so it may have turned it into a link (a
        // junction counts as one here) to have rights granted somewhere else.
        let storage_type = folder.symlink_metadata().map_err(HostError::Start)?;
        if storage_type.file_type().is_symlink() {
            return Err(HostError::LinkedStorage);
        }
        // A plugin must not be able to rewrite its own program.
        let program_folder = target.parent().ok_or(HostError::UnsafeProgram)?;
        let storage = folder.canonicalize().map_err(HostError::Start)?;
        if program_folder.starts_with(&storage) || storage.starts_with(program_folder) {
            return Err(HostError::UnsafeProgram);
        }
        let Contained {
            stdin,
            stdout,
            guard,
        } = container
            .launch(&Launch {
                plugin_id: plugin.id(),
                // The checked file, not the name that led to it.
                program: &target,
                storage: folder,
                limits: plugin.limits(),
                child_processes,
            })
            .map_err(HostError::Start)?;
        // Dropping the guard stops the process, also when this fails.
        let pipes = Pipes::open(stdin, stdout).map_err(HostError::Start)?;
        Ok(Self {
            guard: Some(guard),
            pipes: Some(pipes),
            timeout,
            next_id: 0,
        })
    }

    /// Calls `method` and waits for its result. Every error but `Refused` and `Encode`
    /// stops the plugin, and later calls answer `Closed`.
    pub fn call(&mut self, method: &Method, params: Option<Value>) -> Result<Value, HostError> {
        let Some(pipes) = &self.pipes else {
            return Err(HostError::Closed);
        };
        self.next_id += 1;
        let id = RequestId::Number(self.next_id);
        let request = Message::Request {
            id: id.clone(),
            method: method.clone(),
            params,
        };
        let line = encode(&request).map_err(|_| HostError::Encode)?;
        let reply = pipes.exchange(line, &id, Instant::now() + self.timeout);
        if !matches!(reply, Ok(_) | Err(HostError::Refused(_))) {
            self.stop();
        }
        reply
    }

    /// Ends the process and what it started.
    fn stop(&mut self) {
        self.pipes = None;
        self.guard = None;
    }
}

impl Drop for PluginHost {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Pipes {
    fn open(mut stdin: Box<dyn Write + Send>, stdout: Box<dyn Read + Send>) -> io::Result<Self> {
        let (to_plugin, outgoing) = sync_channel::<String>(1);
        thread::Builder::new()
            .name("plugin-stdin".to_owned())
            .spawn(move || {
                for line in outgoing {
                    if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() {
                        break;
                    }
                }
            })?;
        // One line waits at most: a plugin that floods is held back by its own pipe.
        let (incoming, from_plugin) = sync_channel(1);
        thread::Builder::new()
            .name("plugin-stdout".to_owned())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut line = Vec::new();
                    // The longest frame and its newline; a longer line arrives cut,
                    // without one, and the message layer or the check below refuses it.
                    let limit = MAX_FRAME_BYTES as u64 + 2;
                    match reader.by_ref().take(limit).read_until(b'\n', &mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {}
                    }
                    let whole = line.ends_with(b"\n");
                    if whole {
                        line.pop();
                    }
                    if incoming.send(line).is_err() || !whole {
                        break;
                    }
                }
            })?;
        Ok(Self {
            to_plugin,
            from_plugin,
        })
    }

    /// Sends `line` and returns the reply to `id`.
    fn exchange(&self, line: String, id: &RequestId, until: Instant) -> Result<Value, HostError> {
        // The writer takes one line per call, so there is room unless it has ended.
        self.to_plugin
            .try_send(line)
            .map_err(|_| HostError::Closed)?;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(HostError::Timeout);
            }
            let frame = self.from_plugin.recv_timeout(left).map_err(|e| match e {
                RecvTimeoutError::Timeout => HostError::Timeout,
                RecvTimeoutError::Disconnected => HostError::Closed,
            })?;
            let frame = frame.strip_suffix(b"\r").unwrap_or(&frame);
            match decode(frame) {
                Ok(Message::Notification { .. }) => {}
                Ok(Message::Success { id: got, result }) if got == *id => return Ok(result),
                Ok(Message::Failure {
                    id: Some(got),
                    error,
                }) if got == *id => return Err(HostError::Refused(error)),
                Ok(Message::Request { .. }) => {
                    return Err(HostError::Protocol("it asked the host for a method"));
                }
                Ok(_) => return Err(HostError::Protocol("it replied to another call")),
                Err(_) => return Err(HostError::Protocol("it sent an unreadable message")),
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};

    use serde_json::json;

    use super::*;
    use crate::domain::entities::plugin::{
        PermissionRisk, PluginOrigin, PluginPermission, PluginRelease, PluginSettings,
        PluginSource, ReleaseChannel, ResourceLimits,
    };

    const TIMEOUT: Duration = Duration::from_secs(20);

    /// A plugin for these tests, std only: the method says how it behaves.
    const FAKE: &str = r##"
use std::io::{BufRead, Write};
use std::time::Duration;

fn main() {
    let forever = Duration::from_secs(60);
    // Proof of life for the drop test, until killed (or for a minute).
    if std::path::Path::new("beat").exists() {
        for _ in 0..1200 {
            let mut log = std::fs::OpenOptions::new().append(true).open("beat").unwrap();
            log.write_all(b".").unwrap();
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    if std::path::Path::new("deaf").exists() {
        std::thread::sleep(forever);
    }
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let method = line.split(r#""method":""#).nth(1).unwrap().split('"').next().unwrap();
        let id: i64 = line.split(r#""id":"#).nth(1).unwrap()
            .split([',', '}']).next().unwrap().parse().unwrap();
        let reply = |id: i64, result: String| {
            format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#)
        };
        let answer = match method {
            "echo" => reply(id, format!("{id}")),
            "env" => {
                let names: Vec<String> =
                    std::env::vars().map(|(name, _)| format!("\"{name}\"")).collect();
                reply(id, format!("[{}]", names.join(",")))
            }
            "cwd" => reply(id, format!("{}", std::path::Path::new("here").exists())),
            "allocate" => {
                let allowed = Vec::<u8>::new().try_reserve_exact(256 << 20).is_ok();
                reply(id, format!("{allowed}"))
            }
            "probe" => {
                // Tries what `probe.txt` names: a secret, another plugin's file, a port.
                let text = std::fs::read_to_string("probe.txt").unwrap();
                let mut lines = text.lines();
                let secret = lines.next().unwrap();
                let other = lines.next().unwrap();
                let port: u16 = lines.next().unwrap().parse().unwrap();
                let own = std::env::current_exe().unwrap();
                let results = [
                    ("write_storage", std::fs::write("note", "x").is_ok()),
                    ("read_outside", std::fs::read(secret).is_ok()),
                    ("read_other_plugin", std::fs::read(other).is_ok()),
                    ("read_through_link", std::fs::read("link/secret.txt").is_ok()),
                    ("write_program_folder",
                        std::fs::write(own.with_file_name("new"), "x").is_ok()),
                    ("connect_loopback", std::net::TcpStream::connect_timeout(
                        &([127, 0, 0, 1], port).into(), Duration::from_secs(3)).is_ok()),
                    ("start_process", std::process::Command::new(&own)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .spawn().map(|mut c| c.kill()).is_ok()),
                ];
                let fields: Vec<String> =
                    results.iter().map(|(name, ok)| format!("\"{name}\":{ok}")).collect();
                reply(id, format!("{{{}}}", fields.join(",")))
            }
            "notify" => format!(
                "{{\"jsonrpc\":\"2.0\",\"method\":\"progress\"}}\r\n{}\r",
                reply(id, "1".into())
            ),
            "fail" => format!(
                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":7,"message":"no"}}}}"#
            ),
            "wrongid" => reply(id + 100, "1".into()),
            "request" => r#"{"jsonrpc":"2.0","id":1,"method":"read_files"}"#.to_owned(),
            "garbage" => "hello".to_owned(),
            "flood" => "x".repeat(3 << 20),
            "chatter" => loop {
                let _ = writeln!(out, r#"{{"jsonrpc":"2.0","method":"tick"}}"#);
            },
            "exit" => return,
            "spawn" => {
                std::fs::write("beat", "").unwrap();
                std::process::Command::new(std::env::current_exe().unwrap())
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .unwrap();
                std::thread::sleep(forever);
                return;
            }
            _ => {
                std::thread::sleep(forever);
                return;
            }
        };
        writeln!(out, "{answer}").unwrap();
        out.flush().unwrap();
    }
}
"##;

    /// The fake plugin, compiled once per test run beside the test binary, so under
    /// `target/`: a static's temporary folder would never be removed.
    pub(crate) fn fake() -> &'static Path {
        static FAKE_PLUGIN: OnceLock<PathBuf> = OnceLock::new();
        FAKE_PLUGIN.get_or_init(|| {
            let test_binary = std::env::current_exe().expect("test binary");
            let dir = test_binary.parent().expect("folder").join("fake-plugin");
            std::fs::create_dir_all(&dir).expect("folder");
            let source = dir.join("fake.rs");
            std::fs::write(&source, FAKE).expect("source");
            let program = dir.join(format!("fake{}", std::env::consts::EXE_SUFFIX));
            let built = Command::new("rustc")
                .arg("--edition=2024")
                .arg("-o")
                .arg(&program)
                .arg(&source)
                .status()
                .expect("rustc runs");
            assert!(built.success(), "the fake plugin builds");
            program
        })
    }

    fn build(id: &str, runtime: PluginRuntime, kinds: &[PermissionKind], enabled: bool) -> Plugin {
        let permissions: Vec<PluginPermission> = kinds
            .iter()
            .map(|&kind| PluginPermission {
                kind,
                scope: "for a test".to_owned(),
                risk: PermissionRisk::Low,
            })
            .collect();
        let mut plugin = Plugin::new(
            id,
            "Fake",
            runtime,
            PluginRelease {
                version: "1.0.0".to_owned(),
                permissions: permissions.clone(),
                dependencies: vec![],
                origin: PluginOrigin {
                    source: PluginSource::LocalFile,
                    signature_valid: false,
                },
            },
            PluginSettings {
                channel: ReleaseChannel::Stable,
                limits: ResourceLimits::new(25, 256).expect("limits"),
            },
        )
        .expect("plugin");
        if enabled {
            for permission in &permissions {
                plugin.grant(permission).expect("grant");
            }
            plugin.enable().expect("enable");
        }
        plugin
    }

    /// An enabled external-process plugin with its permissions granted.
    pub(crate) fn plugin_named(id: &str, kinds: &[PermissionKind]) -> Plugin {
        build(id, PluginRuntime::ExternalProcess, kinds, true)
    }

    fn plugin(runtime: PluginRuntime, enabled: bool) -> Plugin {
        build("fake", runtime, &[], enabled)
    }

    /// Starts without containment, which the platform's own tests cover, and records
    /// what the host asked for and whether it let go of the guard.
    #[derive(Default)]
    struct FakeContainer {
        asked: std::sync::Mutex<Option<(String, ResourceLimits, bool)>>,
        released: Arc<AtomicBool>,
    }

    struct Guard(Child, Arc<AtomicBool>);

    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
            self.1.store(true, Ordering::SeqCst);
        }
    }

    impl ProcessContainer for FakeContainer {
        fn launch(&self, launch: &Launch<'_>) -> io::Result<Contained> {
            *self.asked.lock().expect("asked") = Some((
                launch.plugin_id.to_owned(),
                launch.limits,
                launch.child_processes,
            ));
            let mut child = Command::new(launch.program)
                .current_dir(launch.storage)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            Ok(Contained {
                stdin: Box::new(child.stdin.take().expect("stdin")),
                stdout: Box::new(child.stdout.take().expect("stdout")),
                guard: Box::new(Guard(child, self.released.clone())),
            })
        }
    }

    fn start(folder: &Path, timeout: Duration) -> PluginHost {
        let plugin = plugin(PluginRuntime::ExternalProcess, true);
        let container = FakeContainer::default();
        PluginHost::start(&plugin, fake(), folder, timeout, &container).expect("start")
    }

    fn call(host: &mut PluginHost, method: &str) -> Result<Value, HostError> {
        host.call(&Method::new(method).expect("method"), None)
    }

    #[test]
    fn calls_get_their_own_replies() {
        let folder = tempfile::tempdir().expect("tempdir");
        let mut host = start(folder.path(), TIMEOUT);
        assert_eq!(call(&mut host, "echo").expect("first"), json!(1));
        assert_eq!(call(&mut host, "echo").expect("second"), json!(2));
        // A notification is skipped, CRLF line ends are read.
        assert_eq!(call(&mut host, "notify").expect("notified"), json!(1));
        // A refusal is the plugin's answer: it keeps running.
        let refused = call(&mut host, "fail").expect_err("refused");
        assert!(
            matches!(&refused, HostError::Refused(e) if e.code() == 7),
            "{refused}"
        );
        assert_eq!(call(&mut host, "echo").expect("still there"), json!(5));
    }

    #[test]
    fn the_plugin_runs_in_its_storage_folder() {
        let folder = tempfile::tempdir().expect("tempdir");
        std::fs::write(folder.path().join("here"), "").expect("marker");
        let mut host = start(folder.path(), TIMEOUT);
        assert_eq!(call(&mut host, "cwd").expect("cwd"), json!(true));
    }

    #[test]
    fn anything_but_the_reply_stops_the_plugin() {
        let folder = tempfile::tempdir().expect("tempdir");
        for method in ["wrongid", "request", "garbage", "flood", "exit"] {
            let mut host = start(folder.path(), TIMEOUT);
            let error = call(&mut host, method).expect_err(method);
            let expected = match method {
                "exit" => matches!(error, HostError::Closed),
                _ => matches!(error, HostError::Protocol(_)),
            };
            assert!(expected, "{method}: {error}");
            assert!(matches!(call(&mut host, "echo"), Err(HostError::Closed)));
        }
    }

    #[test]
    fn a_call_ends_by_its_timeout() {
        let folder = tempfile::tempdir().expect("tempdir");
        // Silence, and notifications without end.
        for method in ["hang", "chatter"] {
            let mut host = start(folder.path(), Duration::from_secs(2));
            let started = Instant::now();
            let error = call(&mut host, method).expect_err(method);
            assert!(matches!(error, HostError::Timeout), "{method}: {error}");
            assert!(started.elapsed() < Duration::from_secs(10), "{method}");
        }
    }

    /// A plugin that never reads: the message is larger than the pipe holds.
    #[test]
    fn a_plugin_that_does_not_read_cannot_block_the_host() {
        let folder = tempfile::tempdir().expect("tempdir");
        std::fs::write(folder.path().join("deaf"), "").expect("marker");
        let mut host = start(folder.path(), Duration::from_secs(2));
        let big = json!(["x".repeat(MAX_FRAME_BYTES / 2)]);
        let method = Method::new("echo").expect("method");
        let error = host.call(&method, Some(big)).expect_err("deaf");
        assert!(matches!(error, HostError::Timeout), "{error}");
        assert!(matches!(call(&mut host, "echo"), Err(HostError::Closed)));
    }

    #[test]
    fn a_message_too_long_is_not_sent_and_the_plugin_keeps_running() {
        let folder = tempfile::tempdir().expect("tempdir");
        let mut host = start(folder.path(), TIMEOUT);
        let method = Method::new("echo").expect("method");
        let long = json!(["x".repeat(MAX_FRAME_BYTES)]);
        assert!(matches!(
            host.call(&method, Some(long)),
            Err(HostError::Encode)
        ));
        call(&mut host, "echo").expect("still there");
    }

    #[test]
    fn dropping_the_host_stops_the_process() {
        let folder = tempfile::tempdir().expect("tempdir");
        let beat = folder.path().join("beat");
        std::fs::write(&beat, "").expect("marker");
        let host = start(folder.path(), TIMEOUT);
        let length = || std::fs::metadata(&beat).expect("beat").len();
        let deadline = Instant::now() + TIMEOUT;
        while length() == 0 {
            assert!(Instant::now() < deadline, "the plugin never ran");
            thread::sleep(Duration::from_millis(20));
        }
        drop(host);
        let stopped = length();
        thread::sleep(Duration::from_millis(500));
        assert_eq!(length(), stopped, "it is still running");
    }

    #[test]
    fn only_an_enabled_process_plugin_with_a_real_program_starts() {
        let folder = tempfile::tempdir().expect("tempdir");
        let start = |plugin: &Plugin, program: &Path| {
            PluginHost::start(
                plugin,
                program,
                folder.path(),
                TIMEOUT,
                &FakeContainer::default(),
            )
            .err()
        };
        let good = plugin(PluginRuntime::ExternalProcess, true);
        let disabled = plugin(PluginRuntime::ExternalProcess, false);
        assert!(matches!(
            start(&disabled, fake()),
            Some(HostError::NotEnabled)
        ));
        let other = plugin(PluginRuntime::WebAssembly, true);
        assert!(matches!(
            start(&other, fake()),
            Some(HostError::NotAProcess)
        ));
        assert!(matches!(
            start(&good, Path::new("fake.exe")),
            Some(HostError::UnsafeProgram)
        ));
        for name in ["run.BAT", "run.cmd"] {
            let script = folder.path().join(name);
            std::fs::write(&script, "@echo off").expect("script");
            assert!(
                matches!(start(&good, &script), Some(HostError::UnsafeProgram)),
                "{name}"
            );
        }
        assert!(matches!(
            start(&good, &folder.path().join("missing")),
            Some(HostError::Start(_))
        ));
        // A program the plugin could rewrite: in its storage, or storage beside it.
        let inside = folder.path().join("plugin.exe");
        std::fs::copy(fake(), &inside).expect("copy");
        assert!(matches!(
            start(&good, &inside),
            Some(HostError::UnsafeProgram)
        ));
        for kind in [
            PermissionKind::FilesystemAccess,
            PermissionKind::NetworkAccess,
            PermissionKind::DeviceAccess,
        ] {
            let asks = plugin_named("asks", &[PermissionKind::ProcessExecution, kind]);
            assert!(
                matches!(start(&asks, fake()), Some(HostError::Unavailable(k)) if k == kind),
                "{kind:?}"
            );
        }
    }

    /// Lines already waiting do not buy time: the deadline is checked before each.
    #[test]
    fn a_waiting_line_does_not_outlive_the_deadline() {
        let (to_plugin, _outgoing) = sync_channel(1);
        let (incoming, from_plugin) = sync_channel(1);
        incoming
            .send(br#"{"jsonrpc":"2.0","id":1,"result":1}"#.to_vec())
            .expect("queued");
        let pipes = Pipes {
            to_plugin,
            from_plugin,
        };
        let id = RequestId::Number(1);
        let reply = pipes.exchange(String::new(), &id, Instant::now());
        assert!(matches!(reply, Err(HostError::Timeout)), "{reply:?}");
    }

    #[test]
    fn the_plugins_limits_apply_until_the_host_stops_the_plugin() {
        let folder = tempfile::tempdir().expect("tempdir");
        let plugin = plugin(PluginRuntime::ExternalProcess, true);
        let container = FakeContainer::default();
        let released = || container.released.load(Ordering::SeqCst);
        let mut host = PluginHost::start(
            &plugin,
            fake(),
            folder.path(),
            Duration::from_secs(2),
            &container,
        )
        .expect("start");
        let asked = container.asked.lock().expect("asked").clone();
        assert_eq!(asked, Some(("fake".to_owned(), plugin.limits(), false)));
        call(&mut host, "echo").expect("echo");
        assert!(!released());
        // While the host still exists: what the plugin started must not outlive this.
        call(&mut host, "hang").expect_err("timeout");
        assert!(released());
    }
}
