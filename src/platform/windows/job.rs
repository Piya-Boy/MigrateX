//! Runs a process inside a job object, so that it and every process it starts stay
//! within CPU and memory limits and end together (`SECURITY.md` §9.3). One of the
//! files allowed to contain `unsafe` code (ADR 0003, amended).
//!
//! A job limits resources; it is not a sandbox. The process keeps the user's rights.
#![expect(
    unsafe_code,
    reason = "Win32 job object and thread calls through windows-sys (ADR 0003)"
)]

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::ptr;

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE,
    JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOBOBJECTINFOCLASS, JobObjectCpuRateControlInformation, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
};

use super::WindowsAdapter;
use crate::domain::entities::plugin::ResourceLimits;
use crate::platform::abstraction::{Contained, ProcessContainer};

impl ProcessContainer for WindowsAdapter {
    fn spawn_contained(
        &self,
        command: &mut Command,
        limits: ResourceLimits,
    ) -> io::Result<Contained> {
        let job = limited_job(limits)?;
        let child = spawn_into(&job, command)?;
        Ok(Contained {
            child,
            // Closing the last handle to the job ends every process in it.
            guard: Box::new(job),
        })
    }
}

/// An unnamed job with the limits set, whose handle no child inherits.
fn limited_job(limits: ResourceLimits) -> io::Result<OwnedHandle> {
    // SAFETY: null attributes and a null name are documented as allowed.
    let raw = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a new, open handle that nothing else owns.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };

    let mut memory = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // The job-wide memory limit: children share it rather than each getting their own.
    memory.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_JOB_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    memory.JobMemoryLimit = usize::try_from(u64::from(limits.memory_mb()) << 20)
        .map_err(|_| io::Error::other("the memory limit does not fit this computer"))?;
    set(&job, JobObjectExtendedLimitInformation, &memory)?;

    // A hard cap on the share of all processors, in hundredths of a percent.
    let cpu = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
        ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
        Anonymous: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0 {
            CpuRate: limits.cpu_percent() * 100,
        },
    };
    set(&job, JobObjectCpuRateControlInformation, &cpu)?;
    Ok(job)
}

/// `info` must be the structure that `class` names.
fn set<T>(job: &OwnedHandle, class: JOBOBJECTINFOCLASS, info: &T) -> io::Result<()> {
    let size = u32::try_from(size_of::<T>()).map_err(io::Error::other)?;
    // SAFETY: the handle is open, and the pointer and size describe `info`, which the
    // call only reads.
    let ok = unsafe {
        SetInformationJobObject(job.as_raw_handle(), class, ptr::from_ref(info).cast(), size)
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Starts `command` suspended and without a console window, puts it in `job`, and only
/// then lets it run, so it never runs outside the job. A process that cannot be put in
/// the job is ended.
fn spawn_into(job: &OwnedHandle, command: &mut Command) -> io::Result<Child> {
    let mut child = command
        .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
        .spawn()?;
    // SAFETY: both handles are open for the duration of the call.
    let assigned = unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) };
    let started = if assigned == 0 {
        Err(io::Error::last_os_error())
    } else {
        resume(child.id())
    };
    if let Err(error) = started {
        // Dropping a `Child` does not end its process. Both fail only if it has ended.
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok(child)
}

/// Resumes the suspended thread of the new process. `std` does not hand out its handle,
/// so it is found by its owner among the system's threads. Fails when no thread of the
/// process was suspended.
fn resume(process: u32) -> io::Result<()> {
    // SAFETY: takes no pointers; the result is checked before use.
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a new, open handle that nothing else owns.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut entry = THREADENTRY32 {
        dwSize: u32::try_from(size_of::<THREADENTRY32>()).map_err(io::Error::other)?,
        ..THREADENTRY32::default()
    };
    let mut resumed = false;
    // SAFETY: the snapshot is open and `entry` is writable with `dwSize` set.
    let mut more = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) };
    while more != 0 {
        if entry.th32OwnerProcessID == process {
            // SAFETY: takes no pointers; the result is checked before use.
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if thread.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `thread` is a new, open handle that nothing else owns.
            let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
            // SAFETY: the handle is open with the right to resume.
            let was_suspended = unsafe { ResumeThread(thread.as_raw_handle()) };
            if was_suspended == u32::MAX {
                return Err(io::Error::last_os_error());
            }
            resumed |= was_suspended > 0;
        }
        // SAFETY: as for `Thread32First`.
        more = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) };
    }
    if !resumed {
        return Err(io::Error::other("the new process had no suspended thread"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File, OpenOptions};
    use std::io::Write;
    use std::path::Path;
    use std::process::Stdio;
    use std::thread;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::System::JobObjects::QueryInformationJobObject;

    use super::*;
    use crate::domain::entities::plugin::PluginRuntime;
    use crate::plugins::runtime::Method;
    use crate::plugins::runtime::host::tests::{fake, plugin};
    use crate::plugins::runtime::host::{HostError, PluginHost};

    const ROLE: &str = "MIGRATEX_JOB_CHILD";

    /// Not a test of its own: the process the tests below start, told what to do by an
    /// environment variable.
    #[test]
    fn child() {
        let Ok(role) = std::env::var(ROLE) else {
            return;
        };
        let (role, argument) = role.split_once('=').expect("role");
        match role {
            "allocate" => {
                let bytes = argument.parse::<usize>().expect("megabytes") << 20;
                let refused = Vec::<u8>::new().try_reserve_exact(bytes).is_err();
                std::process::exit(if refused { 3 } else { 0 });
            }
            "parent" => {
                let mut grandchild = as_child(&std::env::current_exe().expect("exe"));
                grandchild.env(ROLE, format!("beat={argument}"));
                // Waits for it: the test ends both through the job.
                grandchild.status().expect("grandchild");
            }
            _ => {
                for _ in 0..1200 {
                    let mut log = OpenOptions::new().append(true).open(argument).expect("log");
                    log.write_all(b".").expect("beat");
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }

    /// `exe`, this test binary or a copy of it, set to run only [`child`].
    fn as_child(exe: &Path) -> Command {
        let mut command = Command::new(exe);
        let name = concat!(module_path!(), "::child");
        let name = name.split_once("::").expect("crate name").1;
        command
            .args(["--exact", name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn limits(cpu: u32, memory: u32) -> ResourceLimits {
        ResourceLimits::new(cpu, memory).expect("limits")
    }

    fn contained(role: &str, limits: ResourceLimits) -> Contained {
        let mut command = as_child(&std::env::current_exe().expect("exe"));
        command.env(ROLE, role);
        WindowsAdapter
            .spawn_contained(&mut command, limits)
            .expect("contained")
    }

    #[test]
    fn memory_above_the_limit_is_refused() {
        for (limit, code) in [(128, 3), (1024, 0)] {
            let mut run = contained("allocate=256", limits(100, limit));
            let status = run.child.wait().expect("ended");
            assert_eq!(status.code(), Some(code), "under {limit} MB");
        }
    }

    #[test]
    fn dropping_the_guard_ends_the_processes_it_started_too() {
        let dir = tempfile::tempdir().expect("tempdir");
        let log = dir.path().join("beats");
        File::create(&log).expect("log");
        let mut run = contained(&format!("parent={}", log.display()), limits(100, 1024));
        let length = || fs::metadata(&log).expect("log").len();
        let deadline = Instant::now() + Duration::from_secs(20);
        while length() == 0 {
            assert!(Instant::now() < deadline, "the grandchild never ran");
            thread::sleep(Duration::from_millis(20));
        }
        drop(run.guard);
        // Watch the log before waiting for the parent, which waits for the grandchild:
        // waiting first would outlast a grandchild that was never ended.
        thread::sleep(Duration::from_millis(200));
        let stopped = length();
        thread::sleep(Duration::from_millis(500));
        assert_eq!(length(), stopped, "the grandchild is still running");
        run.child.wait().expect("ended");
    }

    /// The plugin host and a real job together.
    #[test]
    fn a_plugin_that_times_out_takes_what_it_started_with_it() {
        let folder = tempfile::tempdir().expect("tempdir");
        let plugin = plugin(PluginRuntime::ExternalProcess, true);
        let mut host = PluginHost::start(
            &plugin,
            fake(),
            folder.path(),
            Duration::from_secs(3),
            &WindowsAdapter,
        )
        .expect("start");
        let method = |name| Method::new(name).expect("method");
        host.call(&method("echo"), None).expect("echo");
        let error = host.call(&method("spawn"), None).expect_err("hangs");
        assert!(matches!(error, HostError::Timeout), "{error}");
        // The host still exists: stopping the plugin is what ended its process.
        let length = || {
            fs::metadata(folder.path().join("beat"))
                .expect("beat")
                .len()
        };
        thread::sleep(Duration::from_millis(200));
        let stopped = length();
        assert!(stopped > 0, "the plugin's process never ran");
        thread::sleep(Duration::from_millis(500));
        assert_eq!(length(), stopped, "it is still running");
        drop(host);
    }

    /// Throttling is not measured: timing would be flaky. This reads back what is set.
    #[test]
    fn the_job_holds_the_limits() {
        fn query<T: Default>(job: &OwnedHandle, class: JOBOBJECTINFOCLASS, info: &mut T) {
            let size = u32::try_from(size_of::<T>()).expect("size");
            // SAFETY: the pointer and size describe `info`, which is writable.
            let ok = unsafe {
                QueryInformationJobObject(
                    job.as_raw_handle(),
                    class,
                    ptr::from_mut(info).cast(),
                    size,
                    ptr::null_mut(),
                )
            };
            assert_ne!(ok, 0, "{}", io::Error::last_os_error());
        }
        let job = limited_job(limits(35, 192)).expect("job");
        let mut memory = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        query(&job, JobObjectExtendedLimitInformation, &mut memory);
        assert_eq!(memory.JobMemoryLimit, 192 << 20);
        assert_eq!(
            memory.BasicLimitInformation.LimitFlags,
            JOB_OBJECT_LIMIT_JOB_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        );
        let mut cpu = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
        query(&job, JobObjectCpuRateControlInformation, &mut cpu);
        assert_eq!(
            cpu.ControlFlags,
            JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP
        );
        // SAFETY: the flags above say the union holds the rate.
        assert_eq!(unsafe { cpu.Anonymous.CpuRate }, 3500);
    }

    /// A process left behind, even suspended, would keep its program file locked.
    #[test]
    fn a_process_that_cannot_join_the_job_is_ended() {
        let dir = tempfile::tempdir().expect("tempdir");
        let copy = dir.path().join("child.exe");
        fs::copy(std::env::current_exe().expect("exe"), &copy).expect("copy");
        // A file handle is not a job.
        let not_a_job = OwnedHandle::from(File::create(dir.path().join("file")).expect("file"));
        let mut command = as_child(&copy);
        spawn_into(&not_a_job, &mut command).expect_err("assigned to a file");
        fs::remove_file(&copy).expect("nothing is running the copy");
    }
}
