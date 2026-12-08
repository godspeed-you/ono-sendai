//! `install plugin` as one transaction (K11P §12, §13, §20, §21; ADR-0602): resolve, verify,
//! plan, consent, stage, place, enable, decide, register, report ready — with every step before
//! the rename writing nothing outside the staging directory, and every step after it undone
//! when a later one fails.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ono_core::ErrorCode;
use ono_kuang_protocol::{
    DeltaEntry, PermissionDescriptor, PermissionPhase, PermissionRisk, PermissionSet, PluginRef,
    RECOMMENDED, RuntimeKind, delta,
};
use ono_value::{ErrorValue, Value};

use crate::eval::{Eval, Flow};
use crate::kuang_acquire::Preference;
use crate::kuang_catalog::{Located, candidates_of};
use crate::kuang_host::{
    Host, Installed, Management, Resolved, action, action_result, capability_requests,
    declared_contributions, integrity_of, isolation_statement, map, network_of, signature_of,
};
use crate::kuang_permissions::{
    apply_profile, describe_descriptor, profile_title, publisher_identity, read_answer,
};
use crate::kuang_trust::Trust;
use crate::plugins::Produced;
use crate::report::one_line;
use crate::session::Session;

/// What `install plugin` was told besides the reference.
#[derive(Debug, Default, Clone)]
pub struct InstallOptions {
    /// `--access <profile>`; `recommended` when absent.
    pub access: Option<String>,
    /// `--confirm`.
    pub confirm: bool,
    /// `--source system|catalog|local` (K11A §10.4); absent, the installed package's own
    /// lineage, then a system package, a local copy, the network.
    pub source: Option<String>,
}

/// The permission half of an install plan (K11P §12.1, §29.1).
#[derive(Debug, Clone)]
struct PermissionPlan {
    set: PermissionSet,
    profile: Option<ono_kuang_protocol::AccessProfile>,
    /// Decided `allow` by the profile, at install.
    granted: Vec<PermissionDescriptor>,
    /// Included without a question.
    automatic: Vec<PermissionDescriptor>,
    /// Asked at first concrete need.
    jit: Vec<PermissionDescriptor>,
    /// Left undecided: mutation among them.
    explicit: Vec<PermissionDescriptor>,
    /// For an upgrade, what the new version needs beyond what was consented to.
    delta: Option<Vec<DeltaEntry>>,
}

impl PermissionPlan {
    fn build(
        package: &Installed,
        profile_name: &str,
        previous: Option<&Installed>,
    ) -> Result<Self, ErrorValue> {
        let set = package.manifest.permission_set();
        let profile = if set.descriptors.is_empty() {
            None
        } else {
            Some(set.profile(profile_name).cloned().ok_or_else(|| {
                ErrorValue::new(
                    ErrorCode::KuangPermissionInvalidProfile,
                    format!(
                        "`{}` offers no access profile named `{profile_name}`",
                        package.manifest.package.name
                    ),
                )
                .with_help(format!(
                    "it offers {}",
                    set.profiles
                        .iter()
                        .map(|profile| format!("`{}`", profile.name))
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            })?)
        };
        let selected: Vec<String> = profile
            .as_ref()
            .map(|profile| profile.permissions.clone())
            .unwrap_or_default();
        let mut granted = Vec::new();
        let mut automatic = Vec::new();
        let mut jit = Vec::new();
        let mut explicit = Vec::new();
        for descriptor in &set.descriptors {
            if descriptor.is_automatic() {
                automatic.push(descriptor.clone());
            } else if selected.contains(&descriptor.id) && descriptor.decided_at_use_only() {
                // Selected, and decided for the exact value at its first use: the install
                // grants nothing for it, so it is listed as asked, not as granted (ADR-1483 §6).
                jit.push(descriptor.clone());
            } else if selected.contains(&descriptor.id) {
                granted.push(descriptor.clone());
            } else if descriptor.phase == PermissionPhase::Jit {
                jit.push(descriptor.clone());
            } else {
                explicit.push(descriptor.clone());
            }
        }
        let delta =
            previous.map(|previous| delta(&previous.manifest.permission_set(), &set, profile_name));
        Ok(Self {
            set,
            profile,
            granted,
            automatic,
            jit,
            explicit,
            delta,
        })
    }

    /// Whether the selected profile widens beyond safe defaults (an `operate` profile).
    fn widens(&self) -> bool {
        self.granted
            .iter()
            .any(|descriptor| !descriptor.is_safe_default())
    }

    /// Whether the selected profile carries a destructive permission (K11P §7.5).
    fn destructive(&self) -> bool {
        self.granted
            .iter()
            .any(|descriptor| descriptor.risk == PermissionRisk::Destructive)
    }
}

/// Runs `install plugin <reference> [--access <profile>] [--confirm]` (ADR-0602).
///
/// # Errors
///
/// The structured refusal of whichever step stopped: resolution, verification, an unconfirmed
/// plan, a plan this context may not accept, or the transaction's own failure.
pub fn install(session: &mut Session, reference: &str, options: &InstallOptions) -> Eval<Produced> {
    let started = std::time::Instant::now();
    session.publish_host();
    let parsed = PluginRef::parse(reference);

    // 0. Which sources may answer (K11A §10.3, §10.4, §14.2, §27): what `--source` named; else
    //    the lineage an installed package was acquired through, so a system package that
    //    appears later never silently replaces a catalog install and vice versa; else the
    //    default order. A root ordinary users can write to is set aside, and said.
    let mut preference = Preference::parse(options.source.as_deref()).map_err(Flow::Failed)?;
    if preference == Preference::Default && !parsed.is_explicit() {
        let lineage = session.with_kuang(|host| {
            host.resolve_installed(reference)
                .ok()
                .and_then(|package| host.management(&package.manifest.package.id).origin)
                .and_then(|origin| origin.source_kind())
        });
        if let Some(kind) = lineage {
            preference = Preference::Lineage(kind);
        }
    }
    for warning in
        session.with_kuang(|host| crate::kuang_catalog::rejected_roots(&host.system_scan()))
    {
        crate::report::say!("warning: {} {}", warning.code(), warning.message());
    }

    // 1. Resolve. An ambiguity is a picker interactively and a structured refusal otherwise
    //    (K11P §10.3).
    let located = match session.with_kuang(|host| host.locate_for_install(&parsed, preference)) {
        Ok(located) => located,
        Err(error)
            if error.code() == ErrorCode::PluginReferenceAmbiguous && session.is_interactive() =>
        {
            let candidates = candidates_of(&error);
            let Some(chosen) = pick(reference, &candidates) else {
                return Err(Flow::Failed(error));
            };
            session
                .with_kuang(|host| host.locate_for_install(&PluginRef::parse(&chosen), preference))
                .map_err(Flow::Failed)?
        }
        Err(error) => return Err(Flow::Failed(error)),
    };

    // 2. Verify. A blocking answer refuses before any plan is shown and never offers to
    //    continue (lifecycle.v1, ADR-0015 rule 4, Gate T).
    let resolved = Resolved {
        source: located.source.clone(),
        package: Ok(located.package.clone()),
    };
    let verification = session
        .with_kuang(|host| host.verify(&resolved))
        .map_err(Flow::Failed)?;
    if let Some(failure) = verification.blocking.into_iter().next() {
        return Err(Flow::Failed(failure));
    }
    let package = located.package.clone();
    let id = package.manifest.package.id.clone();
    let name = package.manifest.package.name.clone();
    let version = package.manifest.package.version.clone();

    // 3. What is already there: the same version refuses, another is an upgrade, and an
    //    upgrade keeps its lineage (K11P §21.1, §34.4).
    let (destination, previous, previous_management) = session
        .with_kuang(|host| {
            host.install_destination(&package).map(|destination| {
                let previous = host.installed_package(&id);
                let management = previous.as_ref().map(|_| host.management(&id));
                (destination, previous, management)
            })
        })
        .map_err(Flow::Failed)?;
    if previous
        .as_ref()
        .is_some_and(|previous| previous.manifest.package.version == version)
    {
        return Err(Flow::Failed(
            ErrorValue::new(
                ErrorCode::IoAlreadyExists,
                format!("`{id}` {version} is already installed"),
            )
            .with_help(
                "`remove plugin` it first; a package version is never silently replaced \
                 (spec §31.35)",
            ),
        ));
    }
    let new_key = publisher_identity(&package);
    if let Some(management) = &previous_management
        && let Some(old_key) = management.publisher_key.as_deref()
        && old_key != "unsigned"
        && new_key != "unsigned"
        && old_key != new_key
    {
        return Err(Flow::Failed(
            ErrorValue::new(
                ErrorCode::KuangPublisherUntrusted,
                format!(
                    "`{id}` is installed signed by {old_key}, and this package is signed by \
                     {new_key}; a package signed by an unrelated key is not an update"
                ),
            )
            .with_help(
                "a key rotation is a deliberate trust decision: enrol the new key, then \
                 `remove plugin` and install again, which asks for permission anew (K11P §34.4)",
            ),
        ));
    }

    // 4. The permission plan (K11P §12.1).
    let profile_name = options
        .access
        .clone()
        .or_else(|| {
            previous_management
                .as_ref()
                .and_then(|management| management.profile.clone())
        })
        .unwrap_or_else(|| RECOMMENDED.to_owned());
    let plan =
        PermissionPlan::build(&package, &profile_name, previous.as_ref()).map_err(Flow::Failed)?;
    let trust = trust_words(&package, session);
    let plan_value = plan_value(&package, &located, &destination, &plan, &trust, options);
    let unattended = unattended(&package, &located, &plan, &trust, options);

    // 5. Consent (K11P §13, §20; ADR-0602 §4).
    if session.is_interactive() {
        if !prompt(
            &package,
            &located,
            &plan,
            &trust,
            &plan_value,
            previous.is_some(),
        )? {
            return Err(Flow::Failed(ErrorValue::new(
                ErrorCode::SafetyConfirmationRequired,
                format!("installing `{name}` was not confirmed"),
            )));
        }
    } else if !options.confirm {
        // An update names what it asks for beyond what is held, so a script's refusal reads
        // the same delta a person would be shown (K11P §21.2, §34.5).
        let delta = plan
            .delta
            .as_ref()
            .filter(|entries| !entries.is_empty())
            .map(|entries| {
                format!(
                    "; {} {version} requests additional access: {}",
                    capitalise(&name),
                    entries
                        .iter()
                        .map(|entry| entry.detail.clone())
                        .collect::<Vec<_>>()
                        .join("; ")
                )
            })
            .unwrap_or_default();
        return Err(Flow::Failed(
            ErrorValue::new(
                ErrorCode::SafetyConfirmationRequired,
                format!(
                    "installing `{id}` {version} from {} needs the install plan confirmed{delta}",
                    located.source
                ),
            )
            .with_help(
                "nothing was written. Write `--confirm` to accept the plan non-interactively \
                 (spec §17.4, §31.9); `--access <profile>` selects the access it confirms",
            )
            .with_metadata("plan", plan_value.clone()),
        ));
    } else if let Err(reason) = unattended {
        return Err(Flow::Failed(
            reason.with_metadata("plan", plan_value.clone()),
        ));
    } else if trust.signature == "absent"
        && package
            .manifest
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.kind == RuntimeKind::NativeProcess)
    {
        // K11P §13.4: local development semantics, said rather than silent.
        crate::report::say!(
            "warning: `{name}` is an unsigned native plugin; it runs as your user account and \
             this execution tier is not complete filesystem or network isolation (K11P §27.1)"
        );
    } else if trust.signature == "valid"
        && !matches!(trust.standing, Trust::SystemTrusted | Trust::UserTrusted)
        && located.origin.source_kind() == Some(ono_kuang_protocol::SourceKind::SystemPackage)
    {
        // K11A §11.1: a system package is provenance, not publisher trust, and the difference is
        // said at the one moment it is decided.
        crate::report::say!(
            "warning: `{name}` is signed by a key no trust store enrols ({}); it came from a \
             system package, which is provenance and not publisher trust (K11A §11.1) — enrol \
             the key in `<config>/kuang/trust.yaml` to make it trusted",
            trust.key
        );
    }

    // 6. The transaction (K11P §12.4, Gate U).
    let interactive = session.is_interactive();
    // The compile step runs as a command of this session, with its environment (ADR-0917).
    let environment = session.env().clone();
    let outcome = session.with_kuang(|host| {
        let action = action("install", &id, &version);
        match transact(
            host,
            &package,
            &located,
            &destination,
            previous.as_ref(),
            &plan,
            &profile_name,
            &environment,
        ) {
            Ok(()) => ono_provider_api::ActionOutcome::succeeded(&action, true),
            Err(error) => {
                host.record_host_event(&id, "plugin.install", "plugin.install", false);
                ono_provider_api::ActionOutcome::failed(&action, error)
            }
        }
    });
    let failed = !outcome.is_success();
    let failure = if failed {
        outcome.error().cloned()
    } else {
        None
    };
    if !failed {
        // 7. The contributions are placeholders now, so `install plugin x; get x-thing` is one
        //    session (ADR-0602 §2), and the package is ready without a `load` (Gate C).
        crate::plugin_registry::refresh();
        if interactive {
            match previous {
                Some(previous) => {
                    crate::report::say!(
                        "Updated {name} {} -> {version}",
                        previous.manifest.package.version
                    );
                    if plan.delta.as_ref().is_some_and(Vec::is_empty) {
                        crate::report::say!("Permissions unchanged.");
                    }
                }
                None => crate::report::say!("Installed {name} {version}"),
            }
            crate::report::say!("Ready to use.");
        }
    }
    let mut result = action_result(outcome, "ono.plugin.install", started);
    if !failed && let Value::Record(record) = &mut result {
        let _ = record;
    }
    Ok(Produced {
        values: vec![result],
        failure,
    })
}

/// The interactive picker of K11P §10.3: numbered candidates, one chosen by number, none by
/// order.
fn pick(reference: &str, candidates: &[crate::kuang_catalog::Candidate]) -> Option<String> {
    crate::report::say!("`{reference}` names {} packages:", candidates.len());
    for (index, candidate) in candidates.iter().enumerate() {
        crate::report::say!(
            "  [{}] {} — {} ({})",
            index + 1,
            candidate.id,
            candidate.description,
            candidate.selector
        );
    }
    let answer = read_answer("Which one? [number, or nothing to stop] ")?;
    let index: usize = answer.trim().parse().ok()?;
    candidates
        .get(index.checked_sub(1)?)
        .map(|candidate| candidate.selector.clone())
}

/// The four separate trust answers, as words (spec §31.36, K11P §18.1).
struct TrustWords {
    signature: String,
    publisher: String,
    key: String,
    standing: Trust,
}

fn trust_words(package: &Installed, session: &Session) -> TrustWords {
    let signature = signature_of(package);
    let standing =
        session.with_kuang(|host| crate::kuang_host::standing_of(&signature, host.trust()));
    // What a person is shown as *who signed*: a key where a key signed, and the identity a
    // certificate carried where nobody kept one (ADR-0609 §2 step 5).
    let key = match (&signature.document, &signature.identity) {
        _ if signature.failure.is_some() => "unsigned".to_owned(),
        (Some(document), _) => document.key().to_string(),
        (None, Some(identity)) => identity.subject.clone(),
        (None, None) => "unsigned".to_owned(),
    };
    TrustWords {
        signature: signature.state.to_owned(),
        publisher: package.manifest.package.publisher.clone(),
        key,
        standing,
    }
}

fn standing_word(standing: Trust) -> &'static str {
    match standing {
        Trust::SystemTrusted => "system-trusted",
        Trust::UserTrusted => "user-trusted",
        Trust::Untrusted => "untrusted",
        Trust::Unknown => "unknown",
    }
}

/// Whether `--confirm` may accept this plan without a person, and why not (ADR-0602 §4).
fn unattended(
    package: &Installed,
    located: &Located,
    plan: &PermissionPlan,
    trust: &TrustWords,
    options: &InstallOptions,
) -> Result<(), ErrorValue> {
    let name = &package.manifest.package.name;
    if plan.destructive() {
        return Err(ErrorValue::new(
            ErrorCode::KuangPermissionEscalationRequiresConfirmation,
            format!(
                "`{name}`'s `{}` profile carries a destructive permission, which is never \
                 enabled without a person (K11P §7.5)",
                plan.profile
                    .as_ref()
                    .map_or(RECOMMENDED, |profile| profile.name.as_str())
            ),
        )
        .with_help("install interactively, or with `--access recommended`"));
    }
    if plan.widens() && options.access.is_none() {
        return Err(ErrorValue::new(
            ErrorCode::KuangPermissionEscalationRequiresConfirmation,
            format!("`{name}`'s recorded profile widens authority beyond the recommended access"),
        )
        .with_help("name the profile deliberately with `--access <profile>` (K11P §20.2)"));
    }
    if let Some(entries) = &plan.delta
        && !entries.is_empty()
        && entries.iter().any(|entry| {
            plan.set
                .descriptor(&entry.permission)
                .is_some_and(|descriptor| !descriptor.is_safe_default())
        })
    {
        return Err(ErrorValue::new(
            ErrorCode::KuangPermissionEscalationRequiresConfirmation,
            format!("the update of `{name}` widens authority beyond safe defaults"),
        )
        .with_help("install interactively, or name the profile with `--access` (K11P §21.3)"));
    }
    let native = package
        .manifest
        .runtime
        .as_ref()
        .is_some_and(|runtime| runtime.kind == RuntimeKind::NativeProcess);
    // A signed native package whose key no store enrols is the first-trust decision of K11P
    // §13.3, and a flag does not make it. An unsigned package has no publisher identity to
    // enrol: it installs under the local-development semantics of §13.4, with the warning.
    // A payload a system package supplied is the operator's own provenance (K11A §2.5, §13):
    // it installs unattended like a local package, with its trust stated as what it is —
    // unknown until the key is enrolled — and never as more (§11.1).
    let from_system =
        located.origin.source_kind() == Some(ono_kuang_protocol::SourceKind::SystemPackage);
    if native
        && located.catalog.is_some()
        && !from_system
        && trust.signature == "valid"
        && !matches!(trust.standing, Trust::SystemTrusted | Trust::UserTrusted)
    {
        return Err(ErrorValue::new(
            ErrorCode::SafetyConfirmationRequired,
            format!(
                "`{name}` is a native plugin from a catalog and no trust store enrols its \
                 publisher key ({}); an unattended native install needs that policy",
                trust.key
            ),
        )
        .with_help(
            "enrol the key in `<config>/kuang/trust.yaml` or `/etc/ono/kuang/trust.yaml`, \
             or install interactively (K11P §13.3, ADR-0312)",
        ));
    }
    Ok(())
}

/// The compact prompt of K11P §13.2, with `details` one step away (K11P §5.3).
fn prompt(
    package: &Installed,
    located: &Located,
    plan: &PermissionPlan,
    trust: &TrustWords,
    plan_value: &Value,
    upgrade: bool,
) -> Eval<bool> {
    let manifest = &package.manifest;
    let native = manifest
        .runtime
        .as_ref()
        .is_some_and(|runtime| runtime.kind == RuntimeKind::NativeProcess);
    // A signed native package no trust store enrols is the first-trust decision of K11P §13.3;
    // an unsigned one installs under the local-development semantics of §13.4, warned but with
    // the ordinary default (ADR-0602 §4).
    let unknown_native = native
        && trust.signature == "valid"
        && !matches!(trust.standing, Trust::SystemTrusted | Trust::UserTrusted);
    loop {
        ono_core::diagnostic!();
        crate::report::say!(
            "{} {}",
            one_line(&capitalise(&manifest.package.name)),
            manifest.package.version
        );
        crate::report::say!("Publisher: {}", one_line(&trust.publisher));
        crate::report::say!("Signature: {}", trust.signature);
        crate::report::say!(
            "Publisher trust: {}",
            match trust.standing {
                Trust::SystemTrusted => "system-trusted",
                Trust::UserTrusted => "user-trusted",
                Trust::Untrusted => "untrusted",
                Trust::Unknown if trust.signature == "absent" => "unknown (unsigned local package)",
                Trust::Unknown => "unknown",
            }
        );
        crate::report::say!(
            "Runtime: {}",
            match manifest.runtime.as_ref().map(|runtime| runtime.kind) {
                Some(RuntimeKind::NativeProcess) => "native process",
                Some(RuntimeKind::WasmComponent) => "isolated component",
                Some(RuntimeKind::RemoteService) => "remote service",
                _ => "declarative",
            }
        );
        if let Some((catalog, verification)) = &located.catalog {
            crate::report::say!("Catalog: {} ({})", one_line(catalog), verification.id());
        }
        // Where the payload came from, as a fact beside the trust facts and never in place of
        // the permission plan (K11A §11.1, §12).
        crate::report::say!(
            "Source: {}{}",
            located
                .origin
                .source_kind()
                .map_or("unknown", ono_kuang_protocol::SourceKind::human),
            located
                .origin
                .system_package
                .as_deref()
                .map_or_else(String::new, |package| format!(" ({})", one_line(package)))
        );
        if native {
            // Gate M: the isolation statement of K11P §18.2, on every native install.
            crate::report::say_static("  ", isolation_statement(manifest));
        }
        if unknown_native {
            ono_core::diagnostic!();
            crate::report::say!("Runtime warning");
            crate::report::say_static("", "This is a native plugin. It runs as your user account.");
            crate::report::say_static(
                "",
                "Ono can mediate brokered capabilities, but this execution tier does not prevent",
            );
            crate::report::say_static(
                "",
                "direct filesystem or network access available to your user.",
            );
            crate::report::say!("No trust store enrols its publisher key ({}).", trust.key);
        } else if native && trust.signature == "absent" {
            ono_core::diagnostic!();
            crate::report::say_static(
                "",
                "Warning: this package is unsigned; it installs with local-development semantics \
                 (K11P §13.4).",
            );
        }
        if let Some(entries) = plan.delta.as_ref().filter(|entries| !entries.is_empty()) {
            ono_core::diagnostic!();
            crate::report::say!(
                "{} {} requests additional access:",
                one_line(&capitalise(&manifest.package.name)),
                manifest.package.version
            );
            for entry in entries {
                crate::report::say!("  {}", one_line(&entry.detail));
            }
            ono_core::diagnostic!();
            crate::report::say!("Existing access is unchanged.");
        } else {
            let profile_title = plan.profile.as_ref().map_or_else(
                || "No".to_owned(),
                |profile| profile_title(&plan.set, profile),
            );
            ono_core::diagnostic!();
            crate::report::say!("{} access:", one_line(&profile_title));
            for descriptor in plan.granted.iter().chain(&plan.automatic) {
                crate::report::say!("  - {}", one_line(&line_of(descriptor)));
            }
            if plan.granted.is_empty() && plan.automatic.is_empty() {
                crate::report::say!("  (nothing)");
            }
            if !plan.jit.is_empty() {
                ono_core::diagnostic!();
                crate::report::say!("Asked only when needed:");
                for descriptor in &plan.jit {
                    crate::report::say!("  - {}", one_line(&descriptor.title));
                }
            }
            if !plan.explicit.is_empty() {
                ono_core::diagnostic!();
                crate::report::say!("Not granted:");
                for descriptor in &plan.explicit {
                    crate::report::say!("  - {}", one_line(&descriptor.title));
                }
            }
        }
        ono_core::diagnostic!();
        let question = match (
            upgrade,
            plan.delta
                .as_ref()
                .is_some_and(|entries| !entries.is_empty()),
        ) {
            (true, true) => "Update and grant the new access? [y/N/details] ".to_owned(),
            (true, false) => "Update? [Y/n/details] ".to_owned(),
            _ if unknown_native || plan.widens() => format!(
                "Install with {} access? [y/N/details] ",
                plan.profile
                    .as_ref()
                    .map_or(RECOMMENDED, |profile| profile.name.as_str())
            ),
            _ => format!(
                "Install with {} access? [Y/n/details] ",
                plan.profile
                    .as_ref()
                    .map_or(RECOMMENDED, |profile| profile.name.as_str())
            ),
        };
        let default_yes = !question.contains("[y/N");
        let answer = read_answer(&question).unwrap_or_default();
        match answer.trim().to_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "" if default_yes => return Ok(true),
            "d" | "details" => {
                let rendered = ono_value::to_yaml_data(plan_value).unwrap_or_default();
                crate::report::say!("INSTALL PLAN");
                for line in rendered.lines() {
                    crate::report::say!("{line}");
                }
                for descriptor in &plan.set.descriptors {
                    for line in describe_descriptor(descriptor) {
                        crate::report::say!("{line}");
                    }
                }
            }
            _ => return Ok(false),
        }
    }
}

fn line_of(descriptor: &PermissionDescriptor) -> String {
    let scope: Vec<String> = descriptor
        .grants
        .iter()
        .filter_map(|template| match &template.scope {
            Some(ono_kuang_protocol::ScopeTemplate::Concrete(_)) => Some(
                ono_kuang_protocol::describe_scope(template.capability, template.scope.as_ref()),
            ),
            _ => None,
        })
        .collect();
    if scope.is_empty() {
        descriptor.title.clone()
    } else {
        format!("{} ({})", descriptor.title, scope.join("; "))
    }
}

/// The plan as one value (spec §31.9, lifecycle.v1 `install_plan`, K11P §29.1): what
/// `--confirm`'s refusal carries and `details` renders.
fn plan_value(
    package: &Installed,
    located: &Located,
    destination: &Path,
    plan: &PermissionPlan,
    trust: &TrustWords,
    options: &InstallOptions,
) -> Value {
    let manifest = &package.manifest;
    let signature = match trust.signature.as_str() {
        "valid" => format!("valid / {}", trust.publisher),
        "absent" => "unsigned".to_owned(),
        other => other.to_owned(),
    };
    let descriptor_values = |descriptors: &[PermissionDescriptor]| {
        Value::list(descriptors.iter().map(|descriptor| {
            map([
                ("id", Value::string(&descriptor.id)),
                ("title", Value::string(&descriptor.title)),
                ("kind", Value::string(descriptor.kind.id())),
                ("phase", Value::string(descriptor.phase.id())),
                ("risk", Value::string(descriptor.risk.id())),
                (
                    "capabilities",
                    Value::list(
                        descriptor
                            .capabilities()
                            .map(|capability| Value::string(capability.id())),
                    ),
                ),
                (
                    "scopes",
                    Value::list(descriptor.grants.iter().map(|template| {
                        map([
                            ("capability", Value::string(template.capability.id())),
                            (
                                "scope",
                                template.scope.as_ref().map_or(Value::Null, |scope| {
                                    Value::string(&scope.as_json().to_string())
                                }),
                            ),
                            (
                                "enforcement",
                                Value::string(match template.enforcement() {
                                    ono_kuang_protocol::Enforcement::Broker => "broker",
                                    ono_kuang_protocol::Enforcement::Advisory => "advisory",
                                }),
                            ),
                        ])
                    })),
                ),
                (
                    "decision",
                    Value::string(if descriptor.is_automatic() {
                        "included"
                    } else if plan
                        .granted
                        .iter()
                        .any(|granted| granted.id == descriptor.id)
                    {
                        "allow"
                    } else if descriptor.phase == PermissionPhase::Jit {
                        "ask when needed"
                    } else {
                        "not granted"
                    }),
                ),
                ("duration", Value::string("always")),
            ])
        }))
    };
    let unattended = unattended(package, located, plan, trust, options);
    map([
        (
            "package",
            Value::string(&format!(
                "{}@{}",
                manifest.package.id, manifest.package.version
            )),
        ),
        ("source", Value::string(&located.source)),
        ("source_kind", Value::string(&located.origin.kind)),
        (
            "system_package",
            located
                .origin
                .system_package
                .as_deref()
                .map_or(Value::Null, Value::string),
        ),
        (
            "acquisition",
            located.origin.value(&manifest.package.version),
        ),
        (
            "catalog",
            located
                .catalog
                .as_ref()
                .map_or(Value::Null, |(name, verification)| {
                    Value::string(&format!("{name} ({})", verification.id()))
                }),
        ),
        ("integrity", Value::string(&integrity_of(package))),
        ("signature", Value::string(&signature)),
        (
            "trust",
            map([
                ("signature", Value::string(&trust.signature)),
                ("publisher", Value::string(&trust.publisher)),
                ("key", Value::string(&trust.key)),
                ("standing", Value::string(standing_word(trust.standing))),
            ]),
        ),
        (
            "runtime_tier",
            Value::string(crate::kuang_host::execution_tier(manifest)),
        ),
        ("isolation", Value::string(isolation_statement(manifest))),
        ("contributions", declared_contributions(manifest)),
        ("capabilities", capability_requests(manifest, None)),
        (
            "selected_profile",
            Value::string(
                plan.profile
                    .as_ref()
                    .map_or("none", |profile| profile.name.as_str()),
            ),
        ),
        ("permissions", descriptor_values(&plan.granted)),
        ("automatic_privileges", descriptor_values(&plan.automatic)),
        ("asked_when_needed", descriptor_values(&plan.jit)),
        (
            "denied_explicit_permissions",
            descriptor_values(&plan.explicit),
        ),
        (
            "delta",
            plan.delta.as_ref().map_or(Value::Null, |entries| {
                Value::list(entries.iter().map(|entry| {
                    map([
                        ("permission", Value::string(&entry.permission)),
                        ("kind", Value::string(entry.kind.id())),
                        ("detail", Value::string(&entry.detail)),
                    ])
                }))
            }),
        ),
        (
            "unattended",
            map([
                ("accepted_by_confirm", Value::Bool(unattended.is_ok())),
                (
                    "reason",
                    unattended
                        .map_or_else(|error| Value::string(error.message()), |()| Value::Null),
                ),
            ]),
        ),
        (
            "filesystem",
            Value::list([Value::Path(Arc::from(destination))]),
        ),
        (
            "state",
            manifest.state.as_ref().map_or(Value::Null, |state| {
                map([
                    (
                        "persistence",
                        Value::string(&format!("{:?}", state.persistence).to_lowercase()),
                    ),
                    (
                        "quota",
                        state.quota.map_or(Value::Null, |quota| {
                            Value::ByteSize(ono_value::ByteSize::from_bytes(u128::from(quota)))
                        }),
                    ),
                ])
            }),
        ),
        ("network", network_of(manifest)),
    ])
}

/// What has been done so far, so a failure after the rename can be undone (K11P §12.4).
#[derive(Default)]
struct Undo {
    placed: Option<PathBuf>,
    previous: Option<(PathBuf, PathBuf)>,
    management: Option<Option<Management>>,
    grants: Vec<ono_value::Uuid>,
    decisions: Vec<String>,
}

/// The transaction proper: nothing outside the staging directory changes before the rename,
/// and everything after it is undone on failure (ADR-0602 §1).
fn transact(
    host: &mut Host,
    package: &Installed,
    located: &Located,
    destination: &Path,
    previous: Option<&Installed>,
    plan: &PermissionPlan,
    profile_name: &str,
    environment: &std::collections::BTreeMap<std::ffi::OsString, std::ffi::OsString>,
) -> Result<(), ErrorValue> {
    let id = package.manifest.package.id.clone();
    let root = destination
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| ErrorValue::new(ErrorCode::IoNotFound, "no plugin home to install into"))?;
    let nonce = format!(
        "{}-{}",
        std::process::id(),
        jiff::Timestamp::now().as_nanosecond()
    );
    let staging_root = root.join(".staging");
    std::fs::create_dir_all(&staging_root)
        .map_err(|error| crate::kuang_host::io_error(&staging_root, &error))?;
    let staging = staging_root.join(format!("{id}-{nonce}"));
    crate::kuang_host::copy_tree(&package.directory, &staging).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&staging);
    })?;
    // A component runs from the artifact the SDK's tool compiles, and the shell has no compiler
    // of its own (ADR-0870): the bytes about to be placed are compiled before they are, so the
    // package is loadable the moment it is installed. The artifact goes to the operator's
    // store, named by the component's digest; one left there by a transaction that later fails
    // is inert, because it is only ever found by the bytes it was compiled from.
    compile_component(&staging, &package.directory, &package.manifest, environment).inspect_err(
        |_| {
            let _ = std::fs::remove_dir_all(&staging);
        },
    )?;

    let mut undo = Undo::default();
    let outcome = (|| -> Result<(), ErrorValue> {
        if destination.exists() {
            let aside = staging_root.join(format!("{id}.previous-{nonce}"));
            std::fs::rename(destination, &aside)
                .map_err(|error| crate::kuang_host::io_error(destination, &error))?;
            undo.previous = Some((aside, destination.to_path_buf()));
        }
        std::fs::rename(&staging, destination)
            .map_err(|error| crate::kuang_host::io_error(destination, &error))?;
        undo.placed = Some(destination.to_path_buf());
        let installed = Installed {
            directory: destination.to_path_buf(),
            manifest: package.manifest.clone(),
        };
        let before = previous.map(|_| host.management(&id));
        undo.management = Some(before.clone());
        let management = Management {
            enabled: true,
            installed_from: Some(located.source.clone()),
            integrity: Some(integrity_of(&installed)),
            background: before.as_ref().is_some_and(|before| before.background),
            catalog: located.catalog.as_ref().map(|(name, _)| name.clone()),
            publisher_key: Some(publisher_identity(&installed)),
            profile: plan.profile.as_ref().map(|profile| profile.name.clone()),
            origin: Some(located.origin.clone()),
        };
        host.write_management(&id, &management)?;
        // Decisions retained from an earlier install apply only to the same publisher
        // identity (K11P §22.3, §34.8); a mismatch is dropped, and said.
        let publisher = publisher_identity(&installed);
        let stale: Vec<String> = host
            .decisions_of(&id)
            .filter(|decision| decision.record.publisher != publisher)
            .map(|decision| decision.permission.clone())
            .collect();
        for permission in stale {
            crate::report::say!(
                "note: the earlier decision about `{permission}` was made for another publisher \
                 key and does not apply"
            );
            host.forget_decision(&id, &permission);
        }
        let correlation = format!("{id}:install:{nonce}");
        if let Some(profile) = &plan.profile {
            let minted =
                apply_profile(host, &installed, &plan.set, profile, "always", &correlation);
            undo.grants = minted.into_iter().map(|grant| grant.id).collect();
            undo.decisions = profile
                .permissions
                .iter()
                .cloned()
                .chain(
                    plan.automatic
                        .iter()
                        .map(|descriptor| descriptor.id.clone()),
                )
                .collect();
        }
        let _ = profile_name;
        host.persist_permissions()?;
        host.record_host_event_correlated(
            &id,
            "plugin.install",
            "plugin.install",
            true,
            Some(correlation),
        );
        Ok(())
    })();

    match outcome {
        Ok(()) => {
            if let Some((aside, _)) = undo.previous {
                let _ = std::fs::remove_dir_all(aside);
            }
            let _ = std::fs::remove_dir(&staging_root);
            Ok(())
        }
        Err(error) => {
            // Undo, in reverse: grants and decisions this transaction made, the management
            // state, the placed directory, the previous version (K11P §12.4, Gate U).
            for grant in undo.grants {
                host.revoke(grant);
            }
            for permission in undo.decisions {
                host.forget_decision(&id, &permission);
            }
            let _ = host.persist_permissions();
            match undo.management {
                Some(Some(before)) => {
                    let _ = host.write_management(&id, &before);
                }
                Some(None) => host.remove_management(&id),
                None => {}
            }
            if let Some(placed) = undo.placed {
                let _ = std::fs::remove_dir_all(&placed);
            } else {
                let _ = std::fs::remove_dir_all(&staging);
            }
            if let Some((aside, back)) = undo.previous {
                let _ = std::fs::rename(aside, back);
            }
            let _ = std::fs::remove_dir(&staging_root);
            Err(error)
        }
    }
}

/// Runs `kuang-compile` on the component of a `wasm-component` package laid out at `directory`;
/// a package of any other tier needs nothing compiled.
///
/// The tool is the one beside the running `ono`, as a distribution or an image installs the two,
/// and otherwise the first on the session's `PATH`. It runs with the session's environment, as
/// any command typed in the session would, and is told the store explicitly: the operator's
/// store as that environment names it, which is the one the loader reads (ADR-0917).
fn compile_component(
    directory: &Path,
    source: &Path,
    manifest: &ono_kuang_protocol::Manifest,
    environment: &std::collections::BTreeMap<std::ffi::OsString, std::ffi::OsString>,
) -> Result<(), ErrorValue> {
    use ono_kuang_supervisor::compiled::{COMPILE_TOOL, engine_identity, user_store_in};
    let Some(runtime) = manifest
        .runtime
        .as_ref()
        .filter(|runtime| runtime.kind == RuntimeKind::WasmComponent)
    else {
        return Ok(());
    };
    let Some(entry) = runtime.entry.as_ref() else {
        return Ok(());
    };
    let id = &manifest.package.id;
    let variable = |name: &str| {
        environment
            .get(std::ffi::OsStr::new(name))
            .map(std::ffi::OsString::as_os_str)
    };
    let store = user_store_in(variable("XDG_CACHE_HOME"), variable("HOME"));
    // What the refusal names (ADR-0917 §3): the component in the package source, not the
    // staged copy that is removed with the failed transaction, and the command that compiles it
    // into the store the loader reads.
    let component = source.join(entry);
    let command = match &store {
        Some(store) => format!(
            "{COMPILE_TOOL} --store {} {}",
            store.display(),
            component.display()
        ),
        None => format!("{COMPILE_TOOL} {}", component.display()),
    };
    let refuse = |reason: &str, why: String, help: String| {
        ErrorValue::new(ErrorCode::KuangLoadComponentNotCompiled, why)
            .with_help(help)
            .with_metadata("reason", Value::string(reason))
            .with_metadata("component", Value::string(&component.display().to_string()))
            .with_metadata("command", Value::string(&command))
            .with_metadata("engine", Value::string(&engine_identity()))
    };
    let unavailable = |why: String| {
        refuse(
            "tool_unavailable",
            why,
            format!(
                "a component is compiled once, by the SDK's `{COMPILE_TOOL}`, when it is \
                 installed (ADR-0870); install `{COMPILE_TOOL}` beside `ono` or in a directory \
                 of `PATH`, then install again"
            ),
        )
    };
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let Some(tool) = locate_compile_tool(beside.as_deref(), variable("PATH")) else {
        return Err(unavailable(format!(
            "`{id}` is a component and `{COMPILE_TOOL}`, which compiles it, is neither beside \
             `ono` nor on `PATH`"
        )));
    };
    let mut run = std::process::Command::new(&tool);
    run.env_clear().envs(environment);
    if let Some(store) = &store {
        run.arg("--store").arg(store);
    }
    run.arg(directory.join(entry))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    // Recorded while it runs, in a group of its own so what the tool starts is reached as well,
    // so a shell ending on a signal ends it too (ADR-0959).
    let output = std::os::unix::process::CommandExt::process_group(&mut run, 0)
        .spawn()
        .and_then(|child| {
            let recorded = ono_core::children::Recorded::group(child.id());
            let output = child.wait_with_output();
            drop(recorded);
            output
        })
        .map_err(|error| unavailable(format!("`{}` could not be run: {error}", tool.display())))?;
    if output.status.success() {
        return Ok(());
    }
    Err(refuse(
        "compile_failed",
        format!(
            "`{id}` is a component and `{}` could not compile it: {}",
            tool.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ),
        format!(
            "the package's component is not one this engine can compile; nothing was installed. \
             `{command}` shows the same refusal"
        ),
    ))
}

/// `kuang-compile` beside the running `ono`, else in the first absolute directory of `path`
/// holding it as an executable regular file.
///
/// An empty or relative entry of `path` names the working directory, which under
/// `install plugin path:.` is the package source about to be judged: a tool found there would
/// run before any trust decision, so such entries are skipped. A file that is not executable
/// does not shadow a working tool further down.
fn locate_compile_tool(beside: Option<&Path>, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    use ono_kuang_supervisor::compiled::COMPILE_TOOL;
    use std::os::unix::fs::PermissionsExt as _;
    let runnable = |tool: &PathBuf| {
        std::fs::metadata(tool)
            .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
    };
    beside
        .map(|directory| directory.join(COMPILE_TOOL))
        .filter(runnable)
        .or_else(|| {
            path.and_then(|paths| {
                std::env::split_paths(paths)
                    .filter(|directory| directory.is_absolute())
                    .map(|directory| directory.join(COMPILE_TOOL))
                    .find(runnable)
            })
        })
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod compile_tool {
    #![allow(
        clippy::expect_used,
        reason = "AGENTS.md §16: a test states its preconditions directly"
    )]

    use std::path::{Component, Path, PathBuf};

    use super::locate_compile_tool;

    /// Writes a `kuang-compile` into `directory`, executable or not.
    fn tool(directory: &Path, executable: bool) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::create_dir_all(directory).expect("a directory");
        let tool = directory.join("kuang-compile");
        std::fs::write(&tool, "#!/bin/sh\nexit 0\n").expect("a tool");
        let mode = if executable { 0o755 } else { 0o644 };
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(mode)).expect("its mode");
        tool
    }

    /// `to`, spelled relative to the process's working directory.
    fn relative(to: &Path) -> PathBuf {
        let cwd = std::env::current_dir().expect("a working directory");
        let common = cwd
            .components()
            .zip(to.components())
            .take_while(|(a, b)| a == b)
            .count();
        let mut path = PathBuf::new();
        for _ in cwd.components().skip(common) {
            path.push(Component::ParentDir);
        }
        for part in to.components().skip(common) {
            path.push(part);
        }
        path
    }

    #[test]
    fn should_not_run_a_tool_a_relative_path_entry_finds() {
        // An empty or relative PATH entry resolves against the working directory — inside a
        // package source under `install plugin path:.`, a directory the operator has not yet
        // decided to trust. A tool found there would run before any trust decision.
        let scratch = ono_testkit::scratch();
        let planted = tool(&scratch.path().join("source"), true);
        let trusted = tool(&scratch.path().join("bin"), true);
        let relative_entry = relative(&scratch.path().join("source"));
        assert!(relative_entry.is_relative());
        let path =
            std::env::join_paths([relative_entry, scratch.path().join("bin")]).expect("a PATH");
        let found = locate_compile_tool(None, Some(&path));
        assert_eq!(found.as_deref(), Some(trusted.as_path()), "not {planted:?}");
    }

    #[test]
    fn should_pass_over_a_tool_it_could_not_execute() {
        let scratch = ono_testkit::scratch();
        tool(&scratch.path().join("first"), false);
        let working = tool(&scratch.path().join("second"), true);
        let path =
            std::env::join_paths([scratch.path().join("first"), scratch.path().join("second")])
                .expect("a PATH");
        assert_eq!(
            locate_compile_tool(None, Some(&path)).as_deref(),
            Some(working.as_path())
        );
        let beside = scratch.path().join("first");
        assert_eq!(
            locate_compile_tool(Some(&beside), Some(&path)).as_deref(),
            Some(working.as_path()),
            "nor beside `ono`"
        );
    }
}

#[cfg(test)]
mod compile_refusal {
    #![allow(
        clippy::expect_used,
        reason = "AGENTS.md §16: a test states its preconditions directly"
    )]

    use ono_value::Value;

    #[test]
    fn should_say_the_tool_is_unavailable_in_the_metadata() {
        // The test binary has no `kuang-compile` beside it, and the environment names no PATH.
        let source = ono_testkit::scratch();
        let manifest = ono_kuang_protocol::Manifest::parse(
            "format: kuang-package/1\npackage:\n  id: dev.example.echo\n  name: echo\n  \
             version: 0.1.0\n  description: d\n  publisher: dev.example\n  license: MIT\n\
             compatibility:\n  kuang_api: \">=11.1 <12\"\n  ono_language: \">=0.2\"\n  \
             platforms: [linux-amd64, linux-arm64]\nruntime:\n  kind: wasm-component\n  \
             entry: runtime/echo.wasm\n  memory_max: 64MiB\n  cpu_budget: interactive\n  \
             startup: lazy\nroles: [provider]\nnetwork:\n  outbound: none\n",
        )
        .expect("a manifest");
        let environment = [("HOME".into(), source.path().as_os_str().to_owned())].into();
        let refused =
            super::compile_component(source.path(), source.path(), &manifest, &environment)
                .expect_err("no tool");
        let fact = |key: &str| match refused.metadata().get(key) {
            Some(Value::String(text)) => text.to_string(),
            other => panic!("{key}: {other:?}"),
        };
        assert_eq!(fact("reason"), "tool_unavailable");
        assert_eq!(
            fact("component"),
            source
                .path()
                .join("runtime/echo.wasm")
                .display()
                .to_string()
        );
        assert!(
            fact("command").starts_with("kuang-compile --store "),
            "{}",
            fact("command")
        );
    }
}
