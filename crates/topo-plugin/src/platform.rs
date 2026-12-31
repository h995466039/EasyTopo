use crate::PluginError;
use std::fs::Metadata;
use std::path::Path;
use std::process::Command;

pub(crate) const CHILD_MEMORY_LIMIT_BYTES: u64 = 1024 * 1024 * 1024;

#[cfg(test)]
const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;

#[cfg(test)]
fn is_skippable_windows_symlink_error(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::PermissionDenied
        || error.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD)
}

#[cfg(target_os = "linux")]
pub(crate) fn configure_runner_command(command: &mut Command) -> Result<(), PluginError> {
    use std::io;
    use std::os::unix::process::CommandExt as _;

    #[repr(C)]
    struct Rlimit {
        current: u64,
        maximum: u64,
    }

    unsafe extern "C" {
        fn getrlimit(resource: i32, limit: *mut Rlimit) -> i32;
        fn setrlimit(resource: i32, limit: *const Rlimit) -> i32;
    }

    const RLIMIT_AS: i32 = 9;

    // SAFETY: `pre_exec` runs in the forked child before `exec`. The closure
    // only performs async-signal-safe rlimit calls and constructs an `io::Error`
    // if the kernel rejects the limit.
    unsafe {
        command.pre_exec(|| {
            let mut current = Rlimit {
                current: 0,
                maximum: 0,
            };
            if getrlimit(RLIMIT_AS, &mut current) != 0 {
                return Err(io::Error::last_os_error());
            }
            let limit = current.maximum.min(CHILD_MEMORY_LIMIT_BYTES);
            let requested = Rlimit {
                current: current.current.min(limit),
                maximum: limit,
            };
            if setrlimit(RLIMIT_AS, &requested) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn configure_runner_command(_command: &mut Command) -> Result<(), PluginError> {
    Ok(())
}

pub(crate) struct ChildMemoryBudget {
    #[cfg(target_os = "macos")]
    pid: u32,
    #[cfg(target_os = "macos")]
    peak_memory_bytes: u64,
    #[cfg(windows)]
    job: windows::JobObject,
    #[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
    unsupported: (),
}

pub(crate) fn attach_runner_memory_budget(pid: u32) -> Result<ChildMemoryBudget, PluginError> {
    #[cfg(target_os = "macos")]
    {
        Ok(ChildMemoryBudget {
            pid,
            peak_memory_bytes: 0,
        })
    }

    #[cfg(windows)]
    {
        let job = windows::JobObject::new(CHILD_MEMORY_LIMIT_BYTES)?;
        job.assign_process(pid)?;
        Ok(ChildMemoryBudget { job })
    }

    #[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
    {
        let _ = pid;
        Err(PluginError::process(
            "the 1 GiB child memory budget is unsupported on this Unix platform",
        ))
    }

    #[cfg(not(any(windows, unix)))]
    {
        let _ = pid;
        Ok(ChildMemoryBudget {})
    }

    #[cfg(target_os = "linux")]
    {
        let _ = pid;
        Ok(ChildMemoryBudget {})
    }
}

impl ChildMemoryBudget {
    pub(crate) fn check_limit(&mut self) -> Result<(), PluginError> {
        #[cfg(target_os = "macos")]
        {
            if let Some(footprint) = sample_macos_footprint(self.pid)? {
                self.peak_memory_bytes = self.peak_memory_bytes.max(footprint);
                if footprint > CHILD_MEMORY_LIMIT_BYTES {
                    return Err(PluginError::limit(format!(
                        "plugin runner memory footprint {footprint} bytes exceeds the {CHILD_MEMORY_LIMIT_BYTES}-byte limit"
                    )));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn peak_memory_bytes(&self) -> Option<u64> {
        #[cfg(target_os = "macos")]
        {
            (self.peak_memory_bytes > 0).then_some(self.peak_memory_bytes)
        }

        #[cfg(windows)]
        {
            self.job.peak_process_memory_bytes()
        }

        #[cfg(not(any(windows, target_os = "macos")))]
        {
            None
        }
    }
}

#[cfg(target_os = "macos")]
fn sample_macos_footprint(pid: u32) -> Result<Option<u64>, PluginError> {
    use std::ffi::c_void;
    use std::mem;

    #[repr(C)]
    struct RUsageInfoV0 {
        _uuid: [u8; 16],
        _counters_before_footprint: [u64; 7],
        phys_footprint: u64,
        _counters_after_footprint: [u64; 2],
    }

    const _: () = assert!(mem::size_of::<RUsageInfoV0>() == 96);
    const RUSAGE_INFO_V0: i32 = 0;
    const ESRCH: i32 = 3;

    #[link(name = "System")]
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut c_void) -> i32;
    }

    let mut info: RUsageInfoV0 = unsafe { mem::zeroed() };
    let result = unsafe {
        proc_pid_rusage(
            pid as i32,
            RUSAGE_INFO_V0,
            (&mut info as *mut RUsageInfoV0).cast(),
        )
    };
    if result == 0 {
        return Ok(Some(info.phys_footprint));
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(ESRCH) {
        return Ok(None);
    }
    Err(PluginError::process(format!(
        "cannot read plugin runner memory footprint: {error}"
    )))
}

pub(crate) fn reject_hard_link(metadata: &Metadata, path: &Path) -> Result<(), PluginError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if metadata.nlink() > 1 {
            return Err(PluginError::input(format!(
                "hard-linked input file {} is forbidden",
                path.display()
            )));
        }
    }

    #[cfg(windows)]
    {
        let _ = metadata;
        windows::reject_hard_link(path)?;
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = (metadata, path);
    }

    Ok(())
}

pub(crate) fn reject_reparse_point(path: &Path) -> Result<(), PluginError> {
    #[cfg(windows)]
    {
        windows::reject_reparse_point(path)?;
    }

    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}

#[cfg(windows)]
mod windows {
    use crate::PluginError;
    use std::ffi::c_void;
    use std::mem;
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::Path;

    type Bool = i32;
    type Handle = *mut c_void;

    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const FILE_SHARE_DELETE: u32 = 0x0000_0004;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: i32 = 9;
    const JOB_OBJECT_LIMIT_PROCESS_MEMORY: u32 = 0x0000_0100;
    const JOB_OBJECT_LIMIT_JOB_MEMORY: u32 = 0x0000_0200;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    #[repr(C)]
    struct FileTime {
        _low: u32,
        _high: u32,
    }

    #[repr(C)]
    struct ByHandleFileInformation {
        file_attributes: u32,
        _creation_time: FileTime,
        _access_time: FileTime,
        _write_time: FileTime,
        _volume_serial_number: u32,
        _file_size_high: u32,
        _file_size_low: u32,
        number_of_links: u32,
        _file_index_high: u32,
        _file_index_low: u32,
    }

    #[repr(C)]
    struct IoCounters {
        _read_operations: u64,
        _write_operations: u64,
        _other_operations: u64,
        _read_bytes: u64,
        _write_bytes: u64,
        _other_bytes: u64,
    }

    #[repr(C)]
    struct JobObjectBasicLimitInformation {
        _per_process_user_time_limit: i64,
        _per_job_user_time_limit: i64,
        limit_flags: u32,
        _minimum_working_set_size: usize,
        _maximum_working_set_size: usize,
        _active_process_limit: u32,
        _affinity: usize,
        _priority_class: u32,
        _scheduling_class: u32,
    }

    #[repr(C)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        _io_counters: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        _peak_job_memory_used: usize,
    }

    const _: () = assert!(mem::size_of::<FileTime>() == 8);
    const _: () = assert!(mem::size_of::<ByHandleFileInformation>() == 52);
    const _: () = assert!(mem::offset_of!(ByHandleFileInformation, file_attributes) == 0);
    const _: () = assert!(mem::offset_of!(ByHandleFileInformation, number_of_links) == 40);
    const _: () = assert!(mem::size_of::<IoCounters>() == 48);
    const _: () = assert!(mem::size_of::<JobObjectBasicLimitInformation>() == 64);
    const _: () = assert!(mem::size_of::<JobObjectExtendedLimitInformation>() == 144);
    const _: () =
        assert!(mem::offset_of!(JobObjectExtendedLimitInformation, process_memory_limit) == 112);
    const _: () = assert!(
        mem::offset_of!(JobObjectExtendedLimitInformation, peak_process_memory_used) == 128
    );

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> Bool;
        fn CloseHandle(handle: Handle) -> Bool;
        fn CreateFileW(
            file_name: *const u16,
            desired_access: u32,
            share_mode: u32,
            security_attributes: *const c_void,
            creation_disposition: u32,
            flags_and_attributes: u32,
            template_file: Handle,
        ) -> Handle;
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
        fn GetFileInformationByHandle(
            file: Handle,
            information: *mut ByHandleFileInformation,
        ) -> Bool;
        fn OpenProcess(access: u32, inherit: Bool, process_id: u32) -> Handle;
        fn QueryInformationJobObject(
            job: Handle,
            information_class: i32,
            information: *mut c_void,
            information_length: u32,
            return_length: *mut u32,
        ) -> Bool;
        fn SetInformationJobObject(
            job: Handle,
            information_class: i32,
            information: *const c_void,
            information_length: u32,
        ) -> Bool;
    }

    pub(super) struct JobObject {
        handle: Handle,
    }

    impl JobObject {
        pub(super) fn new(limit_bytes: u64) -> Result<Self, PluginError> {
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(PluginError::process(format!(
                    "cannot create plugin runner Job Object: {}",
                    std::io::Error::last_os_error()
                )));
            }
            let job = Self { handle };
            let mut information: JobObjectExtendedLimitInformation = unsafe { mem::zeroed() };
            information.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_PROCESS_MEMORY
                | JOB_OBJECT_LIMIT_JOB_MEMORY
                | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            information.process_memory_limit = usize::try_from(limit_bytes).map_err(|_| {
                PluginError::process("child memory limit does not fit this platform")
            })?;
            information.job_memory_limit = information.process_memory_limit;
            let configured = unsafe {
                SetInformationJobObject(
                    job.handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&information as *const JobObjectExtendedLimitInformation).cast(),
                    mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                )
            };
            if configured == 0 {
                return Err(PluginError::process(format!(
                    "cannot configure plugin runner Job Object: {}",
                    std::io::Error::last_os_error()
                )));
            }
            Ok(job)
        }

        pub(super) fn assign_process(&self, process_id: u32) -> Result<(), PluginError> {
            let process = unsafe {
                OpenProcess(
                    PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                    0,
                    process_id,
                )
            };
            if process.is_null() {
                return Err(PluginError::process(format!(
                    "cannot open plugin runner process {process_id}: {}",
                    std::io::Error::last_os_error()
                )));
            }
            let assigned = unsafe { AssignProcessToJobObject(self.handle, process) };
            let error = (assigned == 0).then(std::io::Error::last_os_error);
            unsafe {
                CloseHandle(process);
            }
            if let Some(error) = error {
                return Err(PluginError::process(format!(
                    "cannot assign plugin runner process to its Job Object: {error}"
                )));
            }
            Ok(())
        }

        pub(super) fn peak_process_memory_bytes(&self) -> Option<u64> {
            let mut information: JobObjectExtendedLimitInformation = unsafe { mem::zeroed() };
            let queried = unsafe {
                QueryInformationJobObject(
                    self.handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&mut information as *mut JobObjectExtendedLimitInformation).cast(),
                    mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                    std::ptr::null_mut(),
                )
            };
            (queried != 0 && information.peak_process_memory_used > 0)
                .then_some(information.peak_process_memory_used as u64)
        }
    }

    impl Drop for JobObject {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }

    struct OwnedHandle(Handle);

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    fn query_file_information(path: &Path) -> Result<ByHandleFileInformation, PluginError> {
        let wide_path = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let handle = unsafe {
            CreateFileW(
                wide_path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if handle == usize::MAX as Handle {
            return Err(PluginError::input(format!(
                "cannot inspect link metadata for {}: {}",
                path.display(),
                std::io::Error::last_os_error()
            )));
        }
        let handle = OwnedHandle(handle);
        let mut information: ByHandleFileInformation = unsafe { mem::zeroed() };
        let result = unsafe { GetFileInformationByHandle(handle.0, &mut information) };
        if result == 0 {
            return Err(PluginError::input(format!(
                "cannot inspect link metadata for {}: {}",
                path.display(),
                std::io::Error::last_os_error()
            )));
        }
        Ok(information)
    }

    fn is_reparse_point(information: &ByHandleFileInformation) -> bool {
        information.file_attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    pub(super) fn reject_reparse_point(path: &Path) -> Result<(), PluginError> {
        let information = query_file_information(path)?;
        if is_reparse_point(&information) {
            return Err(PluginError::input(format!(
                "reparse point input {} is forbidden",
                path.display()
            )));
        }
        Ok(())
    }

    pub(super) fn reject_hard_link(path: &Path) -> Result<(), PluginError> {
        let information = query_file_information(path)?;
        if is_reparse_point(&information) {
            return Err(PluginError::input(format!(
                "reparse point input file {} is forbidden",
                path.display()
            )));
        }
        if information.number_of_links != 1 {
            return Err(PluginError::input(format!(
                "hard-linked input file {} is forbidden (nNumberOfLinks={})",
                path.display(),
                information.number_of_links
            )));
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::super::is_skippable_windows_symlink_error;
        use super::*;
        use std::fs;

        #[test]
        fn non_following_query_rejects_reparse_points_and_multiple_links() {
            let directory = tempfile::tempdir().expect("tempdir");
            let real = directory.path().join("real.txt");
            fs::write(&real, b"data").expect("write real file");

            let information = query_file_information(&real).expect("query regular file metadata");
            assert_eq!(
                information.file_attributes & FILE_ATTRIBUTE_REPARSE_POINT,
                0
            );
            assert_eq!(information.number_of_links, 1);
            reject_hard_link(&real).expect("single-link regular file");

            let hard_link = directory.path().join("hard-link.txt");
            fs::hard_link(&real, &hard_link).expect("create hard link");
            let information = query_file_information(&hard_link).expect("query hard-link metadata");
            assert_eq!(information.number_of_links, 2);
            assert!(reject_hard_link(&hard_link)
                .expect_err("hard link must fail")
                .message
                .contains("hard-linked"));

            let symlink = directory.path().join("reparse-link.txt");
            match std::os::windows::fs::symlink_file(&real, &symlink) {
                Ok(()) => {
                    let information =
                        query_file_information(&symlink).expect("query reparse point metadata");
                    assert_ne!(
                        information.file_attributes & FILE_ATTRIBUTE_REPARSE_POINT,
                        0
                    );
                    assert!(reject_hard_link(&symlink)
                        .expect_err("reparse point must fail")
                        .message
                        .contains("reparse point"));
                }
                Err(error) if is_skippable_windows_symlink_error(&error) => {}
                Err(error) => panic!("cannot create reparse-point fixture: {error}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_skippable_windows_symlink_error;
    use std::io::{Error, ErrorKind};

    #[test]
    fn windows_symlink_fixture_skips_only_privilege_errors() {
        assert!(is_skippable_windows_symlink_error(&Error::from(
            ErrorKind::PermissionDenied
        )));
        assert!(is_skippable_windows_symlink_error(
            &Error::from_raw_os_error(1314)
        ));
        assert!(!is_skippable_windows_symlink_error(
            &Error::from_raw_os_error(2)
        ));
        assert!(!is_skippable_windows_symlink_error(&Error::from(
            ErrorKind::AlreadyExists
        )));
    }
}
