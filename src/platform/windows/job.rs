//! The job object that holds a plugin process, and every process it starts, to CPU and
//! memory limits and ends them together (`SECURITY.md` §9.3). One of the files allowed
//! to contain `unsafe` code (ADR 0003, amended). The process joins it at creation, in
//! `sandbox.rs`.
#![expect(
    unsafe_code,
    reason = "Win32 job object calls through windows-sys (ADR 0003)"
)]

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;

use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOBOBJECTINFOCLASS, JobObjectCpuRateControlInformation,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};

use crate::domain::entities::plugin::ResourceLimits;

/// An unnamed job with the limits set, whose handle no child inherits.
pub(super) fn limited_job(limits: ResourceLimits) -> io::Result<OwnedHandle> {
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

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::JobObjects::QueryInformationJobObject;

    use super::*;

    fn limits(cpu: u32, memory: u32) -> ResourceLimits {
        ResourceLimits::new(cpu, memory).expect("limits")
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
}
