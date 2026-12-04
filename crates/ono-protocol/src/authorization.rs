//! Who a listening agent lets in, and what it lets them do (v0.4.1 §9, §10).
//!
//! [`crate::trust`] answers a different question. It decides whether the key a peer proved it
//! holds is the key that peer had last time — identity, not permission. §9.1 states the gap this
//! module closes in one sentence: "a valid client certificate proves only that the connecting
//! process holds a private key. It does not prove that the agent operator wants to expose system
//! data or actions to that key."
//!
//! # The store
//!
//! [`AuthorizedClients`] is the `authorized_clients` file of §9.2 — line-oriented, human-readable
//! and **strictly parsed**. One line is one client:
//!
//! ```text
//! # ono authorized clients: one line per client key.
//! sha256:1f0c… observe=true
//! sha256:9ab4… observe=true actions=process.signal,service.manage label=deploy
//! ```
//!
//! Three properties are not conveniences and must not be softened:
//!
//! - **A malformed line fails the whole load.** §9.2 forbids treating a malformed store as empty
//!   and forbids falling back to permissive access; §65.2 and §65.4 name the fail-open variants
//!   as failure modes with names. So the parser returns
//!   [`ErrorCode::RemoteAuthorizationStoreInvalid`] naming the file and the line, and the agent
//!   that cannot load its policy does not listen.
//! - **A missing store and an unreadable store are different conditions.** Both authorize nobody;
//!   they are told apart in the refusal, because "you are not on the list" and "there is no list"
//!   send an operator to different places.
//! - **An action grant is an exact capability id.** [`ActionGrant`] cannot hold `*`,
//!   `process.*`, a risk class or a prefix — not because those are validated away, but because
//!   the grammar of the type has no room for them (§9.5, and the shape of `Budget` in ADR-0453).
//!
//! # The context
//!
//! [`AuthorizationContext`] is §10.3: built once, immediately after the transport authenticated
//! the peer, and immutable for the life of the connection. It has no `&mut self` method and no
//! setter, so a request handler cannot widen the policy it was handed, and nothing re-reads the
//! file per request. Authorization changes therefore reach the next connection, never the one
//! already running — a running connection's *grant* is fixed. Whether the connection continues to
//! exist is a different question, and §12.5's answer to it lives in `ono-remote`'s listening
//! agent: removing a client key ends the sessions that key holds (ADR-0505).

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ono_core::ErrorCode;
use ono_value::{ErrorValue, Value};

use crate::trust::Fingerprint;

/// One capability id an operator granted a client, and nothing that stands for several.
///
/// The grammar is the one `docs/contracts/capabilities.yaml` uses for its provider capabilities:
/// lowercase segments of letters, digits and dashes, separated by dots, at least two of them.
/// `*`, `process.*`, `**`, `mutate`, `process.` and the empty string are all outside it, so a
/// wildcard grant cannot be constructed, stored, parsed or compared — §9.5's "wildcards MUST NOT
/// be the storage default" is met by there being no wildcard to store.
///
/// ```
/// use ono_protocol::ActionGrant;
///
/// assert!("process.signal".parse::<ActionGrant>().is_ok());
/// assert!("process.*".parse::<ActionGrant>().is_err());
/// assert!("*".parse::<ActionGrant>().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionGrant(String);

impl ActionGrant {
    /// The capability id this grant names.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ActionGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ActionGrant {
    type Err = ErrorValue;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let segments: Vec<&str> = text.split('.').collect();
        let well_formed = segments.len() >= 2
            && segments.iter().all(|segment| {
                !segment.is_empty()
                    && segment.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
                    })
            });
        if well_formed {
            return Ok(Self(text.to_owned()));
        }
        Err(ErrorValue::new(
            ErrorCode::RemoteAuthorizationStoreInvalid,
            format!("`{text}` is not a capability id, so it cannot be granted"),
        )
        .with_retryable(false)
        .with_help(
            "an action grant names one exact capability from docs/contracts/capabilities.yaml, such \
             as `process.signal` (v0.4.1 section 9.5). A pattern, a risk class or `*` is not a \
             grant: a capability added in a later version would then be authorized by something \
             written before it existed.",
        ))
    }
}

/// One client an operator authorized, as §9.3 models it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizedClient {
    fingerprint: Fingerprint,
    label: Option<String>,
    observe: bool,
    actions: BTreeSet<ActionGrant>,
}

impl AuthorizedClient {
    /// A client that may observe and do nothing else — the default grant of §9.4.
    #[must_use]
    pub fn observing(fingerprint: Fingerprint) -> Self {
        Self {
            fingerprint,
            label: None,
            observe: true,
            actions: BTreeSet::new(),
        }
    }

    /// Names the client, for the operator's own reading and for the audit trail.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Sets whether the client may query and subscribe.
    #[must_use]
    pub const fn with_observe(mut self, observe: bool) -> Self {
        self.observe = observe;
        self
    }

    /// Replaces the action allowlist with these exact capability ids.
    #[must_use]
    pub fn with_actions<I: IntoIterator<Item = ActionGrant>>(mut self, actions: I) -> Self {
        self.actions = actions.into_iter().collect();
        self
    }

    /// The key this entry authorizes.
    #[must_use]
    pub const fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }

    /// What the operator called the client, where they called it anything.
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// Whether the client may query and subscribe.
    #[must_use]
    pub const fn observes(&self) -> bool {
        self.observe
    }

    /// The exact capability ids the client may act with, in id order.
    #[must_use]
    pub fn actions(&self) -> &BTreeSet<ActionGrant> {
        &self.actions
    }
}

/// The `authorized_clients` store of §9.2: the clients an operator listed, and where they listed
/// them.
///
/// A store that is *absent* holds no entries and says so ([`is_present`](Self::is_present)); a
/// store that is *malformed* is never one of these values at all, because [`open`](Self::open)
/// returns the refusal instead.
#[derive(Debug, Clone, Default)]
pub struct AuthorizedClients {
    entries: Vec<AuthorizedClient>,
    path: Option<PathBuf>,
    present: bool,
}

/// The header written above the entries, so a person opening the file knows what it is.
const FILE_HEADER: &str = "\
# ono authorized clients: one line per client key, strictly parsed (v0.4.1 section 9.2).
# `<sha256 fingerprint> observe=<true|false> [actions=<id>,<id>…] [label=<name>]`
# An action grant names one exact capability id; there is no wildcard and no risk class.
# A malformed line refuses the whole file: this store is never read as an empty one.
";

impl AuthorizedClients {
    /// A store that authorizes nobody and is kept nowhere.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// A store holding `entries`, for a caller that assembled them itself.
    #[must_use]
    pub fn of<I: IntoIterator<Item = AuthorizedClient>>(entries: I) -> Self {
        Self {
            entries: entries.into_iter().collect(),
            path: None,
            present: true,
        }
    }

    /// The store recorded in `path`.
    ///
    /// A file that is not there authorizes nobody, which is the same answer as an empty file and
    /// a different *condition*: [`is_present`](Self::is_present) tells them apart, and the
    /// refusal a client receives says which one it met.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::RemoteAuthorizationStoreInvalid`] when the file exists and cannot be read or
    /// does not parse. Never an empty store: §9.2 forbids reading a malformed store as one.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ErrorValue> {
        let path = path.as_ref().to_path_buf();
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Self {
                entries: parse(&text, &path)?,
                path: Some(path),
                present: true,
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self {
                entries: Vec::new(),
                path: Some(path),
                present: false,
            }),
            Err(error) => Err(ErrorValue::new(
                ErrorCode::RemoteAuthorizationStoreInvalid,
                format!(
                    "the authorization store at {} could not be read: {error}",
                    path.display()
                ),
            )
            .with_retryable(false)
            .with_metadata(
                "denied_because",
                Value::string("authorization_store_unreadable"),
            )
            .with_metadata("store_path", Value::string(&path.display().to_string()))
            .with_help(
                "a listening agent that cannot read its policy authorizes nobody and does not \
                 fall back to permissive access (v0.4.1 section 9.2)",
            )),
        }
    }

    /// Whether a file exists at the store's path.
    #[must_use]
    pub const fn is_present(&self) -> bool {
        self.present
    }

    /// Where the store is kept, when it is kept anywhere.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Every authorized client, in the order the file lists them.
    #[must_use]
    pub fn entries(&self) -> &[AuthorizedClient] {
        &self.entries
    }

    /// The entry for `fingerprint`, if the operator listed it.
    #[must_use]
    pub fn client(&self, fingerprint: Fingerprint) -> Option<&AuthorizedClient> {
        self.entries
            .iter()
            .find(|entry| entry.fingerprint == fingerprint)
    }

    /// The policy for one authenticated connection, or the refusal to send instead.
    ///
    /// This is the only way an [`AuthorizationContext`] is made from a store, so §2.2's order —
    /// proof, then trust, then policy, then negotiation — holds by construction: the fingerprint
    /// argument can only have come from a transport that verified it.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::RemoteUnauthorized`] when the client is not listed. The message says whether
    /// there is a store at all, because "not on the list" and "there is no list" are different
    /// things for the operator to fix.
    pub fn authorize(&self, fingerprint: Fingerprint) -> Result<AuthorizationContext, ErrorValue> {
        let Some(entry) = self.client(fingerprint) else {
            return Err(self.unlisted(fingerprint));
        };
        Ok(AuthorizationContext::of(entry))
    }

    /// The refusal an unlisted client receives.
    ///
    /// The two conditions §9.2 keeps apart are in the sentence — "is not authorized" against "and
    /// no client is" — and the store's *path* is deliberately not: it is a directory name on the
    /// agent's host, and §59.1 wants a refused client to learn as little about the machine as the
    /// refusal allows. The path is in the operator's own diagnostic and in the audit trail, which
    /// is where somebody who can fix it is reading.
    fn unlisted(&self, fingerprint: Fingerprint) -> ErrorValue {
        // "There is a list somebody is on": a file that exists and names a client. A store
        // emptied by `remove client-key` authorizes nobody, as a missing one does, and the
        // agent's startup line says so; the refusal says the same (ADR-1056, review COR-R3).
        let lists_somebody = self.present && !self.entries.is_empty();
        let condition = if lists_somebody {
            "is authenticated and is not authorized on this host"
        } else {
            "is authenticated and is not authorized on this host, where no client is authorized yet"
        };
        ErrorValue::new(
            ErrorCode::RemoteUnauthorized,
            format!("the client {fingerprint} {condition}"),
        )
        .with_retryable(false)
        .with_metadata("peer_fingerprint", Value::string(&fingerprint.to_string()))
        .with_metadata("store_present", Value::Bool(lists_somebody))
        .with_help(format!(
            "authentication proves which key connected, never that the operator wants it here \
             (v0.4.1 section 9.1). On the agent's host, `add client-key {fingerprint}` authorizes \
             this client to observe and nothing else."
        ))
    }
}

/// The refusal a connection meets when the transport authenticated nobody (§10.4, §2.2).
#[must_use]
pub fn unauthenticated_refusal() -> ErrorValue {
    ErrorValue::new(
        ErrorCode::RemoteUnauthenticated,
        "the client proved possession of no key, so there is no identity to authorize",
    )
    .with_retryable(false)
    .with_metadata("denied_because", Value::string("no_authenticated_identity"))
    .with_help(
        "authorization follows authentication and never replaces it (v0.4.1 section 2.2). A \
         direct link presents a peer identity on both ends.",
    )
}

/// Parses the store, refusing the whole file when any non-comment line is not an entry.
fn parse(text: &str, path: &Path) -> Result<Vec<AuthorizedClient>, ErrorValue> {
    let mut entries: Vec<AuthorizedClient> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let entry = parse_entry(line).map_err(|detail| malformed(path, index + 1, &detail))?;
        if entries
            .iter()
            .any(|existing| existing.fingerprint == entry.fingerprint)
        {
            return Err(malformed(
                path,
                index + 1,
                "this fingerprint is already listed above, and two grants for one key would \
                 leave which of them applies to the order of the file",
            ));
        }
        entries.push(entry);
    }
    Ok(entries)
}

fn parse_entry(line: &str) -> Result<AuthorizedClient, String> {
    let mut fields = line.split_whitespace();
    let fingerprint: Fingerprint = fields
        .next()
        .ok_or_else(|| "an entry begins with the client's fingerprint".to_owned())?
        .parse()
        .map_err(|error: ErrorValue| error.message().to_owned())?;

    let mut observe: Option<bool> = None;
    let mut actions: Option<BTreeSet<ActionGrant>> = None;
    let mut label: Option<String> = None;
    for field in fields {
        let Some((name, value)) = field.split_once('=') else {
            return Err(format!(
                "`{field}` is not a `name=value` field; an entry is `<fingerprint> observe=… \
                 [actions=…] [label=…]`"
            ));
        };
        let already = match name {
            "observe" => {
                let parsed = match value {
                    "true" => true,
                    "false" => false,
                    other => {
                        return Err(format!("`observe={other}` is neither `true` nor `false`"));
                    }
                };
                observe.replace(parsed).is_some()
            }
            "actions" => {
                let mut granted = BTreeSet::new();
                // An empty `actions=` is the empty allowlist written out, which a person editing
                // the file by hand will reach for; it grants nothing, exactly as omitting it does.
                for id in value.split(',').filter(|id| !id.is_empty()) {
                    let grant: ActionGrant = id
                        .parse()
                        .map_err(|error: ErrorValue| error.message().to_owned())?;
                    granted.insert(grant);
                }
                actions.replace(granted).is_some()
            }
            "label" => label.replace(value.to_owned()).is_some(),
            other => {
                return Err(format!(
                    "`{other}` is not a field of an authorization entry. The fields are \
                     `observe`, `actions` and `label`; an unknown one is refused rather than \
                     ignored, because a field this build does not understand may be the one that \
                     was meant to restrict something (v0.4.1 section 9.3)."
                ));
            }
        };
        if already {
            return Err(format!("`{name}` is given twice on one entry"));
        }
    }

    let Some(observe) = observe else {
        return Err(
            "an entry says `observe=true` or `observe=false`; leaving it out would make the \
             weakest grant depend on a default nobody wrote down"
                .to_owned(),
        );
    };
    Ok(AuthorizedClient {
        fingerprint,
        label,
        observe,
        actions: actions.unwrap_or_default(),
    })
}

fn malformed(path: &Path, line: usize, detail: &str) -> ErrorValue {
    ErrorValue::new(
        ErrorCode::RemoteAuthorizationStoreInvalid,
        format!(
            "{}: line {line} is not an authorization entry — {detail}",
            path.display()
        ),
    )
    .with_retryable(false)
    .with_metadata(
        "denied_because",
        Value::string("authorization_store_malformed"),
    )
    .with_metadata("store_path", Value::string(&path.display().to_string()))
    .with_metadata("store_line", Value::Int(i128::try_from(line).unwrap_or(-1)))
    .with_help(
        "the whole store is refused, and no client is authorized by the lines that did parse: a \
         store read past the line it could not understand is a store that silently grants \
         whatever the rest of the file happens to say (v0.4.1 section 9.2, section 59.5). Repair \
         the line, or remove the file to authorize nobody deliberately.",
    )
}

/// Renders the store as the file records it.
#[must_use]
pub fn render(entries: &[AuthorizedClient]) -> String {
    let mut text = String::from(FILE_HEADER);
    for entry in entries {
        text.push_str(&entry.fingerprint.to_string());
        text.push_str(if entry.observe {
            " observe=true"
        } else {
            " observe=false"
        });
        if !entry.actions.is_empty() {
            let ids: Vec<&str> = entry.actions.iter().map(ActionGrant::id).collect();
            text.push_str(&format!(" actions={}", ids.join(",")));
        }
        if let Some(label) = &entry.label {
            text.push_str(&format!(" label={label}"));
        }
        text.push('\n');
    }
    text
}

/// The policy one connection runs under, decided once and unable to change under it (§10.3).
///
/// There is no constructor that widens a grant, no `&mut self` method and no setter: a handler
/// that holds one of these can read it and nothing else. That is the whole of §10.3's "MUST NOT
/// re-read a mutable authorization file on each individual request", enforced by the type rather
/// than by everyone remembering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationContext {
    peer_fingerprint: Fingerprint,
    client_label: Option<String>,
    observe_allowed: bool,
    allowed_action_capabilities: BTreeSet<ActionGrant>,
    connection_id: String,
    connected_at: jiff::Timestamp,
}

/// Connection ids are unique within one agent process, which is the scope an audit trail
/// correlates over.
static CONNECTIONS: AtomicU64 = AtomicU64::new(1);

impl AuthorizationContext {
    /// The context for a connection by `entry`'s client.
    #[must_use]
    pub fn of(entry: &AuthorizedClient) -> Self {
        Self {
            peer_fingerprint: entry.fingerprint,
            client_label: entry.label.clone(),
            observe_allowed: entry.observe,
            allowed_action_capabilities: entry.actions.clone(),
            connection_id: format!("conn-{}", CONNECTIONS.fetch_add(1, Ordering::Relaxed)),
            connected_at: jiff::Timestamp::now(),
        }
    }

    /// The key the transport proved this peer holds.
    #[must_use]
    pub const fn peer_fingerprint(&self) -> Fingerprint {
        self.peer_fingerprint
    }

    /// What the operator called this client.
    #[must_use]
    pub fn client_label(&self) -> Option<&str> {
        self.client_label.as_deref()
    }

    /// Whether this connection may query and subscribe.
    #[must_use]
    pub const fn observe_allowed(&self) -> bool {
        self.observe_allowed
    }

    /// The exact capability ids this connection may act with.
    #[must_use]
    pub fn allowed_action_capabilities(&self) -> &BTreeSet<ActionGrant> {
        &self.allowed_action_capabilities
    }

    /// This connection's id, unique within the agent process.
    #[must_use]
    pub fn connection_id(&self) -> &str {
        &self.connection_id
    }

    /// When the context was built, which is when the peer was authenticated.
    #[must_use]
    pub const fn connected_at(&self) -> jiff::Timestamp {
        self.connected_at
    }

    /// Whether `capability` is one of the exact ids granted.
    ///
    /// An id nothing granted is denied, including one this build has never heard of: Appendix C
    /// ends with "for action authorization, an unknown capability ID is always denied".
    #[must_use]
    pub fn allows_action(&self, capability: &str) -> bool {
        self.allowed_action_capabilities
            .iter()
            .any(|grant| grant.id() == capability)
    }
}

/// The read capabilities observe does not cover: their answers are what the agent's account
/// holds — the bytes of its files, the values of its environment — rather than what the machine
/// is, so a client reads them only with the exact capability id in its allowlist (#318,
/// ADR-1416).
///
/// `docs/contracts/capabilities.yaml` marks the same ids `remote_grant: explicit`, and a test
/// holds the two lists to each other.
pub const EXPLICIT_READ_CAPABILITIES: [&str; 2] = ["env.read", "file.read"];

/// The capability a request for `target` asked in `verb` needs beyond observe, where it needs one.
///
/// Decided from the request's target and verb, never from a capability the peer names (§65.2).
/// `read file` and `tail file` return what a file holds, and both need `file.read` — so do
/// `read dir` and `tail dir`, which the same provider answers with content too — `tail`'s
/// command contract names `file.watch` for its follow, but what it delivers is content. Every
/// request about `env` needs `env.read`, whatever its verb: the provider answers every verb with
/// the values.
///
/// ```
/// use ono_protocol::explicit_read_capability;
///
/// assert_eq!(explicit_read_capability("file", "read"), Some("file.read"));
/// assert_eq!(explicit_read_capability("dir", "read"), Some("file.read"));
/// assert_eq!(explicit_read_capability("file", "get"), None);
/// assert_eq!(explicit_read_capability("env", ""), Some("env.read"));
/// ```
#[must_use]
pub fn explicit_read_capability(target: &str, verb: &str) -> Option<&'static str> {
    match (target, verb) {
        // The Linux file provider answers `file` and `dir`, and reads content on the verb alone,
        // so a `read` or `tail` of either is a read of content.
        ("file" | "dir", "read" | "tail") => Some("file.read"),
        ("env", _) => Some("env.read"),
        _ => None,
    }
}

/// What a connection is allowed to do, as every dispatch path asks it.
///
/// Two variants, because there are two ways a peer can be admitted and only one of them is a
/// policy this process resolved. Keeping "the carrier decided" as its own word means an
/// [`AuthorizationContext`] never has to be able to say "everything", and a wildcard therefore
/// has nowhere to live (§9.5).
#[derive(Debug, Clone)]
pub enum PeerAuthorization {
    /// Whatever authenticated the byte stream also decided who may use it: the stdio agent of
    /// §4.3, reached through `ssh <host> ono --agent`, where OpenSSH already decided who may run
    /// the command and there is no peer key for a policy to name.
    CarriedByTransport,
    /// The listening agent's own `authorized_clients` policy for this connection (§9.2, §10.3).
    Policy(Arc<AuthorizationContext>),
}

impl PeerAuthorization {
    /// The context, where a policy decided; `None` where the carrier did.
    #[must_use]
    pub fn context(&self) -> Option<&AuthorizationContext> {
        match self {
            Self::CarriedByTransport => None,
            Self::Policy(context) => Some(context),
        }
    }

    /// Whether a query or a subscription is permitted.
    #[must_use]
    pub fn allows_observe(&self) -> bool {
        match self {
            Self::CarriedByTransport => true,
            Self::Policy(context) => context.observe_allowed(),
        }
    }

    /// Whether an action needing `capability` is permitted.
    #[must_use]
    pub fn allows_action(&self, capability: &str) -> bool {
        match self {
            Self::CarriedByTransport => true,
            Self::Policy(context) => context.allows_action(capability),
        }
    }

    /// Refuses a read or a subscription this connection may not make.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::RemoteCapabilityDenied`] when observe access is off, saying so in the
    /// metadata: §10.4 requires the denial to distinguish "observe is off" from "the action
    /// capability is absent", because they are fixed by different commands.
    pub fn require_observe(&self, what: &str) -> Result<(), ErrorValue> {
        if self.allows_observe() {
            return Ok(());
        }
        Err(self
            .denial(|who| {
                format!(
                    "{who} is authenticated but not authorized to observe, so `{what}` is refused"
                )
            })
            .with_metadata("denied_because", Value::string("observe_not_allowed"))
            .with_help(
                "on the agent's host, `set client-key <fingerprint> --observe true` grants query \
                 and subscription access (v0.4.1 section 9.7)",
            ))
    }

    /// Refuses a query or a subscription for `target` asked in `verb` that this connection may
    /// not make.
    ///
    /// Observe first, because it is what lets a client ask anything at all (§9.4); then, for a
    /// request that returns file content or environment values, the exact capability id
    /// [`explicit_read_capability`] names — observe does not include it (#318, ADR-1416).
    ///
    /// # Errors
    ///
    /// [`ErrorCode::RemoteCapabilityDenied`]: `denied_because` is `observe_not_allowed` when
    /// observe is off, and `read_not_granted`, with the `requested_capability`, when the read
    /// needs a grant the client does not hold.
    pub fn require_read(&self, target: &str, verb: &str, what: &str) -> Result<(), ErrorValue> {
        self.require_observe(what)?;
        let Some(capability) = explicit_read_capability(target, verb) else {
            return Ok(());
        };
        if self.allows_action(capability) {
            return Ok(());
        }
        Err(self
            .denial(|who| {
                format!(
                    "{who} is authenticated but not authorized for `{capability}`, so `{what}` \
                     is refused: observing a machine does not include the content of its files or \
                     the values of its environment"
                )
            })
            .with_metadata("requested_capability", Value::string(capability))
            .with_metadata("denied_because", Value::string("read_not_granted"))
            .with_help(format!(
                "on the agent's host, `set client-key <fingerprint> --allow {capability}` grants \
                 this read (ADR-1416). `--allow` replaces the allowlist, so name every capability \
                 the client keeps."
            )))
    }

    /// Refuses an action this connection may not perform.
    ///
    /// `capability` is `None` when the serving side cannot resolve which capability the request
    /// needs, and that is a denial too: Appendix C denies an unknown capability id always, so a
    /// request the agent cannot classify is a request it does not run.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::RemoteCapabilityDenied`] when the exact id was not granted.
    pub fn require_action(&self, capability: Option<&str>, what: &str) -> Result<(), ErrorValue> {
        let Some(capability) = capability else {
            return Err(self
                .denial(|who| {
                    format!(
                        "{who} is authenticated, and `{what}` needs a capability this agent \
                         cannot name; an unnamed capability is never granted"
                    )
                })
                .with_metadata("denied_because", Value::string("capability_unknown"))
                .with_help(
                    "Appendix C: an unknown capability id is always denied. The agent grants \
                     exactly the ids it can resolve to a command contract.",
                ));
        };
        if self.allows_action(capability) {
            return Ok(());
        }
        Err(self
            .denial(|who| {
                format!(
                    "{who} is authenticated but not authorized for `{capability}`, so `{what}` \
                     is refused"
                )
            })
            .with_metadata("requested_capability", Value::string(capability))
            .with_metadata("denied_because", Value::string("action_not_granted"))
            .with_help(format!(
                "grants name exact capability ids (v0.4.1 section 9.5). On the agent's host, \
                 `set client-key <fingerprint> --allow {capability}` grants this one and leaves \
                 every other action refused."
            )))
    }

    /// Refuses a mutation the caller admits it attempted from a historical session.
    ///
    /// v0.5 §4.7 makes past context read-only, and §30.6 requires remote temporal access to
    /// respect the same link authorization model as remote provider access. The caller declares
    /// the coordinate because only the caller knows it, and the agent decides on it because the
    /// machine being changed is the agent's. A caller in the present passes through untouched:
    /// `None` is what every build before v0.5 meant and still means.
    ///
    /// The refusal joins the existing `denied_because` discriminators with a value of its own,
    /// so a script that already matches on that field learns which of the three boundaries said
    /// no — observe, capability, or time.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::TemporalReadOnly`] when `attempted_from` names an instant.
    pub fn require_present(
        &self,
        what: &str,
        attempted_from: Option<jiff::Timestamp>,
    ) -> Result<(), ErrorValue> {
        let Some(at) = attempted_from else {
            return Ok(());
        };
        Err(self
            .refusal(ErrorCode::TemporalReadOnly, |who| {
                format!(
                    "{who} asked for `{what}` while standing at {at} in the past, and a \
                     historical session cannot change anything"
                )
            })
            .with_metadata("denied_because", Value::string("historical_context"))
            .with_metadata("attempted_from", Value::string(&at.to_string()))
            .with_help(
                "return to the present with `now` and ask again; v0.5 section 4.7 makes past \
                 context read-only, and section 30.6 has the agent enforce it too",
            ))
    }

    /// A capability denial whose sentence names the peer that was refused.
    ///
    /// `message` is handed the subject to write the sentence about, because §54.1's example is
    /// *"remote client sha256:… is authenticated but not authorized for service.restart"* and
    /// §54.2 requires that explanation in the ordinary structured error. The fingerprint is in the
    /// metadata as well (ADR-0473), but nothing on the default rendering path prints metadata, so
    /// a refusal that carried the boundary only there would be a refusal a user cannot read.
    ///
    /// §53.3 permits it in full: a public key fingerprint is public identity material, and it is
    /// the exact string the operator types into `add client-key` to fix the refusal.
    fn denial(&self, message: impl FnOnce(&str) -> String) -> ErrorValue {
        self.refusal(ErrorCode::RemoteCapabilityDenied, message)
    }

    /// A refusal of `code` whose sentence names the peer that was refused.
    ///
    /// The capability denial of §54.1 and the historical refusal of §4.7 are different codes
    /// with the same obligation: the sentence has to name the boundary that decided, because
    /// nothing on the default rendering path prints metadata.
    fn refusal(&self, code: ErrorCode, message: impl FnOnce(&str) -> String) -> ErrorValue {
        let subject = match self.context() {
            None => "this client".to_owned(),
            Some(context) => format!("remote client {}", context.peer_fingerprint()),
        };
        let error = ErrorValue::new(code, message(&subject)).with_retryable(false);
        match self.context() {
            None => error,
            Some(context) => error
                .with_metadata(
                    "peer_fingerprint",
                    Value::string(&context.peer_fingerprint().to_string()),
                )
                .with_metadata("connection_id", Value::string(context.connection_id())),
        }
    }
}

/// Changes the store at `path` as `change` says, starting from the file as it is now.
///
/// The read, the change and the write happen under one lock (ADR-1041), so two updates — from
/// two shells, or a shell and an agent's operator — never start from the same store and undo each
/// other: a client one of them revoked is not quietly authorized again by the other. `change`
/// receives the entries the file holds and answers a value and whether it changed anything; the
/// file is rewritten only when it did.
///
/// # Errors
///
/// [`ErrorCode::RemoteAuthorizationStoreInvalid`] when the store exists and cannot be read or does
/// not parse — never an empty store; whatever `change` refuses with; [`ErrorCode::TypeMismatch`]
/// when an entry it added or altered carries a label that cannot be stored as one field (#332);
/// and `io.permission_denied` when the store cannot be written. The store is unchanged whenever
/// this returns an error.
pub fn update_store<T>(
    path: &Path,
    change: impl FnOnce(&mut Vec<AuthorizedClient>) -> Result<(T, bool), ErrorValue>,
) -> Result<T, ErrorValue> {
    let locked =
        crate::store_file::lock(path).map_err(|(at, error)| store_io_error(&at, &error))?;
    let mut entries = AuthorizedClients::open(path)?.entries;
    let before = entries.clone();
    let (answer, changed) = change(&mut entries)?;
    if changed {
        // Only a label this update wrote is held to the one-field rule (ADR-1441): an entry an
        // earlier release stored keeps its label through a grant (`set client-key --allow`),
        // so the store can still be updated and repaired through the commands that update it.
        for entry in entries.iter().filter(|entry| !before.contains(entry)) {
            let Some(label) = entry.label() else {
                continue;
            };
            let kept = before.iter().any(|earlier| {
                earlier.fingerprint() == entry.fingerprint() && earlier.label() == Some(label)
            });
            if !kept {
                crate::store_file::one_field("label", label)?;
            }
        }
        crate::store_file::replace(&locked, path, render(&entries).as_bytes())
            .map_err(|(at, error)| store_io_error(&at, &error))?;
    }
    Ok(answer)
}

fn store_io_error(path: &Path, error: &std::io::Error) -> ErrorValue {
    let code = match error.kind() {
        // Another process holds the update lock past its bound (ADR-1041, review SEC-A).
        std::io::ErrorKind::WouldBlock => ErrorCode::IoBusy,
        std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
        _ => ErrorCode::IoPermissionDenied,
    };
    // A held lock is the directory's, and is reported as the directory it is (review R2R-12).
    let message = if code == ErrorCode::IoBusy {
        format!(
            "the authorization store in the directory {} could not be written: {error}",
            path.display()
        )
    } else {
        format!(
            "the authorization store at {} could not be written: {error}",
            path.display()
        )
    };
    ErrorValue::new(code, message).with_help(
        "the previous store is untouched: an update writes a temporary beside it and renames it \
         into place, so a failure never leaves half a policy (v0.4.1 section 9.8)",
    )
}

/// The remediation a refused client is owed, for a refusal that arrived as a bare code and
/// message on the wire (§10.4, §54.1, §54.2).
///
/// A `Reject` carries a code and a sentence, because those are the two things a refusal has to be
/// able to say before a link exists. The guidance is not secret and is the same for everyone who
/// meets the code, so the receiving side supplies it rather than the wire carrying it — which
/// also keeps §59.1's rule that a refusal disclose nothing about the machine that sent it.
#[must_use]
pub fn refusal_guidance(code: ErrorCode) -> Option<&'static str> {
    match code {
        ErrorCode::RemoteUnauthenticated => Some(
            "authorization follows authentication and never replaces it (v0.4.1 section 2.2). A \
             direct link presents a peer identity on both ends; `ono --print-peer-key` prints \
             this shell's.",
        ),
        ErrorCode::RemoteUnauthorized => Some(
            "holding a private key proves who you are, never that the operator wants you here \
             (v0.4.1 section 9.1). `ono --print-peer-key` prints the fingerprint to send them; on \
             the agent's host, `add client-key <fingerprint>` authorizes it to observe.",
        ),
        ErrorCode::RemoteCapabilityDenied => Some(
            "grants name exact capability ids (v0.4.1 section 9.5). On the agent's host, `set \
             client-key <fingerprint> --allow <capability>` grants exactly the one named and \
             leaves every other action refused.",
        ),
        ErrorCode::RemoteConnectionLimit => Some(
            "a listening agent bounds concurrent connections globally and per client key \
             (v0.4.1 section 12.1, section 12.3). Nothing about this client was refused: wait \
             for a session to end, or raise `limits.remote_connections` / \
             `limits.remote_connections_per_client` on the agent's host.",
        ),
        ErrorCode::RemoteHandshakeTimeout => Some(
            "TLS and Ono negotiation together have a deadline on the agent's side (v0.4.1 \
             section 12.2), configured with `limits.remote_handshake_timeout_ms` on its host. A \
             link dropped this way is worth trying again.",
        ),
        _ => None,
    }
}
