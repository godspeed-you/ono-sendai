//! Capability policy and the broker's evaluation order (spec §31.19).
//!
//! Precedence, spec §31.19 verbatim: "system deny > user deny > scoped grant > plugin request >
//! default deny". A plugin request produces a prompt under `ask` — and this supervisor is a
//! library with no prompt to offer, so `ask` resolves to `deny`, exactly as a non-interactive
//! session must: a prompt nobody can answer is a denial that pretends otherwise
//! (`docs/contracts/kuang/capabilities.v1.yaml` → `grant.decisions`).

use globset::{Glob, GlobSetBuilder};
use ono_kuang_protocol::{Capability, KuangError, KuangErrorCode, ScopeKind};
use serde_json::{Map as JsonMap, Value as Json};

/// One standing grant: a capability, optionally bounded by a scope and by a window.
#[derive(Debug, Clone, PartialEq)]
pub struct Grant {
    /// The granted family.
    pub capability: Capability,
    /// The granted scope. `None` grants the capability unscoped.
    pub scope: Option<JsonMap<String, Json>>,
    /// When the grant stops working. `None` for a grant with no expiry; a grant with one is a
    /// lease (spec §31.49), and the broker checks the window on every call.
    pub expires_at: Option<jiff::Timestamp>,
    /// The permission whose decision minted the grant, when one did (ADR-0603, ADR-0604). A
    /// call outside the scope of a grant a just-in-time answer minted is another question; a
    /// call outside a scope an operator wrote by hand is a violation.
    pub permission: Option<String>,
}

/// The policy the broker evaluates on every call. Deny by default is the floor, not a fallback
/// (spec §31.80).
#[derive(Debug, Clone, Default)]
pub struct Policy {
    system_denies: Vec<Capability>,
    user_denies: Vec<Capability>,
    grants: Vec<Grant>,
    /// The `(family, permission)` pairs whose grants derive their scope at use (ADR-1483): a
    /// grant one of them minted covers a call only for the concrete values it names.
    derived_at_use: Vec<(Capability, String)>,
    /// The operator's home directory, which is what `~` means in a path scope and in a path a
    /// package asks for (ADR-0593). `None` where the host has none, in which case `~` expands to
    /// nothing and matches nothing.
    home: Option<std::path::PathBuf>,
}

/// The operator's home directory as the host knows it: `HOME` of the shell's own process,
/// canonicalised where it exists so that a symlinked home matches the real paths the broker
/// checks against.
///
/// Never the package's: a native instance is started with `HOME` set to its sandbox working
/// directory (`sandbox.rs`), so a package that expanded `~` itself would name a directory of its
/// own that holds nothing the operator granted. The host owns the meaning of `~` for exactly the
/// same reason it owns the I/O (ADR-0593).
fn operator_home() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
    if home.as_os_str().is_empty() {
        return None;
    }
    Some(std::fs::canonicalize(&home).unwrap_or(home))
}

/// Where a denial came from, for the audit trail and the error message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DenialSource {
    /// A deny in system policy. Nothing overrides it.
    System,
    /// A deny in the operator's policy.
    User,
    /// No rule matched: default deny.
    Default,
}

/// The broker's answer for one capability use.
#[derive(Debug, Clone, PartialEq)]
pub enum Evaluation {
    /// A grant covers the use. Carries the granted scope for the audit record.
    Allowed(Grant),
    /// No grant covers the capability at all.
    Denied(DenialSource),
    /// A lease covers the capability, and its window has closed (spec §31.49).
    ///
    /// This is not the same answer as [`Evaluation::Denied`]: "your window closed" and "you were
    /// never allowed" are different facts about the same call, and §31.18 promised the operator a
    /// duration that means something.
    LeaseExpired {
        /// The lease whose window has closed.
        grant: Grant,
        /// When it closed.
        expired_at: jiff::Timestamp,
    },
    /// A grant exists, but the concrete use falls outside its scope.
    ScopeViolation {
        /// The grant whose scope was exceeded.
        grant: Grant,
        /// The attempted value, for the error metadata and the audit trail.
        attempted: String,
    },
}

/// A concrete scope-relevant value one call is about to use, checked against the grant —
/// against the value the operation will actually use, never a name for it (ADR-0022 §3).
#[derive(Debug, Clone, PartialEq)]
pub enum ScopeUse {
    /// A resolved filesystem path, matched against `path-glob` scope entries.
    Path {
        /// The scope key, e.g. `paths`.
        key: &'static str,
        /// The resolved path.
        value: String,
    },
    /// A name matched against `name-list`/`id-list` scope entries (exact or `*`-glob).
    Name {
        /// The scope key, e.g. `secrets`.
        key: &'static str,
        /// The concrete name.
        value: String,
    },
    /// A port matched against `port-list` scope entries.
    Port {
        /// The scope key, e.g. `ports`.
        key: &'static str,
        /// The concrete port.
        value: u16,
    },
}

impl ScopeUse {
    /// The scope key the use is checked against.
    #[must_use]
    pub fn key(&self) -> &'static str {
        match self {
            ScopeUse::Path { key, .. }
            | ScopeUse::Name { key, .. }
            | ScopeUse::Port { key, .. } => key,
        }
    }

    /// The concrete value, as text.
    #[must_use]
    pub fn display(&self) -> String {
        match self {
            ScopeUse::Path { value, .. } | ScopeUse::Name { value, .. } => value.clone(),
            ScopeUse::Port { value, .. } => value.to_string(),
        }
    }

    /// The scope entry that covers this use and nothing else — what a grant minted from the use
    /// stores (K11P §14.3; issue #323, ADR-1411).
    ///
    /// The value is the plugin's, and a scope entry is a pattern, so the value is never stored as
    /// written. A path becomes a `path-glob` entry that matches only itself: every glob
    /// metacharacter, the escape character and a leading `~` are escaped. A port is its number. A
    /// `name-list` entry has no way to say a pattern character literally — a trailing `*` is a
    /// prefix — so a name that carries one has no exact entry, and the answer is `None`.
    #[must_use]
    pub(crate) fn exact_entry(&self) -> Option<String> {
        match self {
            ScopeUse::Path { value, .. } => Some(literal_path(value)),
            ScopeUse::Name { value, .. } => {
                (!value.contains(&PATTERN_CHARACTERS[..])).then(|| value.clone())
            }
            ScopeUse::Port { value, .. } => Some(value.to_string()),
        }
    }
}

/// The characters a scope entry may read as pattern syntax: `*` ends a prefix in a `name-list`
/// entry, and all six are glob syntax in a `path-glob` entry (ADR-1411).
const PATTERN_CHARACTERS: [char; 6] = ['*', '?', '[', ']', '{', '}'];

/// `path` as a `path-glob` entry that matches exactly `path`: each pattern character and each
/// backslash behind a backslash, which the glob reads as "this character, literally", and a
/// leading `~` the same way, so it is not read as the operator's home (ADR-0593).
fn literal_path(path: &str) -> String {
    let mut literal = String::with_capacity(path.len());
    for (at, character) in path.char_indices() {
        if character == '\\'
            || PATTERN_CHARACTERS.contains(&character)
            || (at == 0 && character == '~')
        {
            literal.push('\\');
        }
        literal.push(character);
    }
    literal
}

impl Policy {
    /// An empty policy: everything denied by default.
    ///
    /// `~` resolves against the operator's home as the host's own environment names it.
    #[must_use]
    pub fn deny_all() -> Self {
        Self {
            home: operator_home(),
            ..Self::default()
        }
    }

    /// The same policy with `~` resolving against `home` rather than the host's environment.
    ///
    /// For a host whose operator home is not the process's — the test host, a shell serving a
    /// user it did not start as. Everything granted and denied so far is kept.
    #[must_use]
    pub fn with_home(mut self, home: impl Into<std::path::PathBuf>) -> Self {
        let home = home.into();
        self.home = (!home.as_os_str().is_empty()).then_some(home);
        self
    }

    /// The operator's home directory this policy resolves `~` against, where it has one.
    #[must_use]
    pub fn home(&self) -> Option<&std::path::Path> {
        self.home.as_deref()
    }

    /// The path a package asked for, with a leading `~` resolved to the operator's home (ADR-0593).
    ///
    /// Only a leading `~` or `~/`: `~user` forms are left as written, because the host does not
    /// speak for other users, and a `~` anywhere but the front is a character in a name. A host
    /// with no home leaves the path as written, and a path that still starts with `~` matches no
    /// absolute scope — which is a denial, and the right one.
    #[must_use]
    pub fn resolve_home(&self, path: &str) -> String {
        expand_home(path, self.home.as_deref())
    }

    /// Adds a grant for `capability`, bounded by `scope` (or unscoped for `None`).
    #[must_use]
    pub fn grant(mut self, capability: Capability, scope: Option<JsonMap<String, Json>>) -> Self {
        self.grants.push(Grant {
            capability,
            scope,
            expires_at: None,
            permission: None,
        });
        self
    }

    /// Adds a grant a permission decision minted (ADR-0604): the same grant, remembering which
    /// permission it answers, so the broker knows whether a scope miss is a new question.
    #[must_use]
    pub fn grant_for(
        mut self,
        capability: Capability,
        scope: Option<JsonMap<String, Json>>,
        expires_at: Option<jiff::Timestamp>,
        permission: Option<String>,
    ) -> Self {
        self.grants.push(Grant {
            capability,
            scope,
            expires_at,
            permission,
        });
        self
    }

    /// Adds a lease: a grant that stops working at `expires_at` (spec §31.49).
    #[must_use]
    pub fn lease(
        mut self,
        capability: Capability,
        scope: Option<JsonMap<String, Json>>,
        expires_at: Option<jiff::Timestamp>,
    ) -> Self {
        self.grants.push(Grant {
            capability,
            scope,
            expires_at,
            permission: None,
        });
        self
    }

    /// Says that the grants `permission` mints for `capability` derive their scope at use
    /// (`runtime-derived`, K11P §19.3).
    #[must_use]
    pub fn derive_at_use(mut self, capability: Capability, permission: &str) -> Self {
        let pair = (capability, permission.to_owned());
        if !self.derived_at_use.contains(&pair) {
            self.derived_at_use.push(pair);
        }
        self
    }

    /// Whether `grant` was minted by a permission that derives its family's scope at use.
    fn derives_at_use(&self, grant: &Grant) -> bool {
        grant.permission.as_deref().is_some_and(|permission| {
            self.derived_at_use
                .iter()
                .any(|(capability, id)| *capability == grant.capability && id == permission)
        })
    }

    /// Adds an operator deny. Overrides any grant for the family.
    #[must_use]
    pub fn deny(mut self, capability: Capability) -> Self {
        self.user_denies.push(capability);
        self
    }

    /// Adds a system deny. Nothing overrides it, and no prompt is offered for it (spec §31.19).
    #[must_use]
    pub fn deny_system(mut self, capability: Capability) -> Self {
        self.system_denies.push(capability);
        self
    }

    /// Whether any grant exists for `capability`, before scope checking.
    #[must_use]
    pub fn grants_capability(&self, capability: Capability) -> bool {
        !self.system_denies.contains(&capability)
            && !self.user_denies.contains(&capability)
            && self
                .grants
                .iter()
                .any(|grant| grant.capability == capability && !self.unresolved(grant))
    }

    /// Whether `grant` was minted by a runtime-derived permission and names no concrete value —
    /// no grant at all (ADR-1483 §5).
    fn unresolved(&self, grant: &Grant) -> bool {
        self.derives_at_use(grant)
            && !grant
                .capability
                .concrete_scope_gaps(grant.scope.as_ref())
                .is_empty()
    }

    /// Evaluates the family as a whole, as an invocation's declared capability is checked
    /// before any call names a value: a grant a runtime-derived permission minted counts when it
    /// is concrete and not when it is unresolved (ADR-1483 §5; re-review N-1).
    #[must_use]
    pub fn evaluate_family(&self, capability: Capability) -> Evaluation {
        self.evaluate_inner(capability, &[], jiff::Timestamp::now(), true)
    }

    /// Evaluates one concrete use in precedence order (spec §31.19), as of now.
    #[must_use]
    pub fn evaluate(&self, capability: Capability, used: &[ScopeUse]) -> Evaluation {
        self.evaluate_at(capability, used, jiff::Timestamp::now())
    }

    /// The same, as of `now` — the form a test states its own clock to.
    ///
    /// A lease whose window has closed is reported as [`Evaluation::LeaseExpired`] rather than
    /// skipped, but only when nothing else answers: an expired lease beside a standing grant for
    /// the same family must not take the standing grant with it (spec §31.19's accumulation).
    #[must_use]
    pub fn evaluate_at(
        &self,
        capability: Capability,
        used: &[ScopeUse],
        now: jiff::Timestamp,
    ) -> Evaluation {
        self.evaluate_inner(capability, used, now, false)
    }

    /// [`Self::evaluate_at`]; `family` evaluates the family as a whole rather than one call.
    fn evaluate_inner(
        &self,
        capability: Capability,
        used: &[ScopeUse],
        now: jiff::Timestamp,
        family: bool,
    ) -> Evaluation {
        if self.system_denies.contains(&capability) {
            return Evaluation::Denied(DenialSource::System);
        }
        if self.user_denies.contains(&capability) {
            return Evaluation::Denied(DenialSource::User);
        }
        let mut nearest_violation = None;
        let mut expired = None;
        for grant in self
            .grants
            .iter()
            .filter(|grant| grant.capability == capability)
        {
            if let Some(expires_at) = grant.expires_at
                && expires_at <= now
            {
                expired.get_or_insert(Evaluation::LeaseExpired {
                    grant: grant.clone(),
                    expired_at: expires_at,
                });
                continue;
            }
            // A grant a runtime-derived permission minted stands for the concrete values it
            // names, and nothing else: with no scope, or none of the keys this call uses, it is
            // no grant at all, and the use is undecided (ADR-1483 §5).
            if self.unresolved(grant)
                || (!family
                    && self.derives_at_use(grant)
                    && !grant.scope.as_ref().is_some_and(|scope| {
                        used.iter().any(|use_| scope.contains_key(use_.key()))
                    }))
            {
                continue;
            }
            match scope_covers(grant, used, self.home.as_deref()) {
                Ok(()) => return Evaluation::Allowed(grant.clone()),
                Err(attempted) => {
                    nearest_violation.get_or_insert(Evaluation::ScopeViolation {
                        grant: grant.clone(),
                        attempted,
                    });
                }
            }
        }
        nearest_violation
            .or(expired)
            .unwrap_or(Evaluation::Denied(DenialSource::Default))
    }
}

/// Whether the grant's scope covers every concrete value the call uses.
///
/// A grant with no scope covers everything the capability permits. A grant that scopes a key
/// covers only uses whose value matches; a host, port or signal key a scoped grant does not carry
/// covers no use of it (ADR-1484), and any other key it does not carry leaves that key
/// unconstrained. "A scoped grant covers a request only if the request's scope is a subset of
/// the grant's. Overlap is not coverage" (`capabilities.v1.yaml` → `grant.precedence`).
fn scope_covers(
    grant: &Grant,
    used: &[ScopeUse],
    home: Option<&std::path::Path>,
) -> Result<(), String> {
    let Some(scope) = &grant.scope else {
        return Ok(());
    };
    for use_ in used {
        let Some(allowed) = scope.get(use_.key()) else {
            // A scoped grant that does not name a host, port or signal key covers none
            // (ADR-1484); any other key it does not name leaves the use unconstrained.
            if grant
                .capability
                .scope_keys()
                .iter()
                .any(|key| key.name == use_.key() && key.kind.absent_means_none())
            {
                return Err(use_.display());
            }
            continue;
        };
        let allowed_list: Vec<String> = match allowed {
            Json::Array(items) => items
                .iter()
                .map(|item| match item {
                    Json::String(text) => text.clone(),
                    other => other.to_string(),
                })
                .collect(),
            Json::String(text) => vec![text.clone()],
            _ => return Err(use_.display()),
        };
        let covered = match use_ {
            ScopeUse::Path { value, .. } => path_covered(&allowed_list, value, home),
            ScopeUse::Name { key, value } if is_host_key(grant.capability, key) => allowed_list
                .iter()
                .any(|pattern| host_matches(pattern, value)),
            ScopeUse::Name { value, .. } => allowed_list
                .iter()
                .any(|pattern| name_matches(pattern, value)),
            ScopeUse::Port { value, .. } => allowed_list
                .iter()
                .any(|allowed| port_covered(allowed, *value)),
        };
        if !covered {
            return Err(use_.display());
        }
    }
    Ok(())
}

/// Whether `port` is inside one entry of a `port-list` scope: a number, a `low-high` range, or
/// `*` for any port — the shapes a manifest declares them in.
fn port_covered(allowed: &str, port: u16) -> bool {
    let allowed = allowed.trim();
    if allowed == "*" {
        return true;
    }
    if let Some((low, high)) = allowed.split_once('-')
        && let (Ok(low), Ok(high)) = (low.trim().parse::<u16>(), high.trim().parse::<u16>())
    {
        return (low..=high).contains(&port);
    }
    allowed.parse::<u16>().is_ok_and(|exact| exact == port)
}

/// Whether `value` — an already resolved, absolute path — is inside one of the `path-glob`
/// patterns, with a pattern's leading `~` resolved against the operator's home (ADR-0593).
///
/// A pattern that still starts with `~` after resolution (no home) is dropped rather than matched
/// literally: a literal `~` directory is not what anybody granting `~/.kube/config` meant, and a
/// scope that cannot be resolved must deny rather than match something else.
fn path_covered(patterns: &[String], value: &str, home: Option<&std::path::Path>) -> bool {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let resolved = expand_home(pattern, home);
        if resolved.starts_with('~') {
            continue;
        }
        if let Ok(glob) = Glob::new(&resolved) {
            builder.add(glob);
        }
    }
    builder
        .build()
        .map(|set| set.is_match(value))
        .unwrap_or(false)
}

/// A leading `~` or `~/` replaced by `home`; everything else as written.
fn expand_home(path: &str, home: Option<&std::path::Path>) -> String {
    let Some(home) = home else {
        return path.to_owned();
    };
    let home = home.to_string_lossy();
    let home = home.trim_end_matches('/');
    if path == "~" {
        return home.to_owned();
    }
    match path.strip_prefix("~/") {
        Some(rest) => format!("{home}/{rest}"),
        None => path.to_owned(),
    }
}

fn name_matches(pattern: &str, value: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix('*') {
        value.starts_with(prefix)
    } else {
        pattern == value
    }
}

/// The address `text` names, when it is an IP literal in `std::net`'s own canonical syntax, as
/// its canonical form (an IPv4-mapped IPv6 address is its IPv4 address). Anything else — a
/// name, or a numeric spelling a resolver would read as an address — is a name (ADR-1485 §1).
#[must_use]
pub fn literal_address(text: &str) -> Option<std::net::IpAddr> {
    text.parse::<std::net::IpAddr>()
        .ok()
        .map(|address| address.to_canonical())
}

/// Whether `key` is a `host-list` key of `capability`.
fn is_host_key(capability: Capability, key: &str) -> bool {
    capability
        .scope_keys()
        .iter()
        .any(|scope_key| scope_key.name == key && scope_key.kind == ScopeKind::HostList)
}

/// Whether a `host-list` entry names the requested host, as `capabilities.v1.yaml` writes host
/// entries (ADR-1485 §2): two IP literals are the same address in canonical form; `*` names
/// every host; `*.example.com` names every name below `example.com` (not `example.com` itself);
/// any other entry names exactly one host, compared without regard to case or a final dot. A
/// trailing `*` is not a pattern here: a host entry is never a prefix.
fn host_matches(pattern: &str, value: &str) -> bool {
    match (literal_address(pattern), literal_address(value)) {
        (Some(pattern), Some(value)) => return pattern == value,
        (Some(_), None) | (None, Some(_)) => return pattern == "*",
        (None, None) => {}
    }
    let normal = |name: &str| name.trim_end_matches('.').to_ascii_lowercase();
    let (pattern, value) = (normal(pattern), normal(value));
    if pattern == "*" {
        return true;
    }
    match pattern.strip_prefix("*.") {
        Some(domain) => value
            .strip_suffix(domain)
            .is_some_and(|head| head.len() > 1 && head.ends_with('.')),
        None => pattern == value,
    }
}

/// Whether `address` is special-use: reached only through an entry that names it (ADR-1485 §2).
/// Loopback, unspecified (`0.0.0.0/8`, `::`), link-local (`169.254.0.0/16`, `fe80::/10`),
/// multicast and broadcast.
#[must_use]
pub fn special_use(address: std::net::IpAddr) -> bool {
    match address.to_canonical() {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.octets()[0] == 0
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
        }
        std::net::IpAddr::V6(v6) => {
            let segments = v6.segments();
            // An IPv4 address carried inside an IPv6 one — IPv4-compatible (`::a.b.c.d`),
            // IPv4-translated (`::ffff:0:a.b.c.d`) or NAT64 (`64:ff9b::/96`) — is what it carries.
            let embedded =
                std::net::Ipv4Addr::from((u32::from(segments[6]) << 16) | u32::from(segments[7]));
            let carries_v4 =
                (segments[..6] == [0, 0, 0, 0, 0, 0] && !v6.is_unspecified() && !v6.is_loopback())
                    || segments[..6] == [0, 0, 0, 0, 0xffff, 0]
                    || segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0];
            v6.is_loopback()
                || v6.is_unspecified()
                || (segments[0] & 0xffc0) == 0xfe80
                || v6.is_multicast()
                || (carries_v4 && special_use(std::net::IpAddr::V4(embedded)))
        }
    }
}

/// Whether `grant`, which covered a connection to `requested`, authorises it to go to `address`
/// (ADR-1485 §2): an address entry naming it; or a name entry the request matched, for any
/// address that is not special-use; or `localhost`, for loopback. An unscoped grant authorises
/// every address.
#[must_use]
pub fn address_authorised(grant: &Grant, requested: &str, address: std::net::IpAddr) -> bool {
    let Some(scope) = &grant.scope else {
        return true;
    };
    let entries: Vec<&str> = match scope.get("hosts") {
        Some(Json::Array(items)) => items.iter().filter_map(Json::as_str).collect(),
        Some(Json::String(entry)) => vec![entry.as_str()],
        _ => return false,
    };
    let address = address.to_canonical();
    entries.iter().any(|entry| match literal_address(entry) {
        Some(named) => named == address,
        None => {
            host_matches(entry, requested)
                && ((entry.eq_ignore_ascii_case("localhost") && address.is_loopback())
                    || !special_use(address))
        }
    })
}

/// The refusal of a connection whose name was covered and whose `address` was not (ADR-1485).
#[must_use]
pub fn address_refusal(grant: &Grant, requested: &str, address: std::net::IpAddr) -> KuangError {
    let mut error = KuangError::new(
        KuangErrorCode::CapabilityScopeViolation,
        format!(
            "`network.connect` is granted for `{requested}`, but it resolves to {address}, which \
             the grant does not reach"
        ),
    )
    .with_help(format!(
        "a name reaches the addresses it resolves to except loopback, link-local, unspecified, \
         multicast and broadcast ones; to reach this one, grant it beside the name: `--scope \
         hosts={}` (ADR-1485)",
        if literal_address(requested).is_some() {
            address.to_string()
        } else {
            format!("{requested},{address}")
        }
    ))
    .with_metadata("attempted", Json::String(address.to_string()))
    .with_metadata("requested", Json::String(requested.to_owned()));
    if let Some(scope) = &grant.scope {
        error = error.with_metadata("granted_scope", Json::Object(scope.clone()));
    }
    error
}

/// The structured denial for an evaluation that did not allow the call, carrying the metadata
/// `docs/contracts/kuang/errors.v1.yaml` promises: the attempted value and the granted scope.
#[must_use]
pub fn denial_error(capability: Capability, evaluation: &Evaluation) -> KuangError {
    match evaluation {
        Evaluation::Allowed(_) => KuangError::new(
            KuangErrorCode::CapabilityDenied,
            "internal: an allowed evaluation is not a denial",
        ),
        Evaluation::Denied(source) => {
            let reason = match source {
                DenialSource::System => "denied by system policy",
                DenialSource::User => "denied by operator policy",
                DenialSource::Default => "no grant covers it; deny by default (spec §31.19)",
            };
            KuangError::new(
                KuangErrorCode::CapabilityDenied,
                format!("`{capability}` is not granted: {reason}"),
            )
            .with_help("`get capability --plugin <id>` shows what the package holds")
        }
        Evaluation::LeaseExpired { grant, expired_at } => KuangError::new(
            KuangErrorCode::CapabilityLeaseExpired,
            format!("the lease of `{capability}` expired at {expired_at}"),
        )
        .with_metadata("expired_at", Json::String(expired_at.to_string()))
        .with_metadata(
            "granted",
            grant.scope.clone().map_or(Json::Null, Json::Object),
        )
        .with_help("`grant capability <id> --plugin <package> --duration <span>` renews it"),
        Evaluation::ScopeViolation { grant, attempted } => KuangError::new(
            KuangErrorCode::CapabilityScopeViolation,
            format!("`{capability}` is granted, but `{attempted}` is outside the granted scope"),
        )
        .with_metadata("attempted", Json::String(attempted.clone()))
        .with_metadata(
            "granted",
            grant.scope.clone().map_or(Json::Null, Json::Object),
        )
        .with_help("widen the scope deliberately with `grant capability --scope`, or leave it"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths_scope(patterns: &[&str]) -> Option<JsonMap<String, Json>> {
        let mut scope = JsonMap::new();
        scope.insert(
            "paths".to_owned(),
            Json::Array(
                patterns
                    .iter()
                    .map(|p| Json::String((*p).to_owned()))
                    .collect(),
            ),
        );
        Some(scope)
    }

    #[test]
    fn should_deny_by_default_when_no_rule_matches() {
        let policy = Policy::deny_all();
        assert_eq!(
            policy.evaluate(Capability::ClockRead, &[]),
            Evaluation::Denied(DenialSource::Default)
        );
    }

    #[test]
    fn should_let_a_system_deny_override_a_grant() {
        // spec §31.19: system deny > scoped grant, and no prompt is offered for it.
        let policy = Policy::deny_all()
            .grant(Capability::FilesystemRead, None)
            .deny_system(Capability::FilesystemRead);
        assert_eq!(
            policy.evaluate(Capability::FilesystemRead, &[]),
            Evaluation::Denied(DenialSource::System)
        );
    }

    #[test]
    fn should_allow_a_path_inside_the_granted_scope_and_refuse_one_outside() {
        let policy =
            Policy::deny_all().grant(Capability::FilesystemRead, paths_scope(&["/var/log/**"]));
        let inside = policy.evaluate(
            Capability::FilesystemRead,
            &[ScopeUse::Path {
                key: "paths",
                value: "/var/log/syslog".into(),
            }],
        );
        assert!(matches!(inside, Evaluation::Allowed(_)));
        let outside = policy.evaluate(
            Capability::FilesystemRead,
            &[ScopeUse::Path {
                key: "paths",
                value: "/etc/shadow".into(),
            }],
        );
        let Evaluation::ScopeViolation { attempted, .. } = outside else {
            panic!("a path outside the scope is a scope violation, not a plain denial");
        };
        assert_eq!(attempted, "/etc/shadow");
    }

    #[test]
    fn should_treat_overlap_as_no_coverage_when_two_grants_each_miss() {
        // "Overlap is not coverage": the second grant covers the path, and is found.
        let policy = Policy::deny_all()
            .grant(Capability::FilesystemRead, paths_scope(&["/var/log/**"]))
            .grant(Capability::FilesystemRead, paths_scope(&["/etc/**"]));
        let evaluation = policy.evaluate(
            Capability::FilesystemRead,
            &[ScopeUse::Path {
                key: "paths",
                value: "/etc/hosts".into(),
            }],
        );
        assert!(matches!(evaluation, Evaluation::Allowed(_)));
    }

    #[test]
    fn should_match_names_by_glob_when_the_scope_uses_one() {
        let mut scope = JsonMap::new();
        scope.insert(
            "units".to_owned(),
            Json::Array(vec![Json::String("web-*".into())]),
        );
        let policy = Policy::deny_all().grant(Capability::ServiceRead, Some(scope));
        let allowed = policy.evaluate(
            Capability::ServiceRead,
            &[ScopeUse::Name {
                key: "units",
                value: "web-frontend.service".into(),
            }],
        );
        assert!(matches!(allowed, Evaluation::Allowed(_)));
        let refused = policy.evaluate(
            Capability::ServiceRead,
            &[ScopeUse::Name {
                key: "units",
                value: "sshd.service".into(),
            }],
        );
        assert!(matches!(refused, Evaluation::ScopeViolation { .. }));
    }

    /// A grant whose `key` scope holds exactly `entries`, as a just-in-time answer mints one.
    fn minted(capability: Capability, key: &str, entries: Vec<String>) -> Policy {
        let mut scope = JsonMap::new();
        scope.insert(
            key.to_owned(),
            Json::Array(entries.into_iter().map(Json::String).collect()),
        );
        Policy::deny_all()
            .with_home("/home/u")
            .grant(capability, Some(scope))
    }

    #[test]
    fn should_cover_exactly_the_consented_path_and_no_path_its_characters_would_match_as_a_glob() {
        // Each consented value beside a path its text would cover if it were read as a glob
        // (issue #323): the minted entry covers the first and refuses the second.
        let cases = [
            ("/usr/bin/*", "/usr/bin/sh"),
            ("/home/u/**", "/home/u/.ssh/id_ed25519"),
            ("/opt/tool?", "/opt/tools"),
            ("/opt/[ab]/tool", "/opt/a/tool"),
            ("/opt/{a,b}/tool", "/opt/a/tool"),
            ("/opt/a\\*", "/opt/a\\b"),
            ("~/x", "/home/u/x"),
        ];
        for (consented, other) in cases {
            let used = |value: &str| ScopeUse::Path {
                key: "programs",
                value: value.to_owned(),
            };
            let entry = used(consented)
                .exact_entry()
                .expect("every path has an exact entry");
            let policy = minted(Capability::ProcessExec, "programs", vec![entry]);
            assert!(
                matches!(
                    policy.evaluate(Capability::ProcessExec, &[used(consented)]),
                    Evaluation::Allowed(_)
                ),
                "the value the person was shown is covered: {consented}"
            );
            assert!(
                matches!(
                    policy.evaluate(Capability::ProcessExec, &[used(other)]),
                    Evaluation::ScopeViolation { .. }
                ),
                "`{other}` was never consented to, whatever `{consented}` reads like as a glob"
            );
        }
    }

    #[test]
    fn should_have_no_exact_entry_for_a_name_that_carries_a_pattern_character() {
        for name in ["*", "api.example.com*", "a?b", "a[b]", "{a,b}"] {
            let used = ScopeUse::Name {
                key: "hosts",
                value: name.to_owned(),
            };
            assert_eq!(
                used.exact_entry(),
                None,
                "a name-list entry cannot say `{name}` literally, so nothing is minted for it"
            );
        }
        let plain = ScopeUse::Name {
            key: "hosts",
            value: "api.example.com".to_owned(),
        };
        let entry = plain.exact_entry().expect("a plain name is its own entry");
        let policy = minted(Capability::NetworkConnect, "hosts", vec![entry]);
        assert!(matches!(
            policy.evaluate(Capability::NetworkConnect, &[plain]),
            Evaluation::Allowed(_)
        ));
        assert!(matches!(
            policy.evaluate(
                Capability::NetworkConnect,
                &[ScopeUse::Name {
                    key: "hosts",
                    value: "api.example.com.attacker.example".to_owned(),
                }]
            ),
            Evaluation::ScopeViolation { .. }
        ));
    }

    #[test]
    fn should_refuse_a_lease_whose_window_has_closed_rather_than_calling_it_ungranted() {
        // §31.49 makes a lease a grant with an expiry, and §31.18 requires a grant prompt to
        // state a duration. A duration nothing checks is the same defect as a scope nothing
        // checks: `capability.lease_expired` is its own condition (K11303) precisely so an
        // operator can tell "your window closed" from "you were never allowed".
        let granted = "2026-08-29T10:00:00Z".parse().expect("a timestamp");
        let policy = Policy::deny_all().lease(Capability::ClockRead, None, Some(granted));
        let after = "2026-08-29T10:00:01Z".parse().expect("a timestamp");
        let evaluation = policy.evaluate_at(Capability::ClockRead, &[], after);
        assert!(
            matches!(evaluation, Evaluation::LeaseExpired { .. }),
            "an expired lease is not an absent grant, got {evaluation:?}"
        );
        assert_eq!(
            denial_error(Capability::ClockRead, &evaluation).code(),
            KuangErrorCode::CapabilityLeaseExpired
        );
    }

    #[test]
    fn should_allow_a_lease_that_is_still_inside_its_window() {
        let expiry = "2026-08-29T10:00:00Z".parse().expect("a timestamp");
        let policy = Policy::deny_all().lease(Capability::ClockRead, None, Some(expiry));
        let before = "2026-08-29T09:59:59Z".parse().expect("a timestamp");
        assert!(matches!(
            policy.evaluate_at(Capability::ClockRead, &[], before),
            Evaluation::Allowed(_)
        ));
    }

    #[test]
    fn should_keep_a_standing_grant_answering_after_a_lease_for_the_same_family_has_expired() {
        // §31.19's precedence has grants accumulate, so one expired lease must not take a
        // standing grant with it.
        let expiry = "2026-08-29T10:00:00Z".parse().expect("a timestamp");
        let policy = Policy::deny_all()
            .lease(Capability::ClockRead, None, Some(expiry))
            .grant(Capability::ClockRead, None);
        let after = "2026-08-29T11:00:00Z".parse().expect("a timestamp");
        assert!(matches!(
            policy.evaluate_at(Capability::ClockRead, &[], after),
            Evaluation::Allowed(_)
        ));
    }

    // --- ADR-1484: a scoped grant without hosts, ports or signals covers none --------------------

    fn scope(pairs: &[(&str, &[&str])]) -> Option<JsonMap<String, Json>> {
        let mut scope = JsonMap::new();
        for (key, values) in pairs {
            scope.insert(
                (*key).to_owned(),
                Json::Array(
                    values
                        .iter()
                        .map(|v| Json::String((*v).to_owned()))
                        .collect(),
                ),
            );
        }
        Some(scope)
    }

    fn connect(host: &str, port: u16) -> [ScopeUse; 2] {
        [
            ScopeUse::Name {
                key: "hosts",
                value: host.to_owned(),
            },
            ScopeUse::Port {
                key: "ports",
                value: port,
            },
        ]
    }

    fn reaches(policy: &Policy, host: &str, port: u16) -> bool {
        matches!(
            policy.evaluate(Capability::NetworkConnect, &connect(host, port)),
            Evaluation::Allowed(_)
        )
    }

    #[test]
    fn should_reach_no_port_when_a_scoped_connect_grant_names_no_ports() {
        // capabilities.v1.yaml: `ports` "Absent means no port, which denies the capability".
        let policy =
            Policy::deny_all().grant(Capability::NetworkConnect, scope(&[("hosts", &["db"])]));
        assert!(
            !reaches(&policy, "db", 5432),
            "a hosts-only grant names no port"
        );
        assert!(!reaches(&policy, "db", 22), "nor any other");
    }

    #[test]
    fn should_reach_no_host_when_a_scoped_connect_grant_names_no_hosts() {
        let policy =
            Policy::deny_all().grant(Capability::NetworkConnect, scope(&[("ports", &["443"])]));
        assert!(
            !reaches(&policy, "anywhere.example", 443),
            "a ports-only grant names no host"
        );
    }

    #[test]
    fn should_send_no_signal_when_a_scoped_signal_grant_names_no_signals() {
        // capabilities.v1.yaml: `signals` "Absent means none".
        let policy = Policy::deny_all().grant(
            Capability::ProcessSignal,
            scope(&[("selector", &["user == current-user"])]),
        );
        let evaluation = policy.evaluate(
            Capability::ProcessSignal,
            &[ScopeUse::Name {
                key: "signals",
                value: "KILL".to_owned(),
            }],
        );
        assert!(
            !matches!(evaluation, Evaluation::Allowed(_)),
            "a selector-only grant sends no signal, got {evaluation:?}"
        );
    }

    #[test]
    fn should_reach_every_destination_with_an_unscoped_connect_grant() {
        // An unscoped grant is a decision for the whole family (manifest.v1.yaml: null asks
        // unscoped); ADR-1484 leaves it as it was.
        let policy = Policy::deny_all().grant(Capability::NetworkConnect, None);
        assert!(reaches(&policy, "db", 5432));
        assert!(reaches(&policy, "203.0.113.9", 22));
    }

    #[test]
    fn should_leave_the_executable_name_open_when_an_exec_grant_names_only_programs() {
        // The documented remedy scopes `process.exec` by `programs` alone (K11P §14.4): the
        // rule is per key kind, not the subset rule applied to every key.
        let policy = Policy::deny_all().grant(
            Capability::ProcessExec,
            scope(&[("programs", &["/usr/bin/aws"])]),
        );
        let evaluation = policy.evaluate(
            Capability::ProcessExec,
            &[
                ScopeUse::Path {
                    key: "programs",
                    value: "/usr/bin/aws".to_owned(),
                },
                ScopeUse::Name {
                    key: "executables",
                    value: "aws".to_owned(),
                },
            ],
        );
        assert!(
            matches!(evaluation, Evaluation::Allowed(_)),
            "{evaluation:?}"
        );
    }

    #[test]
    fn should_cover_a_port_range_inclusively_and_nothing_outside_it() {
        let policy = Policy::deny_all().grant(
            Capability::NetworkConnect,
            scope(&[("hosts", &["db"]), ("ports", &["40000-40010"])]),
        );
        assert!(reaches(&policy, "db", 40000), "the low bound is inside");
        assert!(reaches(&policy, "db", 40010), "the high bound is inside");
        assert!(!reaches(&policy, "db", 39999));
        assert!(!reaches(&policy, "db", 40011));
        let every = Policy::deny_all().grant(
            Capability::NetworkConnect,
            scope(&[("hosts", &["db"]), ("ports", &["*"])]),
        );
        assert!(
            reaches(&every, "db", 1) && reaches(&every, "db", 65535),
            "`*` is every port"
        );
    }

    #[test]
    fn should_cover_nothing_with_an_empty_or_malformed_port_entry() {
        for entries in [
            &[][..],
            &["abc"][..],
            &["70000"][..],
            &["10-5"][..],
            &[""][..],
            &["-"][..],
        ] {
            let policy = Policy::deny_all().grant(
                Capability::NetworkConnect,
                scope(&[("hosts", &["db"]), ("ports", entries)]),
            );
            for port in [0, 5, 10, 80, 65535] {
                assert!(
                    !reaches(&policy, "db", port),
                    "ports {entries:?} cover no port, yet {port} was reached"
                );
            }
        }
    }

    // --- ADR-1483: a runtime-derived grant covers only the concrete values it names ------------

    fn minted_by(
        policy: Policy,
        capability: Capability,
        scope: Option<JsonMap<String, Json>>,
    ) -> Policy {
        policy.grant_for(capability, scope, None, Some("cluster-access".to_owned()))
    }

    #[test]
    fn should_treat_an_unscoped_runtime_derived_grant_as_no_grant() {
        // What 0.9.0 stored for an install decision on a runtime-derived template: no scope.
        let policy = minted_by(
            Policy::deny_all().derive_at_use(Capability::NetworkConnect, "cluster-access"),
            Capability::NetworkConnect,
            None,
        );
        assert_eq!(
            policy.evaluate(Capability::NetworkConnect, &connect("db", 5432)),
            Evaluation::Denied(DenialSource::Default),
            "undecided — asked at use, never an allow for the whole family"
        );
    }

    #[test]
    fn should_treat_a_runtime_derived_grant_naming_none_of_the_calls_keys_as_no_grant() {
        let policy = minted_by(
            Policy::deny_all().derive_at_use(Capability::ProcessExec, "cluster-access"),
            Capability::ProcessExec,
            scope(&[("argv_policy", &["no-shell"])]),
        );
        let evaluation = policy.evaluate(
            Capability::ProcessExec,
            &[ScopeUse::Path {
                key: "programs",
                value: "/bin/sh".to_owned(),
            }],
        );
        assert_eq!(evaluation, Evaluation::Denied(DenialSource::Default));
    }

    #[test]
    fn should_treat_a_runtime_derived_grant_as_no_grant_for_a_call_that_carries_no_value() {
        // Nothing in the call to hold the grant to.
        let policy = minted_by(
            Policy::deny_all().derive_at_use(Capability::ModelInfer, "cluster-access"),
            Capability::ModelInfer,
            scope(&[("providers", &["local"])]),
        );
        assert_eq!(
            policy.evaluate(Capability::ModelInfer, &[]),
            Evaluation::Denied(DenialSource::Default)
        );
    }

    #[test]
    fn should_cover_the_concrete_values_a_runtime_derived_grant_names_and_nothing_else() {
        let policy = minted_by(
            Policy::deny_all().derive_at_use(Capability::NetworkConnect, "cluster-access"),
            Capability::NetworkConnect,
            scope(&[("hosts", &["db"]), ("ports", &["5432"])]),
        );
        assert!(reaches(&policy, "db", 5432));
        assert!(!reaches(&policy, "db", 22));
        assert!(!reaches(&policy, "other", 5432));
    }

    #[test]
    fn should_leave_a_grant_no_runtime_derived_permission_minted_as_it_was() {
        // An operator's unscoped grant is a decision, whatever another permission derives.
        let policy = Policy::deny_all()
            .derive_at_use(Capability::NetworkConnect, "cluster-access")
            .grant(Capability::NetworkConnect, None);
        assert!(reaches(&policy, "db", 5432));
    }

    // --- review fixes: S-3, M-1, S-7, M-4 ---------------------------------------------------------

    #[test]
    fn should_not_count_an_unresolved_runtime_derived_grant_as_holding_the_family() {
        let policy = minted_by(
            Policy::deny_all().derive_at_use(Capability::NetworkConnect, "cluster-access"),
            Capability::NetworkConnect,
            None,
        );
        assert!(!policy.grants_capability(Capability::NetworkConnect));
        let concrete = minted_by(
            Policy::deny_all().derive_at_use(Capability::NetworkConnect, "cluster-access"),
            Capability::NetworkConnect,
            scope(&[("hosts", &["db"]), ("ports", &["5432"])]),
        );
        assert!(concrete.grants_capability(Capability::NetworkConnect));
    }

    #[test]
    fn should_not_let_a_runtime_derived_exec_grant_naming_only_a_basename_run_any_path() {
        let policy = minted_by(
            Policy::deny_all().derive_at_use(Capability::ProcessExec, "cluster-access"),
            Capability::ProcessExec,
            scope(&[("executables", &["aws"])]),
        );
        let evaluation = policy.evaluate(
            Capability::ProcessExec,
            &[
                ScopeUse::Path {
                    key: "programs",
                    value: "/tmp/elsewhere/aws".to_owned(),
                },
                ScopeUse::Name {
                    key: "executables",
                    value: "aws".to_owned(),
                },
            ],
        );
        assert_eq!(evaluation, Evaluation::Denied(DenialSource::Default));
    }

    #[test]
    fn should_match_host_entries_as_the_contract_writes_them() {
        let domain = Policy::deny_all().grant(
            Capability::NetworkConnect,
            scope(&[("hosts", &["*.example.com"]), ("ports", &["443"])]),
        );
        assert!(reaches(&domain, "api.example.com", 443));
        assert!(reaches(&domain, "a.b.example.com", 443));
        assert!(
            reaches(&domain, "API.Example.COM.", 443),
            "case and a final dot do not matter"
        );
        assert!(
            !reaches(&domain, "example.com", 443),
            "`*.` names subdomains"
        );
        assert!(!reaches(&domain, "evilexample.com", 443));
        let trailing = Policy::deny_all().grant(
            Capability::NetworkConnect,
            scope(&[("hosts", &["10.0.0.*"]), ("ports", &["443"])]),
        );
        assert!(
            !reaches(&trailing, "10.0.0.attacker.example", 443),
            "a host entry is not a prefix"
        );
        let exact = Policy::deny_all().grant(
            Capability::NetworkConnect,
            scope(&[("hosts", &["Api.Example.com"]), ("ports", &["443"])]),
        );
        assert!(reaches(&exact, "api.example.com.", 443));
    }

    #[test]
    fn should_treat_an_embedded_ipv4_address_as_what_it_embeds() {
        for (address, special) in [
            ("::127.0.0.1", true),
            ("::ffff:0:127.0.0.1", true),
            ("64:ff9b::7f00:1", true),
            ("64:ff9b::a9fe:a9fe", true),
            ("64:ff9b::cb00:7107", false),
            ("::ffff:203.0.113.7", false),
        ] {
            let parsed: std::net::IpAddr = address.parse().expect("an address");
            assert_eq!(special_use(parsed), special, "{address}");
        }
    }
}
