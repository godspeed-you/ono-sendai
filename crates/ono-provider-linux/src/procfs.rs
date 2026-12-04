//! Decoding the kernel's process interface (spec §23.1).
//!
//! Everything here reads `/proc` directly. Nothing shells out and nothing parses the output of
//! `ps`: spec §50 forbids it, and the files below are a kernel ABI rather than a human report.

use std::fs;
use std::path::Path;

use nix::unistd::{SysconfVar, sysconf};

/// The fields of `/proc/<pid>/stat` this crate uses, in the numbering `proc(5)` gives them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcStat {
    /// Field 2: the executable name, without the parentheses the kernel wraps it in.
    pub comm: String,
    /// Field 3: the scheduling state letter.
    pub state: char,
    /// Field 4: the parent process id.
    pub ppid: i64,
    /// Field 14: user-mode time in clock ticks.
    pub utime: u64,
    /// Field 15: kernel-mode time in clock ticks.
    pub stime: u64,
    /// Field 20: the number of threads.
    pub threads: i64,
    /// Field 22: the start time, in clock ticks since boot.
    pub starttime: u64,
    /// Field 23: virtual memory size in bytes.
    pub vsize: u64,
    /// Field 24: the resident set size, in pages.
    pub rss_pages: i64,
}

impl ProcStat {
    /// The CPU time the process has used, in clock ticks.
    #[must_use]
    pub fn cpu_ticks(&self) -> u64 {
        self.utime.saturating_add(self.stime)
    }
}

/// Decodes one `/proc/<pid>/stat` line.
///
/// The executable name is delimited by parentheses and may itself contain both spaces and
/// parentheses — `(a b) c` is a legal `comm` — so the split is on the *last* `)` rather than on
/// whitespace. Getting this wrong is the classic procfs bug, and a process can be named
/// deliberately to trigger it.
#[must_use]
pub fn parse_stat(text: &str) -> Option<ProcStat> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    let comm = text.get(open + 1..close)?.to_owned();
    let rest: Vec<&str> = text.get(close + 1..)?.split_whitespace().collect();
    // `rest[0]` is field 3, so field N sits at index N - 3.
    let field = |number: usize| rest.get(number - 3).copied();
    Some(ProcStat {
        comm,
        state: field(3)?.chars().next()?,
        ppid: field(4)?.parse().ok()?,
        utime: field(14)?.parse().ok()?,
        stime: field(15)?.parse().ok()?,
        threads: field(20)?.parse().ok()?,
        starttime: field(22)?.parse().ok()?,
        vsize: field(23)?.parse().ok()?,
        rss_pages: field(24)?.parse().ok()?,
    })
}

/// Reads `/proc/<pid>/stat` or `/proc/<pid>/status`, whose fields are ASCII but which carry the
/// process's command name as the kernel stored it: raw bytes, which any process may set to
/// something that is not UTF-8 (`PR_SET_NAME`). Read as UTF-8, one such name made the whole file
/// unreadable, and the process vanished from listings and could not be confirmed for a signal.
/// The name is decoded lossily instead; a process's identity is its pid and start time, never its
/// name (#330, ADR-1427).
///
/// # Errors
///
/// Whatever reading the file returns.
pub(crate) fn read_lossy(path: &Path) -> std::io::Result<String> {
    fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The scheduling state, mapped onto the enumeration of `docs/contracts/schemas/process.v1.yaml`.
///
/// A letter this provider does not model becomes `unknown` rather than a guess, because spec
/// §35.3 forbids fabricating what was not observed.
#[must_use]
pub fn state_name(state: char) -> &'static str {
    match state {
        'R' => "running",
        'S' => "sleeping",
        'D' => "disk-sleep",
        'T' => "stopped",
        't' => "tracing-stop",
        'Z' => "zombie",
        'X' | 'x' => "dead",
        'I' => "idle",
        _ => "unknown",
    }
}

/// The effective user and group ids from `/proc/<pid>/status`.
///
/// The `Uid:` and `Gid:` lines carry four ids — real, effective, saved and filesystem — and the
/// effective one is what a user means by "whose process is this".
#[must_use]
pub fn parse_status_ids(text: &str) -> (Option<u32>, Option<u32>) {
    let effective = |prefix: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(prefix))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    (effective("Uid:"), effective("Gid:"))
}

/// The path of each line of `/proc/<pid>/cgroup`, whose format is `hierarchy:controllers:path`.
///
/// Split on the first two colons only: a control group a user created may have a `:` in its name,
/// and the path is everything after the controllers.
fn cgroup_paths(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| line.splitn(3, ':').nth(2))
}

/// The systemd unit named by `/proc/<pid>/cgroup`, when a service claims the process.
///
/// A service's control group is `<unit>.service` under its slice. Reading the unit name here
/// costs one file and saves the service provider a reverse lookup; resolving it to a whole
/// `Service` object is that provider's job, not this one's.
///
/// The unit is the *outermost* `.service` on the path. systemd delegates the subtree below a
/// unit with `Delegate=` — `user@<uid>.service` is one — to whoever runs in it, who may create
/// control groups of any name there, `…/user@1000.service/app.slice/sshd.service` included. The
/// system manager only knows the unit it delegated, so that is the one a process below it belongs
/// to; nothing below a delegation can name a system unit (#334, ADR-1443).
#[must_use]
pub fn service_unit(text: &str) -> Option<String> {
    cgroup_paths(text)
        .find_map(|path| {
            path.split('/')
                .find(|component| component.ends_with(".service"))
        })
        .map(ToOwned::to_owned)
}

/// The container named by `/proc/<pid>/cgroup`, when an engine put the process in one.
///
/// Docker, Podman, containerd and CRI-O name the control group of a container after its full id,
/// sixty-four lowercase hex digits, in a shape of their own: `docker-<id>.scope`,
/// `libpod-<id>.scope`, `cri-containerd-<id>.scope` and `crio-<id>.scope` under the systemd
/// driver, `/docker/<id>`, `/libpod_parent/libpod-<id>` and `/kubepods/…/pod<uid>/<id>` under the
/// cgroupfs one (ADR-0983). Only those shapes name a container: a directory that merely carries
/// sixty-four hex digits — which anybody with a delegated subtree can create — names none
/// (#334, ADR-1443). The innermost component in such a shape wins.
///
/// Nothing below a user's delegation (`user@<uid>.service`) names a container, in an engine's
/// shape or not: the user creates and names every control group there, so a container id in one
/// is the user's claim, not the engine's. Rootless containers live exactly there and are not
/// attributed; the shapes above the delegation still are (ADR-1443 amendment).
#[must_use]
pub fn container_id(text: &str) -> Option<String> {
    cgroup_paths(text).find_map(|path| {
        let components: Vec<&str> = path
            .split('/')
            .filter(|part| !part.is_empty())
            .take_while(|part| !is_user_delegation(part))
            .collect();
        components
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, component)| {
                let parent = index
                    .checked_sub(1)
                    .and_then(|before| components.get(before))
                    .copied();
                engine_container_id(component, parent, &components[..index])
            })
            .map(ToOwned::to_owned)
    })
}

/// Whether `component` is a user's service manager, below which systemd delegates the control
/// groups to that user.
fn is_user_delegation(component: &str) -> bool {
    component.starts_with("user@") && component.ends_with(".service")
}

/// The engine's container id `component` carries, given the component above it and every
/// ancestor, when it is in one of the shapes [`container_id`] names.
fn engine_container_id<'a>(
    component: &'a str,
    parent: Option<&str>,
    ancestors: &[&str],
) -> Option<&'a str> {
    const SCOPES: [&str; 4] = ["docker-", "libpod-", "cri-containerd-", "crio-"];
    let id = |candidate: &'a str| {
        (candidate.len() == 64
            && candidate
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
        .then_some(candidate)
    };
    if let Some(inner) = component.strip_suffix(".scope") {
        return SCOPES
            .iter()
            .find_map(|prefix| inner.strip_prefix(*prefix))
            .and_then(id);
    }
    if let Some(inner) = component.strip_prefix("libpod-") {
        return (parent == Some("libpod_parent"))
            .then_some(inner)
            .and_then(id);
    }
    let bare = id(component)?;
    let under_docker = parent == Some("docker");
    let under_kubepods = parent.is_some_and(|parent| parent.starts_with("pod"))
        && ancestors.first() == Some(&"kubepods");
    (under_docker || under_kubepods).then_some(bare)
}

/// The moment the system booted, in seconds since the epoch, from `/proc/stat`'s `btime` line.
///
/// This is what turns field 22 of `/proc/<pid>/stat` — ticks since boot — into the wall-clock
/// start time that spec §23.1 makes half of a process's identity.
pub(crate) fn boot_time_seconds(proc_root: &Path) -> Option<i64> {
    let text = fs::read_to_string(proc_root.join("stat")).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()
}

/// The kernel's identity for this boot, from `/proc/sys/kernel/random/boot_id`.
///
/// A random value the kernel mints once at boot and never changes, so it separates one boot from
/// the next without depending on the wall clock — which is exactly what v0.5 §25.5 asks for and
/// what `btime` cannot give, because an NTP correction moves `btime` inside a single boot.
///
/// `None` where the file cannot be read: a container with a restricted `/proc`, a fixture that
/// does not declare one, a kernel that does not publish it. The absence is reported rather than
/// substituted, and [`crate::ProcessProvider::boot_identity`] states what it falls back to.
pub(crate) fn boot_id(proc_root: &Path) -> Option<String> {
    let text = fs::read_to_string(proc_root.join("sys/kernel/random/boot_id")).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// How long the machine has been up, in seconds, from `/proc/uptime`.
///
/// It is what turns a process's `starttime` — a tick count measured from the same boot — into a
/// lifetime, which is the longest window a single observation can measure a CPU share over
/// (ADR-0232).
pub(crate) fn uptime_seconds(proc_root: &Path) -> Option<f64> {
    let text = fs::read_to_string(proc_root.join("uptime")).ok()?;
    text.split_whitespace().next()?.parse().ok()
}

/// The memory the kernel manages, in bytes: `MemTotal` of `/proc/meminfo`, which prints kibibytes.
pub(crate) fn memory_total_bytes(proc_root: &Path) -> Option<u128> {
    let text = fs::read_to_string(proc_root.join("meminfo")).ok()?;
    let line = text.lines().find(|line| line.starts_with("MemTotal:"))?;
    let kibibytes: u128 = line.split_whitespace().nth(1)?.parse().ok()?;
    kibibytes.checked_mul(1024)
}

/// The frequency of the statistics clock, in ticks per second.
pub(crate) fn clock_ticks() -> u64 {
    sysconf(SysconfVar::CLK_TCK)
        .ok()
        .flatten()
        .and_then(|ticks| u64::try_from(ticks).ok())
        .filter(|ticks| *ticks > 0)
        // Every Linux userspace ABI has used 100 since the tick became a userspace constant; the
        // fallback matters only if `sysconf` itself fails.
        .unwrap_or(100)
}

/// The size of a page, in bytes — the unit `/proc/<pid>/stat` reports the resident set in.
pub(crate) fn page_size() -> u128 {
    sysconf(SysconfVar::PAGE_SIZE)
        .ok()
        .flatten()
        .and_then(|size| u128::try_from(size).ok())
        .filter(|size| *size > 0)
        .unwrap_or(4096)
}

/// Splits `/proc/<pid>/cmdline`, which separates arguments with NUL and ends with one.
#[must_use]
pub fn parse_cmdline(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|argument| !argument.is_empty())
        .map(|argument| String::from_utf8_lossy(argument).into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_keep_the_fields_aligned_when_the_name_contains_spaces_and_parentheses() {
        let line = "4419 ((weird) name) S 1 4419 4419 0 -1 4194304 100 0 0 0 11 22 0 0 20 0 \
                    7 0 987654 123456789 512 18446744073709551615";
        let stat = parse_stat(line).expect("the line is a well-formed stat line");
        assert_eq!(stat.comm, "(weird) name");
        assert_eq!(stat.state, 'S');
        assert_eq!(stat.ppid, 1);
        assert_eq!(stat.utime, 11);
        assert_eq!(stat.stime, 22);
        assert_eq!(stat.threads, 7);
        assert_eq!(stat.starttime, 987_654);
        assert_eq!(stat.vsize, 123_456_789);
        assert_eq!(stat.rss_pages, 512);
    }

    #[test]
    fn should_read_the_effective_ids_when_status_lists_four_of_them() {
        let status = "Name:\tbash\nUid:\t1000\t1001\t1000\t1000\nGid:\t100\t101\t100\t100\n";
        assert_eq!(parse_status_ids(status), (Some(1001), Some(101)));
    }

    #[test]
    fn should_find_the_unit_when_the_cgroup_path_names_a_service() {
        let cgroup = "0::/system.slice/nginx.service\n";
        assert_eq!(service_unit(cgroup).as_deref(), Some("nginx.service"));
        assert_eq!(service_unit("0::/user.slice/user-1000.slice\n"), None);
    }

    #[test]
    fn should_name_the_delegating_unit_when_a_service_is_nested_below_a_delegation() {
        // #334: below `user@1000.service` the user creates control groups of any name. The
        // process belongs to the unit the system manager delegated, never to a system unit the
        // user's directory is named after.
        for cgroup in [
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/sshd.service\n",
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/x:/system.slice/sshd.service\n",
            "1:name=systemd:/user.slice/user-1000.slice/user@1000.service/sshd.service\n",
        ] {
            assert_eq!(
                service_unit(cgroup).as_deref(),
                Some("user@1000.service"),
                "{cgroup:?}"
            );
        }
        assert_eq!(
            service_unit("0::/system.slice/docker.service/payload\n").as_deref(),
            Some("docker.service"),
            "a service's own delegated subtree still belongs to the service"
        );
    }

    #[test]
    fn should_name_a_container_only_in_an_engines_own_shape() {
        // #334: sixty-four hex digits are an engine's id only where the engine put them.
        let id = "4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c0a2b7e1d4f9c";
        for named in [
            format!("0::/system.slice/docker-{id}.scope\n"),
            format!("0::/machine.slice/libpod-{id}.scope/container\n"),
            format!("0::/system.slice/crio-{id}.scope\n"),
            format!("0::/docker/{id}\n"),
            format!("0::/libpod_parent/libpod-{id}\n"),
            format!("0::/kubepods/burstable/pod1a2b-3c4d/{id}\n"),
            format!(
                "0::/kubepods.slice/kubepods-burstable.slice/kubepods-burstable-pod1a2b.slice/cri-containerd-{id}.scope\n"
            ),
        ] {
            assert_eq!(container_id(&named).as_deref(), Some(id), "{named:?}");
        }
        for unnamed in [
            format!("0::/user.slice/user-1000.slice/user@1000.service/app.slice/{id}\n"),
            format!("0::/user.slice/user-1000.slice/user@1000.service/x-{id}.scope\n"),
            format!("0::/user.slice/user-1000.slice/user@1000.service/pod1/{id}\n"),
            format!("0::/system.slice/docker-{id}0.scope\n"),
        ] {
            assert_eq!(container_id(&unnamed), None, "{unnamed:?}");
        }
    }

    #[test]
    fn should_name_a_container_exactly_where_the_spatial_bridge_does() {
        // #334 (Phase B review): the spatial bridge names a container from the same path when a
        // record leaves `container` empty, and is held to the same table, so neither reader
        // attributes a process the other would not — and neither one below a user's delegation.
        for (path, expected) in ono_testkit::cgroup::container_attribution_cases() {
            assert_eq!(
                container_id(&format!("0::{path}\n")).as_deref(),
                expected,
                "{path}"
            );
        }
    }
}

#[cfg(test)]
mod fuzz {
    //! The procfs decoders read text the kernel writes, which is *usually* well formed — and is
    //! not, on an old kernel, in a container with a synthetic `/proc`, or when a process is
    //! named to make it so. Spec §35.6 requires fuzzing of the procfs decoders and ADR-0015 T7
    //! makes an unbounded allocation a release-blocking threat.
    //!
    //! These are unit tests rather than integration tests because the decoders are `pub(crate)`,
    //! and widening an API to test it is a worse trade than testing it from inside (AGENTS.md
    //! §11).
    //!
    //! The contract asserted is narrow: **no panic, and a return.** What a decoder decides a
    //! particular malformed line means is the implementation's business.

    use super::{parse_stat, parse_status_ids};
    use ono_testkit::Rng;

    /// Pieces of the real formats, so a generated line reaches past the first rejection.
    const PIECES: &[&str] = &[
        "1",
        "0",
        "-1",
        " ",
        "(",
        ")",
        "((",
        "))",
        "R",
        "S",
        "Z",
        "\n",
        "\t",
        "\0",
        "18446744073709551615",
        "99999999999999999999999999",
        "Name:",
        "Uid:",
        "Gid:",
        ":",
        "\u{feff}",
        "é",
        "-",
        "+",
        ".",
        "e",
        "comm with spaces",
        "(weird) name",
    ];

    #[test]
    fn should_never_panic_on_anything_that_arrives_as_a_stat_line() {
        let mut rng = Rng::seeded(0x50_52_4f_43);
        for _ in 0..4000 {
            let _ = parse_stat(&rng.assemble(PIECES, 30));
        }
    }

    #[test]
    fn should_never_panic_on_anything_that_arrives_as_a_status_file() {
        let mut rng = Rng::seeded(0x53_54_41_54);
        for _ in 0..4000 {
            let _ = parse_status_ids(&rng.assemble(PIECES, 30));
        }
    }

    #[test]
    fn should_return_rather_than_recurse_on_a_pathologically_long_line() {
        // A line a few kilobytes long is cheap to write and must stay cheap to read.
        for length in [1_000usize, 100_000] {
            let _ = parse_stat(&"1 ".repeat(length));
            let _ = parse_stat(&"(".repeat(length));
            let _ = parse_status_ids(&"Uid:\t".repeat(length));
        }
    }

    #[test]
    fn should_read_a_command_name_that_contains_the_delimiters_it_is_wrapped_in() {
        // A process can be named `((weird) name)`. Splitting on the first `)` is the classic
        // procfs bug and it is reachable by anyone who can name a process.
        // Fields 3 through 24, which is everything the decoder reads.
        let line = "42 (((weird) name)) S 1 0 0 0 0 0 0 0 0 0 100 200 0 0 0 0 3 0 777 4096 10";
        let parsed = parse_stat(line).expect("a stat line with a hostile comm must still parse");
        assert_eq!(parsed.comm, "((weird) name)");
        assert_eq!(parsed.ppid, 1);
        assert_eq!(parsed.state, 'S');
        assert_eq!(
            parsed.starttime, 777,
            "the fields after a hostile comm still line up"
        );
        assert_eq!(parsed.threads, 3);
    }
}
