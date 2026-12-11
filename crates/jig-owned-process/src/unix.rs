use std::fmt;
use std::num::NonZeroI32;
#[cfg(unix)]
use std::os::fd::{AsRawFd, BorrowedFd};
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
#[cfg(unix)]
use std::process::ExitStatus;
#[cfg(target_os = "linux")]
use std::time::Instant;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ProcessGroupId(NonZeroI32);

impl ProcessGroupId {
    pub fn new(raw: i32) -> std::io::Result<Self> {
        NonZeroI32::new(raw)
            .filter(|raw| raw.get() > 0)
            .map(Self)
            .ok_or_else(|| std::io::Error::other("process-group identity must be positive"))
    }

    pub const fn as_raw(self) -> i32 {
        self.0.get()
    }
}

impl TryFrom<u32> for ProcessGroupId {
    type Error = std::io::Error;

    fn try_from(raw: u32) -> Result<Self, Self::Error> {
        let raw = i32::try_from(raw)
            .map_err(|_| std::io::Error::other("process identifier is not representable"))?;
        Self::new(raw)
    }
}

#[cfg(unix)]
pub fn set_nonblocking(descriptor: BorrowedFd<'_>) -> std::io::Result<()> {
    let descriptor = descriptor.as_raw_fd();
    set_nonblocking_with(
        || {
            // SAFETY: BorrowedFd guarantees the descriptor remains live for
            // this call, and F_GETFL only reads its status flags.
            let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFL) };
            if flags == -1 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(flags)
            }
        },
        |flags| {
            // SAFETY: the same borrowed descriptor remains live, and F_SETFL
            // preserves every existing flag while adding O_NONBLOCK.
            if unsafe { libc::fcntl(descriptor, libc::F_SETFL, flags) } == -1 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        },
    )
}

#[cfg(any(unix, test))]
fn set_nonblocking_with(
    get_flags: impl FnOnce() -> std::io::Result<i32>,
    set_flags: impl FnOnce(i32) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let flags = get_flags()?;
    set_flags(flags | libc::O_NONBLOCK)
}

/// Arranges for the calling child to receive `SIGKILL` when `parent` exits.
///
/// Call it from `pre_exec`, passing the parent's PID captured before spawn.
/// If the parent already exited between fork and this call, no signal would
/// arrive, so the child refuses to exec. Linux ties the signal to the thread
/// that spawned the child, so that thread must outlive the child; owned-process
/// runners wait on the spawning thread. Only the direct child is covered.
/// A caller whose own `pre_exec` callback execs the program must call this
/// before that exec, because later callbacks, including the owned runner's,
/// never run in the replaced child.
/// Linux clears this protection on exec of set-user-ID, set-group-ID, or
/// file-capability binaries, and on changes to effective or filesystem user
/// or group IDs.
#[cfg(target_os = "linux")]
pub fn set_parent_death_signal(parent: libc::pid_t) -> std::io::Result<()> {
    // SAFETY: PR_SET_PDEATHSIG only changes this process's own parent-death
    // signal; prctl reads the signal number as an unsigned long.
    if unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong) } == -1 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: getppid only reads this process's parent identity.
    if unsafe { libc::getppid() } != parent {
        return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
    }
    Ok(())
}

#[cfg(unix)]
#[derive(Debug)]
pub struct WaitidStatus {
    observed_pid: i32,
    code: i32,
    status: i32,
}

#[cfg(unix)]
impl WaitidStatus {
    #[cfg(test)]
    fn new(observed_pid: i32, code: i32, status: i32) -> Self {
        Self {
            observed_pid,
            code,
            status,
        }
    }
}

#[cfg(unix)]
pub fn waitid_without_reaping(process_group: ProcessGroupId) -> std::io::Result<WaitidStatus> {
    let mut information = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
    // SAFETY: `information` is writable siginfo_t storage, the validated
    // identifier must name a direct child pinned by the caller, and WNOWAIT
    // preserves that child's wait status for subsequent process-group cleanup.
    let result = unsafe {
        libc::waitid(
            libc::P_PID,
            process_group.as_raw() as _,
            information.as_mut_ptr(),
            libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
        )
    };
    if result == -1 {
        return Err(std::io::Error::last_os_error());
    }

    // SAFETY: successful waitid initialized the siginfo value and its SIGCHLD
    // union member.
    let information = unsafe { information.assume_init() };
    Ok(WaitidStatus {
        // SAFETY: waitid populated the SIGCHLD fields read below.
        observed_pid: unsafe { information.si_pid() },
        code: information.si_code,
        // SAFETY: waitid populated the SIGCHLD fields read below.
        status: unsafe { information.si_status() },
    })
}

#[cfg(unix)]
#[derive(Debug)]
pub enum WaitidClassificationError {
    UnexpectedPid { expected: i32, observed: i32 },
    UnexpectedCode(i32),
}

#[cfg(unix)]
impl fmt::Display for WaitidClassificationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedPid { expected, observed } => write!(
                formatter,
                "waitid observed unexpected child PID {observed} instead of {expected}"
            ),
            Self::UnexpectedCode(code) => {
                write!(
                    formatter,
                    "waitid returned an unexpected child state code {code}"
                )
            }
        }
    }
}

#[cfg(unix)]
impl std::error::Error for WaitidClassificationError {}

#[cfg(unix)]
#[derive(Debug, Eq, PartialEq)]
pub enum UnreapedChildObservation {
    Running,
    Exited(ExitStatus),
}

#[cfg(unix)]
pub fn classify_waitid_status(
    process_group: ProcessGroupId,
    status: WaitidStatus,
) -> Result<UnreapedChildObservation, WaitidClassificationError> {
    if status.observed_pid == 0 {
        return Ok(UnreapedChildObservation::Running);
    }
    if status.observed_pid != process_group.as_raw() {
        return Err(WaitidClassificationError::UnexpectedPid {
            expected: process_group.as_raw(),
            observed: status.observed_pid,
        });
    }
    let raw_status = match status.code {
        libc::CLD_EXITED => status.status << 8,
        libc::CLD_KILLED => status.status,
        libc::CLD_DUMPED => status.status | 0x80,
        libc::CLD_STOPPED | libc::CLD_TRAPPED | libc::CLD_CONTINUED => {
            return Ok(UnreapedChildObservation::Running);
        }
        code => return Err(WaitidClassificationError::UnexpectedCode(code)),
    };
    Ok(UnreapedChildObservation::Exited(ExitStatus::from_raw(
        raw_status,
    )))
}

#[cfg(target_os = "linux")]
pub fn linux_process_group_has_live_members(
    process_group: ProcessGroupId,
    deadline: Instant,
) -> std::io::Result<bool> {
    let mut within_budget = || {
        deadline
            .checked_duration_since(Instant::now())
            .is_some_and(|remaining| !remaining.is_zero())
    };
    ensure_linux_process_scan_budget(process_group, &mut within_budget)?;
    let entries = std::fs::read_dir("/proc").map_err(|error| {
        linux_process_scan_error(
            error,
            format!(
                "failed to enumerate /proc while scanning Linux process group {}",
                process_group.as_raw()
            ),
        )
    })?;
    ensure_linux_process_scan_budget(process_group, &mut within_budget)?;
    let pids = collect_linux_process_ids_with(
        process_group,
        entries,
        |entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<libc::pid_t>().ok())
        },
        &mut within_budget,
    )?;
    linux_process_group_has_live_members_with(
        process_group,
        pids,
        // The parenthesized command name in /proc/<pid>/stat may contain
        // arbitrary bytes even though the process-state fields are ASCII.
        |pid| std::fs::read(format!("/proc/{pid}/stat")),
        linux_process_group_for_pid,
        &mut within_budget,
    )
}

#[cfg(any(target_os = "linux", test))]
fn collect_linux_process_ids_with<T>(
    process_group: ProcessGroupId,
    mut entries: impl Iterator<Item = std::io::Result<T>>,
    mut process_id: impl FnMut(T) -> Option<i32>,
    within_budget: impl FnMut() -> bool,
) -> std::io::Result<Vec<i32>> {
    let mut budget = LinuxScanBudget::new(process_group, within_budget);
    let mut pids = Vec::new();
    loop {
        budget.cheap_step()?;
        let Some(entry) = entries.next() else {
            budget.check()?;
            return Ok(pids);
        };
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(linux_process_scan_error(
                    error,
                    format!(
                        "failed to enumerate /proc entry while scanning Linux process group {}",
                        process_group.as_raw()
                    ),
                ));
            }
        };
        if let Some(pid) = process_id(entry) {
            pids.push(pid);
        }
    }
}

/// Most cheap per-PID steps a scan takes between deadline checks.
///
/// Each check reads the monotonic clock. Where the clock source is HPET, a
/// clock read costs more than a membership probe, so checking around every
/// one of thousands of PIDs used most of the cleanup budget. Stat reads,
/// fallback probes, and accepted results still check every time.
#[cfg(any(target_os = "linux", test))]
const LINUX_SCAN_CHEAP_STEPS_PER_BUDGET_CHECK: usize = 64;

#[cfg(any(target_os = "linux", test))]
struct LinuxScanBudget<F> {
    process_group: ProcessGroupId,
    within_budget: F,
    unchecked_steps: usize,
}

#[cfg(any(target_os = "linux", test))]
impl<F: FnMut() -> bool> LinuxScanBudget<F> {
    fn new(process_group: ProcessGroupId, within_budget: F) -> Self {
        Self {
            process_group,
            within_budget,
            unchecked_steps: 0,
        }
    }

    fn check(&mut self) -> std::io::Result<()> {
        self.unchecked_steps = 0;
        ensure_linux_process_scan_budget(self.process_group, &mut self.within_budget)
    }

    fn cheap_step(&mut self) -> std::io::Result<()> {
        if self.unchecked_steps >= LINUX_SCAN_CHEAP_STEPS_PER_BUDGET_CHECK {
            self.check()
        } else {
            self.unchecked_steps += 1;
            Ok(())
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn ensure_linux_process_scan_budget(
    process_group: ProcessGroupId,
    within_budget: &mut impl FnMut() -> bool,
) -> std::io::Result<()> {
    if within_budget() {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!(
                "Linux process group {} cleanup scan exceeded its deadline",
                process_group.as_raw()
            ),
        ))
    }
}

#[cfg(any(target_os = "linux", test))]
fn linux_process_group_has_live_members_with(
    process_group: ProcessGroupId,
    pids: impl IntoIterator<Item = i32>,
    mut read_stat: impl FnMut(i32) -> std::io::Result<Vec<u8>>,
    mut process_group_for_pid: impl FnMut(i32) -> std::io::Result<Option<i32>>,
    within_budget: impl FnMut() -> bool,
) -> std::io::Result<bool> {
    let mut budget = LinuxScanBudget::new(process_group, within_budget);
    budget.check()?;
    for pid in pids {
        budget.cheap_step()?;
        // A membership probe is one cheap syscall, while a stat read costs an
        // open, reads, and a close. Only a PID that may belong to the group
        // needs its stat read for liveness. Skipping a PID never accepts a
        // result, so the final checks still bound every accepted answer.
        match process_group_for_pid(pid) {
            Ok(None) => continue,
            Ok(Some(other_group)) if other_group != process_group.as_raw() => continue,
            Ok(Some(_)) | Err(_) => {}
        }
        budget.check()?;
        let observation = read_stat(pid).and_then(|stat| parse_linux_process_stat(pid, &stat));
        budget.check()?;
        let observation = match observation {
            Ok(observation) => observation,
            Err(stat_error) => {
                let observed_group = process_group_for_pid(pid);
                budget.check()?;
                match observed_group {
                    Ok(None) => continue,
                    Ok(Some(other_group)) if other_group != process_group.as_raw() => continue,
                    Ok(Some(_)) => {
                        return Err(linux_process_scan_error(
                            stat_error,
                            format!(
                                "could not inspect process {pid}, which belongs to Linux process group {}",
                                process_group.as_raw()
                            ),
                        ));
                    }
                    Err(group_error) => {
                        return Err(linux_process_scan_error(
                            stat_error,
                            format!(
                                "could not inspect process {pid} or prove it is outside Linux process group {}: {group_error}",
                                process_group.as_raw()
                            ),
                        ));
                    }
                }
            }
        };
        if observation.process_group == process_group.as_raw() && observation.live {
            budget.check()?;
            return Ok(true);
        }
    }
    budget.check()?;
    Ok(false)
}

#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LinuxProcessObservation {
    process_group: i32,
    live: bool,
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_process_stat(
    expected_pid: i32,
    stat: &[u8],
) -> std::io::Result<LinuxProcessObservation> {
    let expected_prefix = format!("{expected_pid} (");
    if expected_pid <= 0 || !stat.starts_with(expected_prefix.as_bytes()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Linux process stat did not begin with the expected process identifier",
        ));
    }
    let command_end = stat
        .windows(2)
        .rposition(|window| window == b") ")
        .filter(|command_end| *command_end >= expected_prefix.len())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "missing Linux process stat command field",
            )
        })?;
    let fields = std::str::from_utf8(&stat[command_end + 2..]).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Linux process stat fields are not valid UTF-8",
        )
    })?;
    let mut fields = fields.split_whitespace();
    let state = fields.next().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "missing process state")
    })?;
    let process_group = fields
        .nth(1)
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "missing process group")
        })?
        .parse::<i32>()
        .map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid process group")
        })?;
    Ok(LinuxProcessObservation {
        process_group,
        live: !matches!(state, "Z" | "X" | "x"),
    })
}

#[cfg(target_os = "linux")]
fn linux_process_group_for_pid(pid: libc::pid_t) -> std::io::Result<Option<libc::pid_t>> {
    // SAFETY: `pid` is a positive identifier enumerated from /proc and this
    // call only observes its current process-group membership.
    let process_group = unsafe { libc::getpgid(pid) };
    if process_group >= 0 {
        return Ok(Some(process_group));
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(None)
    } else {
        Err(error)
    }
}

#[cfg(any(target_os = "linux", test))]
fn linux_process_scan_error(error: std::io::Error, message: String) -> std::io::Error {
    let kind = error.kind();
    std::io::Error::new(kind, LinuxProcessScanContext { message, error })
}

#[cfg(any(target_os = "linux", test))]
#[derive(Debug)]
struct LinuxProcessScanContext {
    message: String,
    error: std::io::Error,
}

#[cfg(any(target_os = "linux", test))]
impl fmt::Display for LinuxProcessScanContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.message, self.error)
    }
}

#[cfg(any(target_os = "linux", test))]
impl std::error::Error for LinuxProcessScanContext {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

#[derive(Debug)]
pub enum MacosProcessGroupSnapshotError {
    BufferSize,
    List(std::io::Error),
    NegativeMemberCount,
    UntrustedMemberCount(usize),
    NonPositiveMember,
    MissingPinnedLeader(ProcessGroupId),
}

impl fmt::Display for MacosProcessGroupSnapshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferSize => {
                formatter.write_str("macOS process-group snapshot buffer was not representable")
            }
            Self::List(error) => write!(formatter, "macOS process-group snapshot failed: {error}"),
            Self::NegativeMemberCount => {
                formatter.write_str("macOS process-group snapshot returned a negative member count")
            }
            Self::UntrustedMemberCount(count) => write!(
                formatter,
                "macOS process-group snapshot returned an untrusted member count of {count}"
            ),
            Self::NonPositiveMember => formatter.write_str(
                "macOS process-group snapshot returned a non-positive member identifier",
            ),
            Self::MissingPinnedLeader(process_group) => write!(
                formatter,
                "macOS process-group snapshot did not contain pinned leader {}",
                process_group.as_raw()
            ),
        }
    }
}

impl std::error::Error for MacosProcessGroupSnapshotError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::List(error) => Some(error),
            _ => None,
        }
    }
}

pub fn classify_macos_process_group_snapshot(
    process_group: ProcessGroupId,
    count: i32,
    members: [i32; 2],
) -> Result<bool, MacosProcessGroupSnapshotError> {
    let count =
        usize::try_from(count).map_err(|_| MacosProcessGroupSnapshotError::NegativeMemberCount)?;
    if count == 0 || count > members.len() {
        return Err(MacosProcessGroupSnapshotError::UntrustedMemberCount(count));
    }
    let observed = &members[..count];
    if observed.iter().any(|pid| *pid <= 0) {
        return Err(MacosProcessGroupSnapshotError::NonPositiveMember);
    }
    if count == members.len() {
        // XNU scans live allproc entries before zombies and caps the result at
        // this buffer. Two positive PIDs therefore means "at least two"; the
        // pinned zombie leader need not appear in the returned pair.
        return Ok(false);
    }
    if observed[0] != process_group.as_raw() {
        return Err(MacosProcessGroupSnapshotError::MissingPinnedLeader(
            process_group,
        ));
    }
    Ok(true)
}

#[cfg(target_os = "macos")]
pub fn macos_process_group_contains_only_pinned_leader(
    process_group: ProcessGroupId,
) -> Result<bool, MacosProcessGroupSnapshotError> {
    let mut members = [0 as libc::pid_t; 2];
    let buffer_size = i32::try_from(std::mem::size_of_val(&members))
        .map_err(|_| MacosProcessGroupSnapshotError::BufferSize)?;
    // SAFETY: members is writable storage for exactly two pid_t values and the
    // byte count describes that complete buffer. Collection is deliberately
    // capped at two because a full buffer already disproves sole membership.
    let count = unsafe {
        libc::proc_listpgrppids(
            process_group.as_raw(),
            members.as_mut_ptr().cast(),
            buffer_size,
        )
    };
    if count <= 0 {
        return Err(MacosProcessGroupSnapshotError::List(
            std::io::Error::last_os_error(),
        ));
    }
    classify_macos_process_group_snapshot(process_group, count, members)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConsecutiveQuiescence {
    required: u8,
    observed: u8,
}

impl ConsecutiveQuiescence {
    pub fn new(required: u8) -> std::io::Result<Self> {
        if required == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "process-group confirmation requires at least one proof",
            ));
        }
        Ok(Self {
            required,
            observed: 0,
        })
    }

    pub fn observe(&mut self, quiescent: bool) -> bool {
        if quiescent {
            self.observed = self.observed.saturating_add(1).min(self.required);
        } else {
            self.observed = 0;
        }
        self.observed == self.required
    }

    pub const fn observed(self) -> u8 {
        self.observed
    }
}

#[cfg(test)]
#[path = "unix/linux_tests.rs"]
mod linux_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn process_group_id_accepts_only_positive_representable_values() {
        assert_eq!(ProcessGroupId::new(73).unwrap().as_raw(), 73);
        assert!(ProcessGroupId::new(0).is_err());
        assert!(ProcessGroupId::new(-1).is_err());
        assert!(ProcessGroupId::try_from(u32::MAX).is_err());
    }

    #[test]
    #[cfg(unix)]
    fn nonblocking_setup_preserves_real_descriptor_status_flags() {
        use std::os::fd::{AsFd, AsRawFd};

        let temporary = tempfile::NamedTempFile::new().unwrap();
        let file = std::fs::OpenOptions::new()
            .append(true)
            .open(temporary.path())
            .unwrap();
        // SAFETY: file owns this live descriptor and F_GETFL only reads it.
        let before = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
        assert_ne!(before, -1);
        assert_ne!(before & libc::O_APPEND, 0);

        set_nonblocking(file.as_fd()).unwrap();

        // SAFETY: file still owns this live descriptor and F_GETFL only reads it.
        let after = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
        assert_ne!(after, -1);
        assert_eq!(after & before, before);
        assert_ne!(after & libc::O_NONBLOCK, 0);
    }

    #[test]
    fn nonblocking_setup_propagates_each_fcntl_error() {
        let written_flags = std::cell::Cell::new(None);
        set_nonblocking_with(
            || Ok(libc::O_APPEND),
            |flags| {
                written_flags.set(Some(flags));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(written_flags.get(), Some(libc::O_APPEND | libc::O_NONBLOCK));

        let set_called = std::cell::Cell::new(false);
        let get_error = set_nonblocking_with(
            || Err(std::io::Error::from_raw_os_error(libc::EBADF)),
            |_| {
                set_called.set(true);
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(get_error.raw_os_error(), Some(libc::EBADF));
        assert!(!set_called.get());

        let set_error = set_nonblocking_with(
            || Ok(libc::O_APPEND),
            |_| Err(std::io::Error::from_raw_os_error(libc::EINVAL)),
        )
        .unwrap_err();
        assert_eq!(set_error.raw_os_error(), Some(libc::EINVAL));
    }

    #[cfg(unix)]
    #[test]
    fn waitid_classification_accepts_only_the_exact_terminal_child() {
        let process_group = ProcessGroupId::new(73).unwrap();
        for (code, status, raw) in [
            (libc::CLD_EXITED, 7, 7 << 8),
            (libc::CLD_KILLED, libc::SIGTERM, libc::SIGTERM),
            (libc::CLD_DUMPED, libc::SIGSEGV, libc::SIGSEGV | 0x80),
        ] {
            assert_eq!(
                classify_waitid_status(process_group, WaitidStatus::new(73, code, status)).unwrap(),
                UnreapedChildObservation::Exited(ExitStatus::from_raw(raw))
            );
        }
        for code in [libc::CLD_STOPPED, libc::CLD_TRAPPED, libc::CLD_CONTINUED] {
            assert_eq!(
                classify_waitid_status(process_group, WaitidStatus::new(73, code, libc::SIGSTOP))
                    .unwrap(),
                UnreapedChildObservation::Running
            );
        }
        assert_eq!(
            classify_waitid_status(process_group, WaitidStatus::new(0, i32::MAX, i32::MAX))
                .unwrap(),
            UnreapedChildObservation::Running
        );
        assert!(
            classify_waitid_status(process_group, WaitidStatus::new(74, libc::CLD_EXITED, 0))
                .is_err()
        );
        assert!(classify_waitid_status(process_group, WaitidStatus::new(73, i32::MAX, 0)).is_err());
    }

    #[test]
    fn macos_snapshot_requires_the_exact_sole_pinned_leader() {
        let process_group = ProcessGroupId::new(73).unwrap();
        assert!(classify_macos_process_group_snapshot(process_group, 1, [73, 0]).unwrap());
        assert!(!classify_macos_process_group_snapshot(process_group, 2, [73, 74]).unwrap());
        assert!(!classify_macos_process_group_snapshot(process_group, 2, [74, 73]).unwrap());
        assert!(!classify_macos_process_group_snapshot(process_group, 2, [74, 75]).unwrap());
        assert!(!classify_macos_process_group_snapshot(process_group, 2, [73, 73]).unwrap());
        assert!(classify_macos_process_group_snapshot(process_group, 1, [74, 0]).is_err());
        assert!(classify_macos_process_group_snapshot(process_group, 0, [0, 0]).is_err());
        assert!(classify_macos_process_group_snapshot(process_group, -1, [0, 0]).is_err());
        assert!(classify_macos_process_group_snapshot(process_group, 3, [73, 74]).is_err());
        assert!(classify_macos_process_group_snapshot(process_group, 2, [73, 0]).is_err());
    }

    #[test]
    fn consecutive_quiescence_resets_and_cannot_require_zero_proofs() {
        assert!(ConsecutiveQuiescence::new(0).is_err());
        let mut proof = ConsecutiveQuiescence::new(2).unwrap();
        assert!(!proof.observe(true));
        assert_eq!(proof.observed(), 1);
        assert!(!proof.observe(false));
        assert_eq!(proof.observed(), 0);
        assert!(!proof.observe(true));
        assert!(proof.observe(true));
        assert!(proof.observe(true));
        assert_eq!(proof.observed(), 2);
    }
}
