//! The terminal side of the full-screen map, and the ambiguity picker (spec v0.4 §23.3, §23.4,
//! §25.1, §27.2, §39, §43.4, §44.10, §49.8, §52.2).
//!
//! Everything that *decides* anything about the view lives in `ono-spatial-render`, which needs
//! no terminal to be tested. This module is the part that cannot be: it borrows the screen,
//! reads keys, notices a resize, and turns the effects the view asks for into the same movements
//! the commands make (`go_back`, `go_up`, `go_home` — one implementation each, §43.4).
//!
//! Three promises are kept here and nowhere else:
//!
//! - **The shell's screen survives.** The view draws on a full-screen surface of the one host
//!   (`ono_view_host`), whose terminal lease holds the alternate buffer and raw mode: however the
//!   loop ends — Esc, Ctrl-C, an error, a panic unwinding — the terminal is cooked and the screen
//!   is back before the next prompt (§49.8, §52.2, §44.10; v0.8 ADR-1451, ADR-1452).
//! - **Focus is not movement.** The view answers with an [`Effect`], and only `Enter`, `Follow`,
//!   `Back`, `Up` and `Home` touch the session's place (§23.4, §53).
//! - **A script never gets a screen.** [`may_open`] is false unless the evaluator says these
//!   values are being shown to a person at a terminal (§29.1), and [`pick`] is false in the same
//!   places, because §29.3 forbids a script from ever opening a picker.

use std::collections::VecDeque;
use std::future::Future;
use std::time::Duration;

use jiff::Timestamp;
use ono_command::Invocation;
use ono_core::ErrorCode;
use ono_editor::{KeyCode, KeyPress};
use ono_spatial_core::{Movement, NavigationStep, SpatialId};
use ono_spatial_query::{Candidate, MapRequest};
use ono_spatial_render::{Action, Effect, Key, Keymap, MapView};
use ono_value::ErrorValue;
use ono_view_host::{HostEvent, Surface};

use crate::spatial::session::SpatialSessionState;

/// How long a live view waits for a key before asking the providers again (§25.1's polling
/// source). Short enough that a key never feels late, long enough that nothing is busy.
const LIVE_TICK: Duration = Duration::from_millis(250);

/// How long a still view blocks on a key. It has nothing to do between them; this is only how
/// often the loop comes up for air.
const IDLE_TICK: Duration = Duration::from_millis(200);

/// How often a live view asks the providers again (§25.1's explicit polling source).
const LIVE_INTERVAL: Duration = Duration::from_secs(1);

/// How often work the view is waiting for comes up for air to answer a key.
///
/// v0.4 §34 gives "focus/navigation inside rendered map" a 16 ms frame target, so that is the
/// longest a key should wait for a slice of the loop's attention.
const ANSWER_SLICE: Duration = Duration::from_millis(16);

/// The most keys drained in one [`ANSWER_SLICE`], so a held-down key cannot starve the work.
const KEYS_PER_SLICE: usize = 64;

/// How many keys may wait for the loop before draining stops and the terminal keeps the rest.
const KEY_BACKLOG: usize = 1024;

/// What came back from work the view waited for while it kept answering keys.
#[derive(Debug, PartialEq, Eq)]
enum Awaited<T> {
    /// The work finished, and this is what it said.
    Done(T),
    /// The user closed the view before the work finished, so its answer is not wanted.
    Left,
}

/// Awaits `work` without the view going deaf while it runs.
///
/// v0.4 §34: "the shell MUST remain interactive and progressively update rather than block
/// unnecessarily." Re-observing a space asks every provider that answers for it, and a provider
/// is allowed to be slow — the systemd bus alone gives each call ten seconds, and one
/// re-observation makes several. Awaiting that on the loop's own thread read no key at all while
/// it ran, so `Esc` could not close a map that was busy: the one key whose whole purpose is to
/// get out was the one key that stopped working, and the view held a terminal nobody could take
/// back (ADR-0424).
///
/// `keys` must not block; it is polled every [`ANSWER_SLICE`] and returns `None` when the
/// terminal has nothing more to say. Keys go on `waiting` **in the order they were typed**, for
/// the loop to answer when the work is done: someone who types `Enter` and then `Backspace`
/// without pausing meant both, and a view that swallowed the second would lose a keystroke the
/// user made.
///
/// The one key that does not wait is [`Action::Close`] with nothing queued ahead of it. That is
/// the case this exists for — a user watching a view that has stopped answering — and it is the
/// only case where leaving cannot overtake an instruction the user gave first.
///
/// Draining stops at [`KEY_BACKLOG`]; what is left stays in the terminal's own buffer, which is
/// where unread input belongs.
async fn while_answering<T>(
    work: impl Future<Output = T>,
    mut keys: impl FnMut() -> Option<Key>,
    keymap: &Keymap,
    waiting: &mut VecDeque<Key>,
) -> Awaited<T> {
    let mut work = std::pin::pin!(work);
    loop {
        tokio::select! {
            biased;
            value = &mut work => return Awaited::Done(value),
            () = tokio::time::sleep(ANSWER_SLICE) => {
                for _ in 0..KEYS_PER_SLICE {
                    if waiting.len() >= KEY_BACKLOG {
                        break;
                    }
                    let Some(key) = keys() else { break };
                    if keymap.action(key) == Some(Action::Close) && waiting.is_empty() {
                        return Awaited::Left;
                    }
                    waiting.push_back(key);
                }
            }
        }
    }
}

/// What a redraw needs from the terminal side, kept together: how to draw, what the keys mean,
/// where a key pressed while it runs waits for its turn, and the surface those keys come from.
struct Ui<'a, 's> {
    /// The character set the view draws with (§39.2).
    charset: ono_spatial_render::Charset,
    /// What a key means, so the one that closes the view is recognised while a provider is slow.
    keymap: &'a Keymap,
    /// Keys typed during the observation, answered by the loop once it is done.
    waiting: &'a mut VecDeque<Key>,
    /// Where the keys are read.
    input: &'a mut Input<'s>,
}

/// The surface the map draws on and reads from, and what was read from it while work ran that
/// only the loop may answer.
struct Input<'s> {
    surface: &'s mut dyn Surface,
    /// A resize read while a projection ran. `ready_key` asks for a key and a resize is not one;
    /// one it dropped was a resize the view never heard about (issue #6), so it is kept for the
    /// loop, which acts on it once the keys typed before it are answered.
    resized: Option<(u16, u16)>,
    /// The host asked the view to close (v0.8 §4.3's `closed`) while work ran.
    closed: bool,
}

impl Input<'_> {
    /// The next key the surface has ready, without waiting for one. After a resize or a close it
    /// reads nothing more, so nothing typed after either is answered before it.
    fn ready_key(&mut self) -> Option<Key> {
        if self.resized.is_some() || self.closed {
            return None;
        }
        match self.surface.next_event(Duration::ZERO) {
            Ok(Some(HostEvent::Key(press))) => translate(press),
            Ok(Some(HostEvent::Resize(columns, rows))) => {
                self.resized = Some((columns, rows));
                None
            }
            Ok(Some(HostEvent::Close)) => {
                self.closed = true;
                None
            }
            Ok(Some(HostEvent::Focus(_)) | None) | Err(_) => None,
        }
    }

    /// The next event for the loop, waiting at most `patience`: a resize read while work ran
    /// first, then the surface's own.
    fn next_event(&mut self, patience: Duration) -> std::io::Result<Option<HostEvent>> {
        if self.closed {
            return Ok(Some(HostEvent::Close));
        }
        if let Some((columns, rows)) = self.resized.take() {
            return Ok(Some(HostEvent::Resize(columns, rows)));
        }
        self.surface.next_event(patience)
    }
}

/// The frame drawn before the first projection exists (v0.4.1 §33.1, §35.2).
///
/// §35.2 permits a first frame that does not hold every edge, and requires it to be "truthful
/// about omitted/pending detail". Nothing is projected yet, so the only truthful thing to draw is
/// where the user is and that the picture is on its way — which is exactly §65.9's "results,
/// progress or a bounded refusal", in the one of the three that fits.
fn opening_frame(place: &str, columns: usize, rows: usize) -> Vec<String> {
    let width = columns.max(1);
    let mut frame = Vec::with_capacity(rows);
    // A place is named after what it holds — a process after its executable — so its path is value
    // text and passes the boundary like any other (v0.7 §32.1).
    frame.push(truncated(&ono_render::sanitise(place), width));
    frame.push(String::new());
    frame.push(truncated(
        "projecting this place — no detail is drawn yet",
        width,
    ));
    while frame.len() < rows {
        frame.push(String::new());
    }
    frame
}

/// `text`, cut to `width` cells with the visible marker, so a narrow terminal is not written past
/// its edge and a cut name does not read as whole (v0.7 §15.3, §20.3).
fn truncated(text: &str, width: usize) -> String {
    ono_render::truncate(text, width)
}

/// Whether the full-screen view may take this terminal (§23.3, §29.1, §47's `spatial.map.mode`).
///
/// Four things must hold: the shell is interactive at a terminal, the evaluator says this
/// stage's values are being shown rather than consumed, the terminal can be driven at all —
/// even `spatial.map.mode = "fullscreen"` does not open it at a dumb terminal (ADR-1176) — and
/// the user has not asked for the text map with `spatial.map.mode = "text"`.
pub fn may_open(ctx: &Invocation<'_>) -> bool {
    // §29.1 holds whatever the mode says: values that are about to be consumed, redirected or
    // captured are values, and a screen is not one of the things a pipeline can read.
    if !ctx.displays() || !crate::spatial::at_terminal() {
        return false;
    }
    match map_mode().as_str() {
        "text" => false,
        // The user asked for the view outright, which `--plain` does not overrule; a terminal
        // that cannot be driven at all — dumb, or unknown — does (v0.7 §4.8, ADR-1176).
        "fullscreen" => crate::terminal::profile().line_editing(),
        // `auto`, and anything a future version spells that this one does not know.
        _ => !terminal_is_dumb(),
    }
}

/// Whether `spatial.map.live` asks every map to subscribe (§25.1, §47).
#[must_use]
pub fn live_by_default() -> bool {
    setting_flag("spatial.map.live")
}

/// A terminal whose output may not be repainted. `TERM=dumb` is the honest case: no cursor
/// addressing, no alternate screen, so §23.2's text map is the whole answer (§39.2). `--plain`
/// asks for the same, and the terminal capability layer answers both (v0.7 §4.8, ADR-1141); a
/// question is still asked, by number (ADR-1166).
///
/// Shared with the full-screen timeline of v0.5 §19, which asks the same question about the same
/// terminal and must not answer it a second way.
pub(crate) fn terminal_is_dumb() -> bool {
    !crate::terminal::profile().cursor_movement()
}

/// The full-screen map: draw, read a key, act, redraw (spec v0.4 §23.3).
///
/// # Errors
///
/// Whatever the providers refused with while a projection was being built. A refusal from a
/// *movement* — `back` at the start of the trail, `up` at the root — is shown in the view's
/// footer instead, because it is an answer to a key press and not a reason to close the screen.
pub async fn run_map_view(
    ctx: &Invocation<'_>,
    session: &mut SpatialSessionState,
    pins: Option<&crate::spatial::PinStore>,
    center: SpatialId,
    request: MapRequest,
    live: bool,
    now: Timestamp,
) -> Result<(), ErrorValue> {
    let charset = crate::sink::map_charset();
    let mut request = request;
    let mut center = center;
    let keymap = configured_keymap();

    // The surface — the terminal through a full-screen lease, or a host's slot — is taken
    // *before* the opening projection, and a frame is presented before it too. v0.4 §34 requires
    // the shell to "remain interactive and progressively update rather than block
    // unnecessarily", and v0.4.1 §33.1 makes time to first useful result a first-class target;
    // projecting COMPUTE on a busy host takes about a second, and doing it with the terminal
    // still cooked meant no frame, no key read and nothing on the screen for the whole of it
    // (issue #20, ADR-0493).
    let mut surface = ono_view_host::open().map_err(terminal_refused)?;
    let (columns, rows) = crate::terminal::usable_view_size(surface.size());
    let mut input = Input {
        surface: &mut *surface,
        resized: None,
        closed: false,
    };

    // Keys typed while an observation was running. They are answered in order once it is done,
    // so nothing a user pressed is lost to a slow provider (ADR-0424).
    let mut waiting: VecDeque<Key> = VecDeque::new();
    let opening = opening_frame(&place_path(session, &center), columns, rows);
    let _ = input.surface.present(&opening);
    let mut painted: Vec<String> = opening;

    // The projection now runs where a key can reach it: §35.2's "the UI MAY progressively refine
    // after the first frame", with the first frame saying that the detail is still pending rather
    // than pretending the place is empty (§2.17).
    let mut record = match while_answering(
        crate::spatial::map::projection(ctx, session, &center, &request, now),
        || input.ready_key(),
        &keymap,
        &mut waiting,
    )
    .await
    {
        Awaited::Done(projected) => projected?,
        Awaited::Left => return Ok(()),
    };

    let mut view = MapView::new(&record, columns, rows, charset, keymap.clone());
    view.set_live(live, "polled");
    view.set_place(place_path(session, &center));

    // v0.5 §18.1: one live/historical model. The cursor starts wherever the session's temporal
    // coordinate is, so a `map` opened after `at 12:17` opens in the past and `N` is what brings
    // it back — the same coordinate the prompt shows, never a second one (§55.7).
    let mut cursor = crate::spatial::TemporalCursor::of(session.current_scope().clone());
    draw_temporal(&mut view, &cursor, None, columns);

    let mut refreshed = std::time::Instant::now();
    loop {
        // §25.2 forbids motion that is not a state change, and §39.4 asks that a reduced-motion
        // setting leave nothing moving. A frame identical to the one already on the screen is
        // therefore not written at all: the view is still exactly as long as the system is.
        let frame = view.frame();
        if frame != painted {
            // A changed frame is written whole, as the view always wrote it: what a reader of the
            // terminal sees after a key is the frame, never a patch of the rows that changed.
            input.surface.redraw();
            let _ = input.surface.present(&frame);
            painted = frame;
        }

        // A key typed while an observation was running is answered before the terminal is asked
        // for a new one, so the view acts in the order the user typed (ADR-0424).
        let key = match waiting.pop_front() {
            Some(waited) => waited,
            None => {
                let patience = if view.is_live() { LIVE_TICK } else { IDLE_TICK };
                let event = input.next_event(patience).map_err(terminal_refused)?;

                let Some(event) = event else {
                    // A live view has a second reason to redraw: the machine changed. §25.1 allows an
                    // explicit polling source where no event stream exists, and §25.3 makes the view say
                    // so — the freshness word beside the heading is `polled`, never `event driven`.
                    //
                    // v0.5 §18.2: a paused or rewound view does not take that reason. Its cursor
                    // is somewhere the providers cannot answer about, so advancing it would be
                    // the current topology under an old timestamp §55.2 prohibits. The providers
                    // and the recorder keep running; this loop simply stops asking them.
                    if view.is_live()
                        && !cursor.is_paused()
                        && !cursor.is_historical()
                        && refreshed.elapsed() >= LIVE_INTERVAL
                    {
                        record = match redraw(
                            ctx,
                            session,
                            &mut view,
                            &center,
                            &request,
                            record,
                            Ui {
                                charset,
                                keymap: &keymap,
                                waiting: &mut waiting,
                                input: &mut input,
                            },
                        )
                        .await
                        {
                            Awaited::Done(drawn) => drawn,
                            Awaited::Left => return Ok(()),
                        };
                        refreshed = std::time::Instant::now();
                    }
                    continue;
                };

                let press = match event {
                    HostEvent::Resize(columns, rows) => {
                        let (columns, rows) = (usize::from(columns), usize::from(rows));
                        // §43.4: a resize preserves the current place and the focus. Neither is touched
                        // here; only the width the projection is drawn at and the viewport are (§39.3).
                        // v0.5 §18: a resize changes the width and nothing semantic. A rewound
                        // view therefore redraws the same instant at the new size rather than
                        // asking the providers what is there now.
                        if cursor.is_historical()
                            && let Ok(Some(world)) = cursor.world()
                        {
                            {
                                let budget = session.preferences().map_node_budget;
                                let map = world.map(&center, &request, budget);
                                if let Ok(drawn) =
                                    crate::spatial::map::historical_record_of(&world, &map)
                                {
                                    record = drawn;
                                }
                                view.set_place(place_path(session, &center));
                                view.resize(&record, columns, rows, charset);
                                draw_temporal(&mut view, &cursor, Some(&world), columns);
                                continue;
                            }
                        }
                        let at = Timestamp::now();
                        let observed = while_answering(
                            crate::spatial::map::projection(ctx, session, &center, &request, at),
                            || input.ready_key(),
                            &keymap,
                            &mut waiting,
                        )
                        .await;
                        match observed {
                            Awaited::Done(drawn) => record = drawn.unwrap_or(record),
                            Awaited::Left => return Ok(()),
                        }
                        view.set_place(place_path(session, &center));
                        view.resize(&record, columns, rows, charset);
                        draw_temporal(&mut view, &cursor, None, columns);
                        continue;
                    }
                    HostEvent::Key(press) => press,
                    // Focus changes nothing the map draws; a host closing the view closes it as
                    // Esc would, keeping the place (v0.8 §4.3).
                    HostEvent::Focus(_) => continue,
                    HostEvent::Close => return Ok(()),
                };
                let Some(key) = translate(press) else {
                    continue;
                };
                key
            }
        };

        match view.apply(key) {
            Effect::Stay => {}
            Effect::Close => return Ok(()),
            Effect::Enter(node) => {
                match SpatialId::parse(&node) {
                    Some(id) => {
                        enter(session, &id, Timestamp::now());
                        center = id;
                        // A movement starts the view again at the new place, exactly as typing
                        // `map` there would: the clusters the old place had expanded and the
                        // node the old map focused are answers to a question nobody is asking
                        // any more.
                        request = MapRequest::new();
                    }
                    // A cluster stands for objects rather than being one, so Enter on a cluster
                    // draws what it stood for. §8.3: "expansion is a view action", and this is
                    // the view; the place does not move.
                    None => request = request.clone().expand(vec![node]),
                }
                record = match redraw(
                    ctx,
                    session,
                    &mut view,
                    &center,
                    &request,
                    record,
                    Ui {
                        charset,
                        keymap: &keymap,
                        waiting: &mut waiting,
                        input: &mut input,
                    },
                )
                .await
                {
                    Awaited::Done(drawn) => drawn,
                    Awaited::Left => return Ok(()),
                };
            }
            Effect::Follow { relation, node } => match SpatialId::parse(&node) {
                Some(there) => {
                    follow(session, &relation, &there, Timestamp::now());
                    center = there;
                    request = MapRequest::new();
                    record = match redraw(
                        ctx,
                        session,
                        &mut view,
                        &center,
                        &request,
                        record,
                        Ui {
                            charset,
                            keymap: &keymap,
                            waiting: &mut waiting,
                            input: &mut input,
                        },
                    )
                    .await
                    {
                        Awaited::Done(drawn) => drawn,
                        Awaited::Left => return Ok(()),
                    };
                }
                None => view.say("that edge points at a cluster, not at one place"),
            },
            effect @ (Effect::Back | Effect::Up | Effect::Home) => {
                let at = Timestamp::now();
                let moved = match effect {
                    Effect::Back => crate::spatial::movement::go_back(session, at),
                    Effect::Up => crate::spatial::movement::go_up(session, at),
                    _ => {
                        crate::spatial::commands::go_home(session, at);
                        Ok(())
                    }
                };
                match moved {
                    Ok(()) => {
                        center = session.current_place().clone();
                        request = MapRequest::new();
                        record = match redraw(
                            ctx,
                            session,
                            &mut view,
                            &center,
                            &request,
                            record,
                            Ui {
                                charset,
                                keymap: &keymap,
                                waiting: &mut waiting,
                                input: &mut input,
                            },
                        )
                        .await
                        {
                            Awaited::Done(drawn) => drawn,
                            Awaited::Left => return Ok(()),
                        };
                    }
                    // A refusal from a movement is an answer to a key press, not a reason to
                    // take the screen away: `back` at the start of the trail says so and stays.
                    Err(error) => view.say(error.message().to_owned()),
                }
            }
            Effect::Refresh => {
                record = match redraw(
                    ctx,
                    session,
                    &mut view,
                    &center,
                    &request,
                    record,
                    Ui {
                        charset,
                        keymap: &keymap,
                        waiting: &mut waiting,
                        input: &mut input,
                    },
                )
                .await
                {
                    Awaited::Done(drawn) => drawn,
                    Awaited::Left => return Ok(()),
                };
            }
            Effect::ToggleLive => {
                let live = !view.is_live();
                view.set_live(live, "polled");
                refreshed = std::time::Instant::now();
            }
            Effect::Zoom(level) => {
                request = request.clone().zoom(level);
                record = match redraw(
                    ctx,
                    session,
                    &mut view,
                    &center,
                    &request,
                    record,
                    Ui {
                        charset,
                        keymap: &keymap,
                        waiting: &mut waiting,
                        input: &mut input,
                    },
                )
                .await
                {
                    Awaited::Done(drawn) => drawn,
                    Awaited::Left => return Ok(()),
                };
            }
            Effect::Inspect(node) => view.show_detail(detail(session, &node)),
            // §23.3: "search visible/global map". The view searched what it drew; what it did
            // not draw is `find place`'s to search, and the answer is shown over the map — a
            // view action, which moves nothing (§23.4, ADR-0984).
            Effect::SearchBeyond(text) => {
                let scope = std::sync::Arc::clone(ctx.scope());
                let found = crate::spatial::find::named(
                    ctx.providers(),
                    session,
                    &scope,
                    &text,
                    Timestamp::now(),
                )
                .await;
                match found {
                    Ok(places) if places.is_empty() => {
                        view.say(format!("nothing here or beyond the map matches `{text}`"));
                    }
                    Ok(places) => view.show_detail(beyond(&text, &places)),
                    Err(error) => view.say(error.message().to_owned()),
                }
            }
            Effect::Pin(node) => {
                let said = pin(pins, session, &node, Timestamp::now());
                view.say(said);
            }
            // v0.5 §18.2: pausing freezes the view's cursor and nothing else. No provider is
            // stopped here, no subscription is cancelled and the recorder is not touched — the
            // live refresh below simply stops moving the instant the view is drawn at.
            Effect::PauseCursor => {
                cursor.toggle_pause(Timestamp::now());
                let said = if cursor.is_paused() {
                    "the view is paused; the providers, the recorder and the machine are not"
                } else {
                    "the view is following the present again"
                };
                view.say(said);
                record = match temporal_redraw(
                    ctx,
                    session,
                    &mut view,
                    &cursor,
                    &center,
                    &request,
                    record,
                    columns,
                    &keymap,
                    &mut waiting,
                    &mut input,
                )
                .await
                {
                    Awaited::Done(drawn) => drawn,
                    Awaited::Left => return Ok(()),
                };
            }
            effect @ (Effect::StepPrevious | Effect::StepNext) => {
                let forward = effect == Effect::StepNext;
                let neighbours = neighbours_of(session, &center);
                match cursor.step(&center, neighbours, forward, Timestamp::now()) {
                    Ok(Some(event)) => view.say(format!(
                        "{} — {}",
                        event.kind.as_str(),
                        event
                            .subject
                            .as_ref()
                            .map_or_else(|| "—".to_owned(), |subject| subject.label().to_owned())
                    )),
                    // §18.5: no frame is invented between supported states, so a step with
                    // nothing to step to moves nothing and says so.
                    Ok(None) => view.say(if cursor.has_evidence() {
                        "no significant event that way in the window this view can reach"
                    } else {
                        "this session has recorded no events, so there is nothing to step through"
                    }),
                    Err(error) => view.say(error.message().to_owned()),
                }
                record = match temporal_redraw(
                    ctx,
                    session,
                    &mut view,
                    &cursor,
                    &center,
                    &request,
                    record,
                    columns,
                    &keymap,
                    &mut waiting,
                    &mut input,
                )
                .await
                {
                    Awaited::Done(drawn) => drawn,
                    Awaited::Left => return Ok(()),
                };
            }
            Effect::Nudge(seconds) => {
                cursor.nudge(seconds, Timestamp::now());
                record = match temporal_redraw(
                    ctx,
                    session,
                    &mut view,
                    &cursor,
                    &center,
                    &request,
                    record,
                    columns,
                    &keymap,
                    &mut waiting,
                    &mut input,
                )
                .await
                {
                    Awaited::Done(drawn) => drawn,
                    Awaited::Left => return Ok(()),
                };
            }
            // §18.7: `N` returns the cursor to now and briefly summarises what accumulated,
            // through the canonical `changes` engine rather than a second comparison.
            Effect::ReturnToNow => {
                let now = Timestamp::now();
                match cursor.return_to_now(now) {
                    Ok(changed) if changed.is_empty() => view.say("returned to now"),
                    Ok(changed) => view.show_detail(returned_frame(&changed, columns)),
                    Err(error) => view.say(error.message().to_owned()),
                }
                record = match temporal_redraw(
                    ctx,
                    session,
                    &mut view,
                    &cursor,
                    &center,
                    &request,
                    record,
                    columns,
                    &keymap,
                    &mut waiting,
                    &mut input,
                )
                .await
                {
                    Awaited::Done(drawn) => drawn,
                    Awaited::Left => return Ok(()),
                };
            }
            Effect::ChangesToNow => match cursor.changes_to_now(Timestamp::now()) {
                Ok(changed) if changed.is_empty() => {
                    view.say("nothing the ledger holds changed between the cursor and now");
                }
                Ok(changed) => view.show_detail(returned_frame(&changed, columns)),
                Err(error) => view.say(error.message().to_owned()),
            },
            // §19.1: `T` opens the full-screen timeline at the cursor. It draws on the map's
            // surface and hands it back, so the map's lease stays held and the frame is drawn
            // again whole when it returns.
            Effect::OpenTimeline => {
                if let Err(error) =
                    open_timeline(&mut *input.surface, session, &center, &cursor).await
                {
                    view.say(error.message().to_owned());
                }
                input.surface.redraw();
                painted = Vec::new();
            }
        }
    }
}

/// Opens the full-screen timeline of v0.5 §19 at the cursor's instant (§18.3, §19.1).
///
/// The window is the one `timeline` itself would answer for this place — the same
/// [`ono_temporal_query::timeline::TimelineRequest`], built from the horizon of §11.3 — and the
/// coordinate is the cursor's, spelled and resolved through the one function `at` and `--at` both
/// use, because §4.5 forbids a second historical code path (ADR-0781).
///
/// The timeline draws on the map's surface rather than opening one of its own: the map already
/// holds the terminal's lease, and the lease refuses a second owner (v0.8 §5.6, ADR-1451).
async fn open_timeline(
    surface: &mut dyn Surface,
    session: &SpatialSessionState,
    center: &SpatialId,
    cursor: &crate::spatial::TemporalCursor,
) -> Result<(), ErrorValue> {
    let scope = session.current_scope().clone();
    let horizon = if center == &ono_spatial_core::space::root().spatial_id_in(Some(&scope)) {
        // §11.3: at the root place a timeline is high-significance events and this session's own
        // actions, rather than every event from every object.
        ono_temporal_query::relevance::Horizon::at_root(scope)
    } else {
        let neighbours = ono_spatial_query::resolve::parent_of(session.index(), center)
            .into_iter()
            .collect();
        ono_temporal_query::relevance::Horizon::at_place(scope, center.clone(), neighbours)
    };
    let request = ono_temporal_query::timeline::TimelineRequest::new(horizon)
        .labelled(&place_path(session, center));

    // §18.3: the timeline opens *at the cursor*. A cursor following the present has no instant of
    // its own, and the session's coordinate is then what the window is read at (§11.8).
    let context = match cursor.at() {
        Some(at) => {
            let spelling = at.to_string();
            let now = Timestamp::now();
            let state = crate::temporal::session::temporal_session().await;
            std::sync::Arc::new(crate::temporal::coordinate::resolve(
                &state, &spelling, now,
            )?)
        }
        None => crate::temporal::session::coordinate(),
    };
    crate::temporal::views::timeline_view::drive(surface, request, context).await
}

/// The places around `center` this session knows, as the stepper's horizon (§18.4, §11.3).
fn neighbours_of(session: &SpatialSessionState, center: &SpatialId) -> Vec<SpatialId> {
    session
        .index()
        .get(center)
        .map(|entry| {
            entry
                .edges()
                .iter()
                .filter_map(|edge| edge.other_end(center).cloned())
                .collect()
        })
        .unwrap_or_default()
}

/// §18.7's summary as an overlay the next key press dismisses.
fn returned_frame(
    changed: &[ono_temporal_query::changes::TemporalChange],
    width: usize,
) -> Vec<String> {
    let mut lines = crate::spatial::TemporalCursor::summary_lines(changed, width.saturating_sub(2));
    lines.push(String::new());
    lines.push("  any key returns to the map".to_owned());
    lines
}

/// Puts the cursor's marker and, where it is standing in one, its gap on the view (§18.2, §18.6).
fn draw_temporal(
    view: &mut MapView,
    cursor: &crate::spatial::TemporalCursor,
    world: Option<&crate::spatial::HistoricalWorld>,
    width: usize,
) {
    view.set_temporal(cursor.marker());
    let gap = world
        .and_then(|world| cursor.gap_in(world))
        .map(|gap| crate::spatial::TemporalCursor::gap_frame(gap, width.saturating_sub(2)));
    view.set_gap(gap);
}

/// Redraws at the cursor's instant: the historical world where it is in the past, the providers
/// where it is in the present (v0.5 §18.1, §14.2).
///
/// One view, two worlds. A paused or rewound view never asks a provider what is there *now* —
/// that is §55.2's prohibited "today's graph with an old timestamp" — and a view following the
/// present never reconstructs.
#[expect(
    clippy::too_many_arguments,
    reason = "the redraw needs everything the loop holds; the alternative is a struct that exists only to be destructured"
)]
async fn temporal_redraw(
    ctx: &Invocation<'_>,
    session: &mut SpatialSessionState,
    view: &mut MapView,
    cursor: &crate::spatial::TemporalCursor,
    center: &SpatialId,
    request: &MapRequest,
    previous: ono_value::RecordValue,
    columns: usize,
    keymap: &Keymap,
    waiting: &mut VecDeque<Key>,
    input: &mut Input<'_>,
) -> Awaited<ono_value::RecordValue> {
    if cursor.is_historical() {
        let drawn = match cursor.world() {
            Ok(Some(world)) => {
                let budget = session.preferences().map_node_budget;
                let map = world.map(center, request, budget);
                match crate::spatial::map::historical_record_of(&world, &map) {
                    Ok(record) => {
                        draw_temporal(view, cursor, Some(&world), columns);
                        view.redraw(&record, crate::sink::map_charset());
                        return Awaited::Done(record);
                    }
                    Err(error) => {
                        view.say(error.message().to_owned());
                        previous
                    }
                }
            }
            Ok(None) => previous,
            Err(error) => {
                view.say(error.message().to_owned());
                previous
            }
        };
        draw_temporal(view, cursor, None, columns);
        return Awaited::Done(drawn);
    }
    draw_temporal(view, cursor, None, columns);
    redraw(
        ctx,
        session,
        view,
        center,
        request,
        previous,
        Ui {
            charset: crate::sink::map_charset(),
            keymap,
            waiting,
            input,
        },
    )
    .await
}

/// Projects the map again and hands it to the view, keeping the old drawing where the providers
/// refused: a view that blanked because one answer was late would be lying about the system.
async fn redraw(
    ctx: &Invocation<'_>,
    session: &mut SpatialSessionState,
    view: &mut MapView,
    center: &SpatialId,
    request: &MapRequest,
    previous: ono_value::RecordValue,
    ui: Ui<'_, '_>,
) -> Awaited<ono_value::RecordValue> {
    let at = Timestamp::now();
    let input = ui.input;
    let observed = while_answering(
        crate::spatial::map::projection(ctx, session, center, request, at),
        || input.ready_key(),
        ui.keymap,
        ui.waiting,
    )
    .await;
    let Awaited::Done(observed) = observed else {
        return Awaited::Left;
    };
    let record = match observed {
        Ok(record) => record,
        Err(error) => {
            view.say(error.message().to_owned());
            previous
        }
    };
    view.set_place(place_path(session, center));
    view.redraw(&record, ui.charset);
    Awaited::Done(record)
}

/// Where the view is, as §21.2 spells a place: `local`, `local/compute`, `local/process/nginx`.
fn place_path(session: &SpatialSessionState, center: &SpatialId) -> String {
    ono_spatial_query::resolve::concise_path(session.index(), center)
}

/// A terminal that refused to be driven at all.
fn terminal_refused(error: std::io::Error) -> ErrorValue {
    ErrorValue::new(
        ErrorCode::SpatialUnsupported,
        format!("this terminal cannot show a full-screen map: {error}"),
    )
    .with_help("`map --json` and the text map need no terminal at all (spec v0.4 §23.2, §29.1)")
}

/// Records the movement `Enter` made, exactly as the `enter` command records it (§20.1).
fn enter(session: &mut SpatialSessionState, there: &SpatialId, now: Timestamp) {
    let here = session.current_place().clone();
    if &here != there {
        session.trail_mut().record(NavigationStep::new(
            now,
            here,
            there.clone(),
            Movement::Enter,
        ));
    }
}

/// Records the traversal `f` made, as `follow` records it (§6.4, §20.1).
///
/// The selected edge is one drawn edge, so §23.3's "when unambiguous" holds by construction:
/// there is exactly one relation and exactly one far end, and both travel with the step.
fn follow(session: &mut SpatialSessionState, relation: &str, there: &SpatialId, now: Timestamp) {
    let here = session.current_place().clone();
    if &here == there {
        return;
    }
    let mut step = NavigationStep::new(now, here, there.clone(), Movement::Follow)
        .spelled(relation.to_owned());
    if let Some(spec) = ono_spatial_core::relation::spec(relation) {
        step = step.along(spec.relation_type());
    }
    session.trail_mut().record(step);
}

/// Everything this session knows about a node, for the `i` overlay (§6.1's `inspect`).
/// How many places found beyond the map are listed over it.
const BEYOND_LISTED: usize = 12;

/// What a search found beyond the drawn map: each place, what it is and where it sits, and the
/// command that goes there (§23.3, §23.4).
fn beyond(text: &str, places: &[ono_spatial_query::FoundPlace]) -> Vec<String> {
    let mut lines = vec![format!("  `{text}` beyond the map"), String::new()];
    for place in places.iter().take(BEYOND_LISTED) {
        lines.push(format!(
            "  {:<28} {:<12} {}",
            place.name(),
            place.object_type().as_str().to_ascii_lowercase(),
            place.place_path()
        ));
    }
    if places.len() > BEYOND_LISTED {
        lines.push(format!(
            "  + {} more — `find place {text}` lists them",
            places.len() - BEYOND_LISTED
        ));
    }
    lines.push(String::new());
    lines.push("  `jump <name>` goes to one; searching moves nothing".to_owned());
    lines
}

fn detail(session: &SpatialSessionState, node: &str) -> Vec<String> {
    let Some(id) = SpatialId::parse(node) else {
        return vec!["  a cluster stands for many objects; expand it to inspect one".to_owned()];
    };
    if let Some(space) = ono_spatial_query::resolve::space_of(&id) {
        return vec![
            format!("  {}", space.label),
            String::new(),
            format!("  holds     {}", space.object_type.as_str()),
            format!(
                "  path      {}",
                ono_spatial_query::resolve::place_path(session.index(), &id)
            ),
            String::new(),
            "  a canonical space: declared geography, not an observed object".to_owned(),
        ];
    }
    let Some(entry) = session.index().get(&id) else {
        return vec!["  this session no longer knows that place".to_owned()];
    };
    let object = entry.object();
    let mut lines = vec![
        format!("  {}", object.display_name()),
        String::new(),
        format!("  type      {}", object.object_type().as_str()),
        format!("  id        {id}"),
        format!(
            "  path      {}",
            ono_spatial_query::resolve::place_path(session.index(), &id)
        ),
        format!("  scope     {}", object.scope()),
        format!("  provider  {}", object.provenance().provider()),
    ];
    let edges = entry.edges();
    if !edges.is_empty() {
        lines.push(String::new());
        lines.push("  relations".to_owned());
        for edge in edges {
            lines.push(format!(
                "    {:<16} {}",
                edge.relation().as_str(),
                edge.confidence().as_str()
            ));
        }
    }
    lines.push(String::new());
    lines.push("  any key returns to the map".to_owned());
    lines
}

/// Pins or unpins the focused place from inside the view (§20.4, §26.4, §23.3's `p`).
fn pin(
    store: Option<&crate::spatial::PinStore>,
    session: &mut SpatialSessionState,
    node: &str,
    now: Timestamp,
) -> String {
    let Some(id) = SpatialId::parse(node) else {
        return "a cluster stands for many objects, so it is not a place to pin".to_owned();
    };
    let Some(store) = store else {
        return "this session has no state directory, so a pin could not outlive it".to_owned();
    };
    match crate::spatial::pins::toggle_pin(store, session, &id, now) {
        Ok(said) => said,
        Err(error) => error.message().to_owned(),
    }
}

/// The key bindings in force: §23.3's table, with whatever the user rebound (§23.3's last line).
fn configured_keymap() -> Keymap {
    let mut keymap = Keymap::default_bindings();
    if let Some(overrides) = setting_text("spatial.map.keys")
        && !overrides.trim().is_empty()
        && let Err(problem) = keymap.apply_overrides(&overrides)
    {
        ono_core::diagnostic!(
            "{}: spatial.map.keys — {}; the default bindings are in force",
            ono_core::SHORT_NAME,
            ono_render::sanitise(&problem.to_string())
        );
        return Keymap::default_bindings();
    }
    keymap
}

/// The editor's key press as the view's key.
fn translate(press: KeyPress) -> Option<Key> {
    let key = match press.code() {
        KeyCode::Char(character) if press.modifiers().has_ctrl() => {
            Key::Ctrl(character.to_ascii_lowercase())
        }
        KeyCode::Char(character) => Key::Char(character),
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Esc,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Delete | KeyCode::Insert | KeyCode::Function(_) => return None,
    };
    Some(key)
}

/// The picker §27.2 opens when a selector names several places.
///
/// Returns the candidate the user chose, or `None` when they left it — in which case the caller
/// raises the same `spatial.ambiguous_selector` a script would have got, because a picker that
/// was dismissed answered nothing.
pub fn pick(selector: &str, candidates: &[Candidate]) -> Option<usize> {
    // In the Deck the terminal is the host's: the picker is a view in its primary view.
    #[cfg(feature = "deck")]
    if crate::deck::output::active() {
        return pick_hosted(selector, candidates);
    }
    let mut chosen = 0usize;
    let _lease = ono_editor::lease::Lease::acquire(ono_editor::lease::Mode::inline()).ok()?;
    let mut out = std::io::stdout();
    loop {
        draw_picker(&mut out, selector, candidates, chosen);
        let press = ono_editor::read_key().ok()?;
        match press.code() {
            KeyCode::Char('c') if press.modifiers().has_ctrl() => {
                clear_picker(&mut out, candidates.len() + 2);
                return None;
            }
            KeyCode::Esc => {
                clear_picker(&mut out, candidates.len() + 2);
                return None;
            }
            KeyCode::Enter => {
                clear_picker(&mut out, candidates.len() + 2);
                return Some(chosen);
            }
            KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => {
                chosen = (chosen + 1).min(candidates.len().saturating_sub(1));
            }
            KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => {
                chosen = chosen.saturating_sub(1);
            }
            _ => {}
        }
    }
}

/// The picker of a terminal whose output may not be repainted (ADR-1166): the candidates once,
/// numbered from 1, each with the row the picker shows, then one line read through the terminal's
/// own line discipline. A number in range chooses; an empty line, anything else, Ctrl-C or the end
/// of input keeps the selector unresolved, as Esc does in the picker.
pub fn pick_by_number(selector: &str, candidates: &[Candidate]) -> Option<usize> {
    use std::io::Write;
    let mut out = std::io::stdout();
    let _ = writeln!(
        out,
        "`{}` names {} places — type a number to go, Enter to stay",
        ono_render::sanitise(selector),
        candidates.len()
    );
    for (index, candidate) in candidates.iter().enumerate() {
        let _ = writeln!(
            out,
            "{:>3} {}",
            index + 1,
            ono_render::sanitise(&candidate.row())
        );
    }
    let _ = write!(out, "choose 1-{}: ", candidates.len());
    let _ = out.flush();
    let line = match crate::repl::read_terminal_line(&mut std::io::stdin().lock()) {
        crate::repl::TerminalLine::Line(line) => line,
        crate::repl::TerminalLine::Interrupted | crate::repl::TerminalLine::End => {
            let _ = writeln!(out);
            return None;
        }
    };
    line.trim()
        .parse::<usize>()
        .ok()
        .filter(|chosen| (1..=candidates.len()).contains(chosen))
        .map(|chosen| chosen - 1)
}

/// Draws the picker where it stands, over its own previous drawing.
fn draw_picker(out: &mut std::io::Stdout, selector: &str, candidates: &[Candidate], chosen: usize) {
    use std::io::Write;
    let rows: Vec<String> = candidates.iter().map(Candidate::row).collect();
    let height = crate::terminal::profile()
        .height()
        .unwrap_or(ono_render::ASSUMED_HEIGHT);
    let _ = out.write_all(picker_screen(selector, &rows, chosen, height).as_bytes());
    let _ = out.flush();
}

/// The bytes of one picker frame: the question, a row per candidate, and the way back up.
///
/// The selector was typed and every row is a place's name — data the machine was given — so both
/// pass the one sanitisation boundary; the only control sequences in the frame are the picker's
/// own (v0.7 §32.1, §32.2, ADR-1149).
///
/// The frame is bounded by the terminal's `height` as the guidance region is (v0.7 §9.5, §47
/// "Height"; ADR-1186, ADR-1232): at most half the screen, so the line that asked and the screen
/// above it stay where they are. Where the candidates do not fit, a window of them around the
/// chosen one is drawn, with a line saying which of how many it shows.
fn picker_screen(selector: &str, rows: &[String], chosen: usize, height: usize) -> String {
    let lines = picker_lines(selector, rows, chosen, height);
    let mut screen = String::from(ERASE_FROM_HERE);
    for line in &lines {
        screen.push_str(line);
        screen.push_str("\r\n");
    }
    // Back to the first line of the drawing, so the next frame paints over this one.
    screen.push_str(&format!("\x1b[{}A\r", lines.len()));
    screen
}

/// The picker's lines: the question, the candidates — windowed around the chosen one when they
/// do not fit half of `height` — and, when windowed, which of them are shown.
fn picker_lines(selector: &str, rows: &[String], chosen: usize, height: usize) -> Vec<String> {
    let mut lines = vec![format!(
        "`{}` names {} places — Up/Down to choose, Enter to go, Esc to stay",
        ono_render::sanitise(selector),
        rows.len()
    )];
    // The question and, when windowed, the line that says so take two of the frame's lines.
    let frame = (height / 2).max(3);
    let (first, shown) = if rows.len() < frame {
        (0, rows.len())
    } else {
        let room = frame.saturating_sub(2).max(1);
        let first = chosen
            .saturating_sub(room - 1)
            .min(rows.len().saturating_sub(room));
        (first, room)
    };
    for (index, row) in rows.iter().enumerate().skip(first).take(shown) {
        // §39.1: the focused item must be legible without colour, so the cursor is a character.
        let cursor = if index == chosen { '>' } else { ' ' };
        lines.push(format!("{cursor} {}", ono_render::sanitise(row)));
    }
    if shown < rows.len() {
        lines.push(format!(
            "  {}-{} of {}",
            first + 1,
            first + shown,
            rows.len()
        ));
    }
    lines
}

/// The picker as a view the Deck hosts in its primary view (v0.8 §25.1, §39.2): the same lines
/// and keys, drawn on the host's surface instead of below the prompt.
#[cfg(feature = "deck")]
fn pick_hosted(selector: &str, candidates: &[Candidate]) -> Option<usize> {
    let mut surface = ono_view_host::open().ok()?;
    let rows: Vec<String> = candidates.iter().map(Candidate::row).collect();
    let mut chosen = 0usize;
    loop {
        let height = usize::from(surface.size().1).saturating_mul(2);
        surface
            .present(&picker_lines(selector, &rows, chosen, height))
            .ok()?;
        let press = match surface
            .next_event(std::time::Duration::from_millis(200))
            .ok()?
        {
            Some(ono_view_host::HostEvent::Key(press)) => press,
            Some(ono_view_host::HostEvent::Close) => return None,
            _ => continue,
        };
        match press.code() {
            KeyCode::Char('c') if press.modifiers().has_ctrl() => return None,
            KeyCode::Esc => return None,
            KeyCode::Enter => return Some(chosen),
            KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => {
                chosen = (chosen + 1).min(candidates.len().saturating_sub(1));
            }
            KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => {
                chosen = chosen.saturating_sub(1);
            }
            _ => {}
        }
    }
}

/// Erases the row the cursor stands on and everything below it, and returns to its first column.
///
/// The row is erased as a line and what is below it from the row's second column: an erase to the
/// end of the screen that starts at the screen's home position is, to tmux (`scroll-on-clear`), a
/// whole-screen clear whose screen it moves into its history — once per frame of a picker that
/// opened on the first row, after `clear; enter <name>` (v0.7 §10.4; ADR-1281).
const ERASE_FROM_HERE: &str = "\r\x1b[2K\x1b[2G\x1b[J\r";

/// Wipes the picker off the screen once it has answered.
fn clear_picker(out: &mut std::io::Stdout, _rows: usize) {
    use std::io::Write;
    let _ = out.write_all(ERASE_FROM_HERE.as_bytes());
    let _ = out.flush();
}

fn map_mode() -> String {
    setting_text("spatial.map.mode").unwrap_or_else(|| "auto".to_owned())
}

/// Reads a `spatial.*` setting the session recorded before the first spatial command ran (§47).
fn setting_text(key: &str) -> Option<String> {
    crate::spatial::session::configured_text(key)
}

fn setting_flag(key: &str) -> bool {
    crate::spatial::session::configured_flag(key)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test states its preconditions directly (AGENTS.md section 16)"
    )]

    use super::*;

    #[test]
    fn should_draw_hostile_place_names_and_a_hostile_selector_inert_in_the_picker() {
        // audit render-path.md S3: the picker wrote place names and the typed selector raw.
        let rows = vec![
            "nginx\u{1b}]0;pwned\u{7}   service".to_owned(),
            "evil\u{202e}gpj\u{9b}2J   file".to_owned(),
        ];
        let screen = picker_screen("ng\u{1b}[31m", &rows, 0, 24);
        let own: Vec<&str> = vec!["\r\x1b[2K\x1b[2G\x1b[J\r", "\x1b[3A\r"];
        let mut rest = screen.clone();
        for sequence in own {
            rest = rest.replacen(sequence, "", 1);
        }
        assert!(
            !rest
                .chars()
                .any(|c| (c.is_control() && c != '\r' && c != '\n') || c == '\u{202e}'),
            "only the picker's own sequences may reach the terminal: {screen:?}"
        );
        assert!(
            rest.contains("nginx\\u{1b}]0;pwned"),
            "and the name stays visible: {rest:?}"
        );
    }

    /// v0.4 §34: a slow provider may not cost the user the key that gets them out. Without the
    /// race this never returns, which is what the timeout turns into a failure rather than a hang.
    #[tokio::test]
    async fn should_leave_the_view_when_the_closing_key_arrives_while_work_is_still_running() {
        let keymap = Keymap::default_bindings();
        let mut pressed = false;
        let answered = tokio::time::timeout(
            Duration::from_secs(2),
            while_answering(
                std::future::pending::<u8>(),
                || {
                    if pressed {
                        return None;
                    }
                    pressed = true;
                    Some(Key::Esc)
                },
                &keymap,
                &mut VecDeque::new(),
            ),
        )
        .await;
        assert_eq!(
            answered,
            Ok(Awaited::Left),
            "Esc must close a view whose observation never finishes"
        );
    }

    #[tokio::test]
    async fn should_answer_with_the_work_when_no_key_interrupts_it() {
        let keymap = Keymap::default_bindings();
        assert_eq!(
            while_answering(async { 7_u8 }, || None, &keymap, &mut VecDeque::new()).await,
            Awaited::Done(7)
        );
    }

    #[tokio::test]
    async fn should_not_let_leaving_overtake_a_key_the_user_pressed_first() {
        // `Enter`, `Backspace`, `Esc` typed without pausing: the map goes back and *then* closes.
        // Closing first would drop the movement the user asked for (v0.4 §43.4).
        let keymap = Keymap::default_bindings();
        let mut typed = [Key::Backspace, Key::Esc].into_iter();
        let mut waiting = VecDeque::new();
        let work = async {
            tokio::time::sleep(Duration::from_millis(120)).await;
            1_u8
        };
        assert_eq!(
            while_answering(work, || typed.next(), &keymap, &mut waiting).await,
            Awaited::Done(1)
        );
        assert_eq!(
            waiting.into_iter().collect::<Vec<_>>(),
            vec![Key::Backspace, Key::Esc]
        );
    }

    #[tokio::test]
    async fn should_keep_a_key_that_does_not_close_the_view_for_the_loop_to_answer() {
        // Typing `Enter` and then `Backspace` without pausing means both. The observation the
        // first one started must not swallow the second: it waits, in the order it was typed.
        let keymap = Keymap::default_bindings();
        let mut typed = [Key::Enter, Key::Backspace].into_iter();
        let mut waiting = VecDeque::new();
        let work = async {
            tokio::time::sleep(Duration::from_millis(120)).await;
            3_u8
        };
        assert_eq!(
            while_answering(work, || typed.next(), &keymap, &mut waiting).await,
            Awaited::Done(3)
        );
        assert_eq!(
            waiting.into_iter().collect::<Vec<_>>(),
            vec![Key::Enter, Key::Backspace],
            "a key pressed during an observation is answered after it, not lost"
        );
    }

    #[test]
    fn should_cut_the_opening_frame_in_cells_and_mark_the_cut() {
        // FINAL-ARC N4: the map's opening frame cut the place name to `width` characters, with
        // no marker and no display width — a wide name overran a narrow terminal, and a cut one
        // read as whole (v0.7 §15.3, §20.3).
        let frame = super::opening_frame("local/process/界界界界界界界界界界", 12, 4);
        assert!(
            frame
                .iter()
                .all(|line| ono_render::display_width(line) <= 12),
            "{frame:#?}"
        );
        assert!(
            frame[0].ends_with(ono_render::TRUNCATION_MARKER),
            "the cut is visible: {frame:#?}"
        );
    }
}
