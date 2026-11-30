//! Movement through history and hierarchy: `back`, `up`, `jump` and `trail`
//! (spec v0.4 §6.5, §6.6, §6.7, §20, §29.2, §40, §44.6, §46).
//!
//! §53 settles what separates them, and this module is that separation made executable:
//!
//! - **`back` follows history.** It walks the trail the session actually made, in reverse, and
//!   §2.4 makes that reversibility an invariant rather than a convenience. Where the previous
//!   place is gone it is §20.3 that decides what happens, not this module's judgement.
//! - **`up` follows the canonical hierarchy.** Never a relationship edge (§43.2): the canonical
//!   parent is the one `ono-spatial-core` computes from the rule chain of the place's type, which
//!   is why `up` from a socket reaches its network collection and `back` reaches the process that
//!   owns it (§6.6, §44.6).
//! - **`jump` resolves without adjacency**, across scopes, and therefore has to say where it came
//!   from and where it went (§6.5).
//! - **`trail` reads what the other three write** (§6.7).
//!
//! The trail itself lives in [`ono_spatial_core::NavigationTrail`] and the session that owns it in
//! [`crate::spatial::session`]. Both are per process, which is the strongest form of §29.2: a
//! called script cannot change the caller's place because it has no access to it.

use std::collections::BTreeSet;
use std::sync::Arc;

use jiff::Timestamp;
use ono_command::{CommandImpl, Invocation, Outcome, OutcomeFuture};
use ono_core::ErrorCode;
use ono_pipeline::ValueStream;
use ono_spatial_core::{
    BackOutcome, Movement, NavigationStep, ScopeBoundary, SpatialId, SpatialScope,
};
use ono_value::{ErrorValue, Provenance, RecordValue, SchemaId, Value, builtin_schemas};

use crate::spatial::commands::{COMPOSER, resolved_place, text_of, with_pins};
use crate::spatial::session::{SpatialSessionState, spatial_session};

/// Whether `back` may arrive at a place (§20.3's three outcomes).
///
/// §20.3 orders them: "resolve a tombstone if available; otherwise skip to the nearest valid
/// previous place only after informing the user; retain the original trail record." So a
/// tombstone is a destination — that is what makes the first clause mean anything — and only a
/// place whose tombstone has expired, or one the index no longer holds at all, is skipped.
///
/// A canonical space is declared geography and is always there (§4.1).
fn still_a_place(session: &SpatialSessionState, id: &SpatialId, now: Timestamp) -> bool {
    if ono_spatial_query::resolve::space_of(id).is_some() {
        return true;
    }
    session.index().contains(id) && session.liveness(id, now).is_reachable()
}

/// `back` — the movement that follows navigation history (spec v0.4 §6.6, §20.3, §2.4).
#[derive(Debug)]
pub struct Back;

impl CommandImpl for Back {
    fn id(&self) -> &str {
        "ono.place.back"
    }

    fn invoke(&self, _ctx: &mut Invocation<'_>) -> Result<Outcome, ErrorValue> {
        Err(ono_command::must_be_awaited("back"))
    }

    fn invoke_async<'a>(&'a self, _ctx: &'a mut Invocation<'_>) -> OutcomeFuture<'a> {
        Box::pin(async move {
            let now = Timestamp::now();
            let mut session = spatial_session().await;
            go_back(&mut session, now)?;
            Ok(Outcome::Values(ValueStream::from_values(Vec::new())))
        })
    }
}

/// One step back along the navigation history (spec v0.4 §6.6, §20.1, §20.3).
///
/// A free function rather than the body of [`Back`], because §43.4 requires the same semantic
/// action inside the full-screen view and two implementations of "back" would eventually be two
/// different answers.
///
/// # Errors
///
/// `spatial.history_empty` when the session has not moved, and `spatial.destination_gone` when
/// every place behind this one has ended.
pub fn go_back(
    session: &mut SpatialSessionState,
    now: Timestamp,
) -> Result<(), ono_value::ErrorValue> {
    // Which of the places behind us are still places is decided before the trail is
    // touched, so the walk itself never reaches into the index it is being read against.
    let alive: BTreeSet<SpatialId> = session
        .trail()
        .history()
        .filter(|id| still_a_place(session, id, now))
        .cloned()
        .collect();
    match session.trail_mut().back(now, |id| alive.contains(id)) {
        BackOutcome::Returned { to, .. } => {
            // §6.6: `back` walks the trail, and the trail crosses links. Arriving on the
            // other side of one leaves the remote scope with the place (§3.2, §19.2).
            session.arrive_at(&to.clone(), now);
        }
        BackOutcome::Skipped { to, skipped, .. } => {
            session.arrive_at(&to.clone(), now);
            // §20.3 step 2: skip to the nearest valid previous place "only after
            // informing the user". The movement succeeded, so this is a notice on stderr
            // rather than a failure — a script that navigates must not die because a
            // process it visited has since exited.
            let (places, exist) = if skipped.len() == 1 {
                ("place", "exists")
            } else {
                ("places", "exist")
            };
            ono_core::diagnostic!(
                "{}: {} {places} on the trail no longer {exist}; went back past {}",
                ono_core::SHORT_NAME,
                skipped.len(),
                ono_render::sanitise(
                    &skipped
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            );
        }
        BackOutcome::AllGone { skipped } => {
            return Err(ErrorValue::new(
                ErrorCode::SpatialDestinationGone,
                format!(
                    "every place behind this one is gone: {}",
                    skipped
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
            .with_help(
                "the trail keeps the record of where they were; `home` returns to the \
                 root of this host (spec v0.4 §20.3, §6.6)",
            ));
        }
        BackOutcome::Empty => {
            return Err(ErrorValue::new(
                ErrorCode::SpatialHistoryEmpty,
                "this session has not moved yet, so there is nowhere to go back to",
            )
            .with_help(
                "`up` moves to the canonical parent instead, which is a different \
                 question (spec v0.4 §6.6, §40)",
            ));
        }
    }
    Ok(())
}

/// `up` — the movement that follows the canonical hierarchy (spec v0.4 §6.6, §11.3, §43.2).
#[derive(Debug)]
pub struct Up;

impl CommandImpl for Up {
    fn id(&self) -> &str {
        "ono.place.up"
    }

    fn invoke(&self, _ctx: &mut Invocation<'_>) -> Result<Outcome, ErrorValue> {
        Err(ono_command::must_be_awaited("up"))
    }

    fn invoke_async<'a>(&'a self, ctx: &'a mut Invocation<'_>) -> OutcomeFuture<'a> {
        Box::pin(async move {
            let now = Timestamp::now();
            let mut session = spatial_session().await;
            // A place a package contributed reaches its parent along an edge the package
            // contributes (ADR-0597), and an edge nobody has asked for is not in the index yet.
            // Asking is what `look` does before it draws the exits, so `up` asks the same way,
            // once, and only for a kind of place that declared a parent to reach.
            let here = session.current_place().clone();
            let declared_parent = session
                .index()
                .get(&here)
                .map(|entry| entry.object().object_type())
                .and_then(ono_spatial_core::types::contributed_for_type)
                .is_some_and(|contributed| contributed.parent.is_some());
            if declared_parent
                && ono_spatial_query::resolve::parent_of(session.index(), &here).is_none()
            {
                crate::spatial::relations::observe(
                    ctx.providers(),
                    &mut session,
                    &here,
                    &crate::spatial::relations::Interest::here(),
                    now,
                )
                .await?;
            }
            go_up(&mut session, now)?;
            Ok(Outcome::Values(ValueStream::from_values(Vec::new())))
        })
    }
}

/// One step up the canonical hierarchy (spec v0.4 §6.6, §11.3, §43.2).
///
/// Shared with the full-screen view for the reason [`go_back`] is: §23.3 binds `u` to the same
/// semantic action, and it must be the same action.
///
/// # Errors
///
/// `spatial.no_parent` at the top of the hierarchy of this host.
pub fn go_up(
    session: &mut SpatialSessionState,
    now: Timestamp,
) -> Result<(), ono_value::ErrorValue> {
    let here = session.current_place().clone();

    // §11.3: one canonical parent, deterministic, computed from the place's own rule
    // chain — the same answer the place view already declares under `canonical_parent`,
    // because asking twice is how a hierarchy stops being one.
    //
    // v0.5 §14.1: at a historical coordinate the chain is the reconstructed one. A process that
    // belonged to a service then goes up to that service, whatever service holds it today, and a
    // hierarchy edge that only exists today cannot be climbed (§14.3).
    let historical = match crate::spatial::historical::active() {
        Some(active) => Some(active.world(session.current_scope())?),
        None => None,
    };
    let index = historical
        .as_ref()
        .map_or_else(|| session.index(), crate::spatial::HistoricalWorld::index);
    let Some(there) = ono_spatial_query::resolve::parent_of(index, &here) else {
        // A place of a kind a package contributed is not the top of anything — it is a place §7
        // gives no domain, because §36.4's plugin-defined aggregate space, which is what would
        // give it one, is a declaration a package cannot yet make (ADR-0584). Telling a user
        // they have reached the top of the host would be a statement about the host that is not
        // true (§2.17).
        let contributed = session
            .index()
            .get(&here)
            .map(|entry| entry.object().object_type())
            .filter(|kind| matches!(kind, ono_spatial_core::SpatialType::Contributed(_)))
            .map(|kind| (kind, ono_spatial_core::types::contributed_for_type(kind)));
        if let Some((kind, contributed)) = contributed {
            // Three honest answers, none of them "the top of this host" (§2.17): the package
            // declared a parent and contributed no edge to one; the package declared a parent
            // for nothing above this kind, which is the top of what it contributes; or the
            // package declared no parent at all (ADR-0597).
            return Err(match contributed.and_then(|entry| entry.parent) {
                Some(parent) => ErrorValue::new(
                    ErrorCode::SpatialNoParent,
                    format!(
                        "no canonical domain holds this kind of place, and `{}` declares `{parent}` \
                         as its parent but contributed no edge from here to one",
                        contributed.map_or("the package", |entry| entry.origin)
                    ),
                )
                .with_help(
                    "the edge is a contributed relation, and a package contributes relations only \
                     under `relation.write` — load it with `--grant relation.write`, or the \
                     object may genuinely sit in no parent the package could name (spec v0.4 \
                     §11.3, §36.1; ADR-0597); `back` returns through navigation history instead",
                ),
                None => ErrorValue::new(
                    ErrorCode::SpatialNoParent,
                    format!(
                        "no canonical domain holds this kind of place: `{}` is the top of what \
                         its package contributes, so `up` has nowhere to go from here",
                        kind.as_str()
                    ),
                )
                .with_help(
                    "a package declares the kind of place above each kind it contributes (spec \
                     v0.4 §11.3, §36.4; ADR-0597), and this kind declares none; `back` returns \
                     through navigation history instead (§6.6, §40)",
                ),
            });
        }
        return Err(ErrorValue::new(
            ErrorCode::SpatialNoParent,
            "this place is the top of the canonical hierarchy of this host",
        )
        .with_help(
            "`back` returns through navigation history instead, which is a different \
             question (spec v0.4 §6.6, §7.1, §40)",
        ));
    };
    let step = step_across(session, now, here, there.clone(), Movement::Up);
    session.trail_mut().record(step);
    session.arrive_at(&there, now);
    Ok(())
}

/// `jump <selector>` — movement without adjacency (spec v0.4 §6.5, §20.1, §20.4).
#[derive(Debug)]
pub struct Jump {
    pins: Option<crate::spatial::PinStore>,
}

impl Jump {
    /// The implementation registered against `ono.place.jump`.
    #[must_use]
    pub fn new(pins: Option<crate::spatial::PinStore>) -> Self {
        Self { pins }
    }
}

impl CommandImpl for Jump {
    fn id(&self) -> &str {
        "ono.place.jump"
    }

    fn invoke(&self, _ctx: &mut Invocation<'_>) -> Result<Outcome, ErrorValue> {
        Err(ono_command::must_be_awaited("jump"))
    }

    fn invoke_async<'a>(&'a self, ctx: &'a mut Invocation<'_>) -> OutcomeFuture<'a> {
        Box::pin(async move {
            let selector = ctx
                .arguments()
                .selector("selector")
                .and_then(text_of)
                .ok_or_else(|| {
                    ErrorValue::new(
                        ErrorCode::SpatialNotFound,
                        "`jump` needs a place to move to",
                    )
                    .with_help(
                        "`find place <text>` finds the places this shell can reach, and \
                             `jump @<pin>` reaches a pinned one (spec v0.4 §6.5, §20.4)",
                    )
                })?;
            let now = Timestamp::now();

            let mut session = spatial_session().await;
            with_pins(&mut session, self.pins.as_ref(), now).await?;
            let here = session.current_place().clone();

            // §20.4's `jump @edge-proxy`: the pin was resolved when the store was read, so the
            // bookmark names a place rather than a spelling to guess at again.
            let there = if let Some(name) = selector.strip_prefix('@') {
                observe_pinned(ctx.providers(), &mut session, name, now).await;
                pinned_place(&session, self.pins.as_ref(), name, now)?
            } else if let Some(host) = crossed_link(&selector)? {
                // §19.2: a link is a place, and jumping to it produces a *new* SystemPlace for
                // the remote host rather than resolving a name in this one's geography. The
                // geography is entered before the destination is named, because until then this
                // process has no ids for that host's canonical spaces at all.
                crate::spatial::links::attach(&host.link);
                announce(&host.link);
                session.stand_in(Some(host), now);
                ono_spatial_core::space::root().spatial_id()
            } else {
                resolved_place(ctx.providers(), &mut session, &here, &selector, now).await?
            };

            if here == there {
                return Ok(Outcome::Values(ValueStream::from_values(Vec::new())));
            }
            // §6.5: "MUST visibly record the source and destination in the trail" — and §3.2 adds
            // the boundary, where the teleport crossed one.
            let step = step_across(&session, now, here, there.clone(), Movement::Jump);
            session.trail_mut().record(step);
            session.arrive_at(&there, now);
            Ok(Outcome::Values(ValueStream::from_values(Vec::new())))
        })
    }
}

/// The linked host `selector` names, where it names one this session may cross into (§19.2).
///
/// # Errors
///
/// `spatial.remote_unavailable` for a link this session holds but cannot reach. §35.4 is why
/// there is no third case: `jump` "MUST NOT silently establish arbitrary new network connections
/// merely because a hostname resembles a known place", so a name that is not already a link of
/// this session is not a host at all here — it goes on to ordinary place resolution, which
/// refuses it as `spatial.not_found`.
fn crossed_link(selector: &str) -> Result<Option<crate::spatial::RemoteHost>, ErrorValue> {
    let Some(facts) = crate::spatial::links::facts(selector) else {
        return Ok(None);
    };
    if !facts.connected {
        return Err(ErrorValue::new(
            ErrorCode::SpatialRemoteUnavailable,
            format!("the link `{selector}` is not connected, so its places cannot be reached"),
        )
        .with_help(
            "`link host <name>` establishes it; `jump` never opens a connection by itself \
             (spec v0.4 §19.2, §35.4)",
        ));
    }
    Ok(Some(crate::spatial::RemoteHost::of_link(&facts.name)))
}

/// States the crossing of a host boundary (§53, §21.3, §3.2).
///
/// §53: "Remote roots are explicit spaces; boundary crossing always visible", and §21.3 requires
/// the marker to survive a colourless terminal, so it is words. It goes to the diagnostic
/// stream, because `jump` answers with no value and a script that pipes it must keep reading
/// objects rather than prose (§29.1, §29.4) — the same channel `back` announces a skipped place
/// on (§20.3).
fn announce(link: &str) {
    ono_core::diagnostic!(
        "{}: crossed the link `{}`; this place is remote, on host {}",
        ono_core::SHORT_NAME,
        ono_render::sanitise(link),
        ono_render::sanitise(link)
    );
}

/// The place a `@<bookmark>` names (§20.4).
///
/// # Errors
///
/// `spatial.not_found` when no pin carries the name; `spatial.destination_gone` when the pin is
/// there but nothing answers for it any more — §20.4 keeps the pin and reports the state rather
/// than deleting what the user chose.
fn pinned_place(
    session: &SpatialSessionState,
    store: Option<&crate::spatial::PinStore>,
    name: &str,
    now: Timestamp,
) -> Result<SpatialId, ErrorValue> {
    let Some(pin) = session.pins().get(name) else {
        // §20.4: a pin that cannot be resolved "remains but reports unresolved state", and this
        // is the question about that one pin — so it is reported here, naming the kind of place
        // nobody contributes, and nowhere else (#129, ADR-1005).
        if let Some((_, object_type)) = store
            .map(crate::spatial::PinStore::unplaced)
            .transpose()?
            .unwrap_or_default()
            .into_iter()
            .find(|(pinned, _)| pinned == name)
        {
            return Err(ErrorValue::new(
                ErrorCode::SpatialUnsupported,
                format!(
                    "the pin `{name}` names the type `{object_type}`, which no installed package \
                     contributes"
                ),
            )
            .with_help(format!(
                "install the package that contributes it, or `unpin {name}` to remove the pin \
                 (spec v0.4 §20.4, §36.1)"
            )));
        }
        let known: Vec<&str> = session
            .pins()
            .pins()
            .map(ono_spatial_index::Pin::name)
            .collect();
        return Err(ErrorValue::new(
            ErrorCode::SpatialNotFound,
            format!("no pin is called `{name}`"),
        )
        .with_help(if known.is_empty() {
            "`pin --name <name>` marks the current place (spec v0.4 §20.4)".to_owned()
        } else {
            format!("this session's pins are {}", known.join(", "))
        }));
    };
    let id = pin.spatial_id().clone();
    if still_a_place(session, &id, now) {
        return Ok(id);
    }
    Err(ErrorValue::new(
        ErrorCode::SpatialDestinationGone,
        format!(
            "the pin `{name}` marks `{}`, and nothing answers for it now",
            pin.selector()
        ),
    )
    .with_help("the pin is kept; `unpin` removes it (spec v0.4 §20.4)"))
}

/// Reads the place a pin marks again, where this session does not hold it (§20.4, §33.2).
///
/// A pin outlives the session that made it, and the next session's index starts empty: the
/// identity the pin stored names a place nobody has observed yet. The kind of place the pin
/// recorded says which target answers for it, so that target is asked and the pin resolved
/// against what it answered — by its identity, or by its resilient selector where the identity is
/// gone. A kind no target answers for is left alone, and the pin reports itself as gone.
async fn observe_pinned(
    providers: &ono_provider_api::ProviderRegistry,
    session: &mut SpatialSessionState,
    name: &str,
    now: Timestamp,
) {
    let Some(pin) = session.pins().get(name) else {
        return;
    };
    if still_a_place(session, pin.spatial_id(), now) {
        return;
    }
    let Some((target, _)) = crate::spatial::relations::target_of(pin.object_type()) else {
        return;
    };
    crate::spatial::view::observe_targets(
        providers,
        session,
        &std::collections::BTreeSet::from([target]),
        now,
    )
    .await;
    let mut pins = session.pins().clone();
    for (pinned, id) in crate::spatial::pins::resolved_pins(&pins, session.index(), now) {
        pins.rebind(&pinned, id);
    }
    session.set_pins(pins);
}

/// The scope boundary a movement between two places crosses, where it crosses one (§3.2, §2.18).
///
/// Two boundaries can lie between two places, and the object's own scope is the outer one: a
/// host, a container, a namespace. Where both ends belong to the same scope the path tree can
/// still have crossed a mount, which §3.2 also calls a scope and §15.3 requires to be
/// discoverable — so the filesystem boundary is asked second, never instead (ADR-0187).
pub(crate) fn crossing_between(
    session: &SpatialSessionState,
    from: &SpatialId,
    to: &SpatialId,
) -> Option<ScopeBoundary> {
    let here = scope_of(session, from);
    let there = scope_of(session, to);
    here.boundary_to(&there)
        .or_else(|| crate::spatial::storage::filesystem_crossing(session, from, to))
}

/// The step of a movement from `here` to `there`, carrying the boundary it crosses — and the
/// boundary said out loud where it is a container's or a namespace's (§3.2, §16.2, §20.1).
///
/// §16.2: "Entering a namespace MUST show the boundary explicitly", and §3.2 wants a crossing
/// observable in the trail. The trail gets the boundary on the step; the reader gets one line on
/// the diagnostic stream, which is where `jump` states a crossed link, so a pipeline keeps
/// reading objects rather than prose (§29.1).
pub(crate) fn step_across(
    session: &SpatialSessionState,
    now: Timestamp,
    here: SpatialId,
    there: SpatialId,
    movement: Movement,
) -> NavigationStep {
    let crossing = crossing_between(session, &here, &there);
    let mut step = NavigationStep::new(now, here, there, movement);
    if let Some(crossing) = crossing {
        if matches!(
            crossing.kind(),
            ono_spatial_core::ScopeKind::Container | ono_spatial_core::ScopeKind::Namespace
        ) {
            ono_core::diagnostic!(
                "{}: crossing scope: {} -> {}",
                ono_core::SHORT_NAME,
                ono_render::sanitise(&crossing.from().to_string()),
                ono_render::sanitise(&crossing.to().to_string())
            );
        }
        step = step.crossing(crossing);
    }
    step
}

/// The scope a place belongs to: its own where it was observed, its host's where it is declared
/// geography (§3.2, §4.1, §19.2).
fn scope_of(session: &SpatialSessionState, id: &SpatialId) -> SpatialScope {
    if let Some(host) = ono_spatial_query::resolve::scope_of_space(id) {
        return host;
    }
    if ono_spatial_query::resolve::space_of(id).is_some() {
        return session.scope().clone();
    }
    session.index().get(id).map_or_else(
        || session.current_scope().clone(),
        |entry| entry.object().scope().clone(),
    )
}

/// `trail` — the navigation history as §20.1 records it (spec v0.4 §6.7, §29.1).
#[derive(Debug)]
pub struct Trail;

impl CommandImpl for Trail {
    fn id(&self) -> &str {
        "ono.place.trail"
    }

    fn invoke(&self, _ctx: &mut Invocation<'_>) -> Result<Outcome, ErrorValue> {
        Err(ono_command::must_be_awaited("trail"))
    }

    fn invoke_async<'a>(&'a self, ctx: &'a mut Invocation<'_>) -> OutcomeFuture<'a> {
        Box::pin(async move {
            let arguments = ctx.arguments();
            let json = arguments.flag("json");
            let compact = arguments.flag("compact");
            let session = spatial_session().await;

            if compact {
                // §20.2: "full breadcrumbs MAY occupy a status line or be shown by `trail`". The
                // breadcrumb is the canonical hierarchy path of where the session is standing —
                // orientation, not history, which the steps below carry in full.
                return Ok(Outcome::Values(ValueStream::from_values(vec![
                    Value::string(&breadcrumb(&session)),
                ])));
            }

            let mut rows = Vec::with_capacity(session.trail().steps().len());
            for step in session.trail().steps() {
                rows.push(Value::Record(Arc::new(step_record(&session, step)?)));
            }
            if json {
                let document = ono_value::to_json_data(&Value::list(rows));
                let text = serde_json::to_string(&document).map_err(|error| {
                    ErrorValue::new(
                        ErrorCode::TypeMismatch,
                        format!("the trail could not be written as JSON: {error}"),
                    )
                })?;
                return Ok(Outcome::Values(ValueStream::from_values(vec![
                    Value::string(&text),
                ])));
            }
            Ok(Outcome::Values(ValueStream::from_values(rows)))
        })
    }
}

/// The breadcrumb of §20.2: the hierarchy path of the current place, host first.
fn breadcrumb(session: &SpatialSessionState) -> String {
    let here = session.current_place();
    let path = ono_spatial_query::place_path(session.index(), here);
    let mut parts: Vec<String> = path.split('/').map(str::to_owned).collect();
    if let Some(name) = display_name(session, here) {
        // The path names the place's parent chain (§27.2); the place itself closes the trail.
        if parts.last() != Some(&name) {
            parts.push(name);
        }
    }
    parts.join(" > ")
}

/// One `ono.navigation-step/1` record (§20.1, ADR-0150).
fn step_record(
    session: &SpatialSessionState,
    step: &NavigationStep,
) -> Result<RecordValue, ErrorValue> {
    let schema = builtin_schemas()
        .get(&SchemaId::new("ono.navigation-step", 1))
        .ok_or_else(|| {
            ErrorValue::new(
                ErrorCode::ProviderSchemaViolation,
                "the `ono.navigation-step/1` contract is not in this build",
            )
        })?;
    let relation = step
        .word()
        .map(str::to_owned)
        .or_else(|| step.relation().map(ToString::to_string));
    Ok(RecordValue::builder(
        schema,
        Provenance::local(COMPOSER, SchemaId::new("ono.navigation-step", 1)),
    )
    .set("timestamp", Value::Timestamp(step.timestamp()))?
    .set("movement", Value::string(step.movement().as_str()))?
    .set("from", Value::string(&step.from().to_string()))?
    .set("to", Value::string(&step.to().to_string()))?
    .set("from_ref", optional(canonical_ref(session, step.from())))?
    .set("to_ref", optional(canonical_ref(session, step.to())))?
    .set("from_name", optional(display_name(session, step.from())))?
    .set("to_name", optional(display_name(session, step.to())))?
    .set("relation", optional(relation))?
    .set(
        "relation_id",
        optional(step.relation().map(ToString::to_string)),
    )?
    .set(
        "scope_crossing",
        step.scope_crossing().map_or(Value::Null, crossing_record),
    )?
    // §20.1/§19: the host the movement happened on, in the spelling place paths use — `local`
    // for this machine, the link's name for a host reached through one (§27.2). It is the
    // *destination's* host, because that is where the session ended up standing; the boundary
    // itself is in `scope_crossing`.
    .set(
        "host",
        Value::string(ono_spatial_query::resolve::locality(Some(&scope_of(
            session,
            step.to(),
        )))),
    )?
    .build())
}

fn optional(text: Option<String>) -> Value {
    text.map_or(Value::Null, |text| Value::string(&text))
}

/// The `<type>/<key>` spelling of §11.2 — the same one `enter` and `jump` take back.
fn canonical_ref(session: &SpatialSessionState, id: &SpatialId) -> Option<String> {
    if let Some(space) = ono_spatial_query::resolve::space_of(id) {
        return Some(space.id.to_owned());
    }
    let entry = session.index().get(id)?;
    let kind = entry.object().object_type().as_str().to_ascii_lowercase();
    // A file or a directory is identified by `[device, inode]` (§28.2) and reached by its path:
    // `file/8:2` names the device of every file on the disk, `file//etc/hostname` is what a
    // person types and what `jump` resolves back through the path alias (#208).
    let object_type = entry.object().object_type();
    if matches!(
        object_type,
        ono_spatial_core::SpatialType::File | ono_spatial_core::SpatialType::Directory
    ) && entry.object().display_name().starts_with('/')
    {
        return Some(format!("{kind}/{}", entry.object().display_name()));
    }
    // The first identity field is the key a person types: a process's pid, a socket's inode, a
    // mount's target. The rest of the identity is what makes the id unique and lives in `from`
    // and `to`, which is where a reader who needs certainty looks (§3.1, §10.2).
    let key = entry
        .canonical_ref()
        .id()
        .values()
        .first()
        .and_then(|value| ono_value::canonical_text(value).ok())?;
    Some(format!("{kind}/{key}"))
}

/// What a person calls the place, where this session still knows it.
fn display_name(session: &SpatialSessionState, id: &SpatialId) -> Option<String> {
    if let Some(label) = ono_spatial_query::resolve::space_label(id) {
        return Some(label);
    }
    session
        .index()
        .get(id)
        .map(|entry| entry.object().display_name().to_owned())
}

/// The crossing, as a reader of the trail sees it (§3.2, §2.18).
fn crossing_record(boundary: &ScopeBoundary) -> Value {
    let mut map = ono_value::MapValue::new();
    map.insert("kind".into(), Value::string(boundary.kind().as_str()));
    map.insert("from".into(), Value::string(&boundary.from().to_string()));
    map.insert("to".into(), Value::string(&boundary.to().to_string()));
    map.insert("entering".into(), Value::Bool(boundary.is_entering()));
    map.insert("remote".into(), Value::Bool(boundary.is_remote()));
    Value::Map(Arc::new(map))
}
