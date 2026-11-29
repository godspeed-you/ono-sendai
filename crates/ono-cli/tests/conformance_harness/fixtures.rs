//! The worlds the command conformance harness fakes for an example that would otherwise read the
//! host's own (#291, ADR-1126).
//!
//! The register `docs/contracts/conformance/command_examples.yaml` gives an example a fixture
//! under `fixtures:`, and the generated case carries it. The example then runs against the
//! fixture instead of the machine that runs the suite, so its answer is the same on a host with
//! another package manager, or with none.

use std::path::{Path, PathBuf};

/// A world faked for one example.
#[derive(Clone, Copy, Debug)]
pub enum Fixture {
    /// Fake dpkg and apt on a scratch `PATH` that is the whole `PATH` (ADR-0115's pattern):
    /// `curl`, `nginx` and `openssl` installed, `postgresql` and `postgresql-16` known to the
    /// repositories, one apt source. Every form that would change a package or an index refuses,
    /// loudly, and writes what it was asked to the mutation log.
    PackageDatabase,
}

/// A fixture laid out in a scratch directory.
pub struct Installed {
    /// The directory that is the example's whole `PATH`.
    pub path: PathBuf,
    /// Where a fake that was asked to change something wrote what it was asked.
    pub mutation_log: PathBuf,
}

impl Fixture {
    /// Lays the fixture out under `dir`.
    pub fn install(self, dir: &Path) -> Installed {
        match self {
            Self::PackageDatabase => package_database(dir),
        }
    }
}

/// The packages dpkg has installed, as `dpkg-query -W -f '${Package}\t${Version}\t${Status}\n'`
/// prints them.
const DPKG_QUERY: &str = r#"#!/bin/sh
entry() {
  case "$1" in
    curl) printf 'curl\t8.5.0-2ubuntu10.6\tinstall ok installed\n';;
    nginx) printf 'nginx\t1.24.0-2ubuntu7.1\tinstall ok installed\n';;
    openssl) printf 'openssl\t3.0.13-0ubuntu3.4\tinstall ok installed\n';;
    *) return 1;;
  esac
}
case "$1" in
  --version) echo 'Debian dpkg-query package management program version 1.22.6 (amd64).'; exit 0;;
  -W) shift;;
  *) echo "dpkg-query: the conformance fixture answers only -W, not $*" >&2; exit 2;;
esac
if [ "$1" = -f ]; then shift 2; fi
if [ "$1" = -- ]; then shift; fi
if [ $# -eq 0 ]; then
  for name in curl nginx openssl; do entry "$name"; done
  exit 0
fi
status=0
for name in "$@"; do
  entry "$name" || { echo "dpkg-query: no packages found matching $name" >&2; status=1; }
done
exit $status
"#;

/// The repositories' index, as `apt-cache search` and `apt-cache pkgnames` read it.
const APT_CACHE: &str = r#"#!/bin/sh
known='curl nginx openssl postgresql postgresql-16'
describe() {
  case "$1" in
    curl) echo 'command line tool for transferring data with URL syntax';;
    nginx) echo 'small, powerful, scalable web/proxy server';;
    openssl) echo 'Secure Sockets Layer toolkit - cryptographic utility';;
    postgresql) echo 'object-relational SQL database (supported version)';;
    postgresql-16) echo 'The World'"'"'s Most Advanced Open Source Relational Database';;
  esac
}
case "$1" in
  --version) echo 'apt 2.7.14 (amd64)'; exit 0;;
  search)
    for name in $known; do
      case "$name" in *"$2"*) printf '%s - %s\n' "$name" "$(describe "$name")";; esac
    done
    exit 0;;
  pkgnames)
    shift
    if [ "$1" = -- ]; then shift; fi
    for name in $known; do
      case "$name" in "$1"*) echo "$name";; esac
    done
    exit 0;;
esac
echo "E: the conformance fixture does not fake apt-cache $*" >&2
exit 100
"#;

/// apt-get's read-only forms, and a refusal of every other.
const APT_GET: &str = r#"#!/bin/sh
case "$1 $2" in
  '--version '*) echo 'apt 2.7.14 (amd64)'; exit 0;;
  'update --print-uris')
    printf "'http://archive.ubuntu.com/ubuntu/dists/noble/InRelease' archive.ubuntu.com_ubuntu_dists_noble_InRelease 0 \n"
    printf "'http://archive.ubuntu.com/ubuntu/dists/noble/main/binary-amd64/Packages.xz' archive.ubuntu.com_ubuntu_dists_noble_main_binary-amd64_Packages 0 \n"
    exit 0;;
  'indextargets '*)
    printf 'http://archive.ubuntu.com/ubuntu/\tnoble\tmain\tUbuntu\tUbuntu\t@LISTS@/archive.ubuntu.com_ubuntu_dists_noble_main_binary-amd64_Packages\n'
    exit 0;;
esac
@REFUSE@
"#;

/// `apt-config shell LISTS Dir::State::lists/f`, pointing at the fixture's own index directory.
const APT_CONFIG: &str = r#"#!/bin/sh
case "$1" in
  --version) echo 'apt 2.7.14 (amd64)'; exit 0;;
  shell) printf "%s='@LISTS@/'\n" "$2"; exit 0;;
esac
exit 0
"#;

/// A manager that only ever changes something: its version, and a refusal of every other form.
const MUTATOR: &str = r#"#!/bin/sh
case "$1" in
  --version) echo '@NAME@ 2.7.14 (amd64)'; exit 0;;
esac
@REFUSE@
"#;

fn package_database(dir: &Path) -> Installed {
    let path = dir.join("fixture-bin");
    let lists = dir.join("fixture-apt-lists");
    std::fs::create_dir_all(&path).expect("create the fixture's PATH");
    std::fs::create_dir_all(&lists).expect("create the fixture's index directory");
    std::fs::write(
        lists.join("archive.ubuntu.com_ubuntu_dists_noble_main_binary-amd64_Packages"),
        "Package: openssl\n",
    )
    .expect("write the fixture's index");
    let mutation_log = dir.join("fixture-package-mutations.log");
    let refuse = format!(
        "printf '%s %s\\n' \"${{0##*/}}\" \"$*\" >> '{}'\n\
         echo \"E: the conformance fixture refuses to change the package database: ${{0##*/}} $*\" >&2\n\
         exit 100",
        mutation_log.display()
    );
    let lists = lists.display().to_string();
    let fill = |body: &str, name: &str| {
        body.replace("@REFUSE@", &refuse)
            .replace("@LISTS@", &lists)
            .replace("@NAME@", name)
    };
    let scripts = [
        ("dpkg-query", fill(DPKG_QUERY, "dpkg-query")),
        ("apt-cache", fill(APT_CACHE, "apt-cache")),
        ("apt-get", fill(APT_GET, "apt-get")),
        ("apt-config", fill(APT_CONFIG, "apt-config")),
        ("apt-mark", fill(MUTATOR, "apt-mark")),
        ("apt", fill(MUTATOR, "apt")),
        ("dpkg", fill(MUTATOR, "dpkg")),
    ];
    for (name, body) in &scripts {
        ono_testkit::executable_script(&path, name, body);
    }
    Installed { path, mutation_log }
}
