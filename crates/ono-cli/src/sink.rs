//! Where a native pipeline's values go when nothing else consumes them.
//!
//! Spec §13.1 keeps presentation out of the language and out of providers: a pipeline carries
//! typed values, and this is the one place they become characters. Spec §4.6 decides how many:
//! a terminal gets a table, a pipe and a file get the same table with no escape sequences, and
//! nothing about the values themselves changes either way.

use std::io::Write;
#[cfg(feature = "temporal")]
use std::sync::Arc;

use ono_pipeline::{StreamEvent, ValueStream};
use ono_render::{
    Density, Layout, Node, Presentation, PresentationDescriptor, Renderer, Request, Styling, Theme,
    Token, View, ViewFamily, WidthBudget,
};
#[cfg(feature = "change")]
use ono_value::RecordValue;
use ono_value::{ErrorValue, Value};

/// Where v0.7 §5.6's fallback chain ended for one rendering (ADR-1167).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// The first rendering drew the values.
    None,
    /// The styled rendering failed, and the plain one drew the values.
    Plain,
    /// Nothing could draw the values; the result is unchanged.
    Unrendered,
}

/// What the sink decides about one run of values (v0.7 §5.8; ADR-1267): the answers
/// `inspect presentation` reports, taken from the code that makes them.
#[derive(Debug)]
pub struct Decisions {
    /// The descriptor the rendering compiles.
    pub descriptor: PresentationDescriptor,
    /// What it was compiled from beyond the values: the user's view, the command's hint.
    pub request: Request,
    /// The family that draws: the resolved view, or the built-in view a family that cannot draw
    /// these values leaves them to.
    pub drawn_as: ViewFamily,
    /// What the layout decides about the width where a built-in view draws; `None` where a domain
    /// family lays out lines of its own.
    pub budget: Option<WidthBudget>,
    /// Where the fallback chain ended when the values were drawn once, for nobody.
    pub fallback: Fallback,
}

/// The request a rendering compiles its descriptor from, and the descriptor.
struct Resolved {
    request: Request,
    descriptor: PresentationDescriptor,
    #[cfg(feature = "change")]
    timeline: Option<RecordValue>,
}

/// How wide the output is, and how much decoration it may carry.
#[derive(Debug, Clone)]
pub struct Sink {
    width: usize,
    presentation: Presentation,
    theme: Theme,
    view: Option<View>,
    max_rows: Option<usize>,
    /// Whether a person reads this destination at a terminal — what bounds a display preview
    /// (ADR-1159). Not the presentation: `--color=always` colours a pipe, and a pipe still gets
    /// every value.
    at_terminal: bool,
    /// The rich projection's glyph and density answers, where the profile's styling is rich
    /// (v0.7 §9, ADR-1171); `None` draws the plain projection.
    rich: Option<(bool, Density)>,
    /// The fields the user's pipeline last sorted by (ADR-1172).
    focus: Vec<String>,
}

impl Sink {
    /// A sink for the shell's standard output, sized and styled for whatever is on the other end:
    /// the session's presentation profile decides both (ADR-1141).
    #[must_use]
    pub fn for_stdout() -> Self {
        let profile = crate::terminal::profile();
        Self {
            width: profile.width(),
            presentation: profile.stdout(),
            theme: Theme::default(),
            view: None,
            max_rows: None,
            at_terminal: crate::terminal::capabilities().facts().stdout_is_tty,
            rich: (profile.styling() == Styling::Rich)
                .then(|| (profile.unicode(), profile.density())),
            focus: Vec::new(),
        }
    }

    /// A sink for a file, laid out at the fixed width redirected output uses.
    ///
    /// Spec §4.6 requires deterministic bytes when the destination is not a terminal, so nothing
    /// about this depends on the terminal that happens to be attached to the shell.
    #[must_use]
    pub fn for_file() -> Self {
        Self {
            width: crate::terminal::capabilities().redirected_width(),
            presentation: Presentation::Redirect,
            theme: Theme::default(),
            view: None,
            max_rows: None,
            at_terminal: false,
            rich: None,
            focus: Vec::new(),
        }
    }

    /// Paints with `theme` rather than the default one (spec §44, ADR-0332).
    #[must_use]
    pub fn with_theme(mut self, theme: &Theme) -> Self {
        self.theme = theme.clone();
        self
    }

    /// Renders in a particular view rather than letting the values choose (spec §13.6): the
    /// user's own request, which outranks every other source (v0.7 §5.5, ADR-1156).
    #[must_use]
    pub fn with_view(mut self, view: View) -> Self {
        self.view = Some(view);
        self
    }

    /// Shows at most `max_rows` rows at a terminal, and says the rest were left out of the display
    /// only; a pipe or a file gets every row (ADR-1159).
    #[must_use]
    pub fn with_max_rows(mut self, max_rows: usize) -> Self {
        self.max_rows = Some(max_rows);
        self
    }

    /// How many of `count` values a table drawn by this sink shows: all of them, or the display
    /// preview at a terminal (ADR-1159).
    #[must_use]
    pub fn preview_rows(&self, count: usize) -> usize {
        match self.max_rows {
            Some(max_rows) if self.at_terminal => count.min(max_rows),
            _ => count,
        }
    }

    /// Lays out for `width` columns rather than the terminal's: the Deck's primary view (v0.8
    /// §7.1, ADR-1455).
    #[must_use]
    pub fn with_width(mut self, width: usize) -> Self {
        self.width = width;
        self
    }

    /// Puts `fields` in focus: the keys the user's own pipeline last sorted by, which a narrow
    /// rich layout keeps after identity and safety state (v0.7 §38.2, §44.2; ADR-1172).
    #[must_use]
    pub fn with_focus(mut self, fields: Vec<String>) -> Self {
        self.focus = fields;
        self
    }

    /// The presentation this sink was built for.
    #[must_use]
    pub fn presentation(&self) -> Presentation {
        self.presentation
    }

    /// Drains `stream`, rendering its values and collecting its errors.
    ///
    /// Errors do not stop the rendering. A bulk operation reports what succeeded *and* what
    /// failed (spec §16.5), so the values that arrived are shown and the failures are returned to
    /// the caller to report and to derive a status from.
    pub async fn drain(&self, mut stream: ValueStream) -> Vec<ErrorValue> {
        let mut values = Vec::new();
        let mut failures = Vec::new();

        while let Some(event) = stream.recv().await {
            match event {
                StreamEvent::Value(value) => values.push(value),
                StreamEvent::Failure(error) => failures.push(error),
            }
        }

        self.write(&values);
        failures
    }

    /// Writes already-collected values.
    ///
    /// Rendering a table needs to know its widest cell, so a table is necessarily collected
    /// first. That is a property of tables, not of the pipeline: `to json` and the other
    /// serialising views stream, and a future in-place `watch` renderer (spec §18.3) will too.
    pub fn write(&self, values: &[Value]) {
        // In the Deck the values are drawn into the primary view rather than written to standard
        // output; the values themselves are untouched (v0.8 §7.1, ADR-1455).
        #[cfg(feature = "deck")]
        if self.at_terminal && crate::deck::output::values(self, values) {
            return;
        }
        let lines = if values.is_empty() {
            self.empty_window()
        } else {
            self.render(values)
        };
        if lines.is_empty() {
            return;
        }
        let mut out = std::io::stdout().lock();
        for line in lines {
            let _ = writeln!(out, "{line}");
        }
        let _ = out.flush();
    }

    /// What an empty result says: nothing, unless it is a `timeline` whose window held no event —
    /// then the window and its coverage, because a quiet interval is an answer and a blank line is
    /// not (v0.7 §25.1, v0.5 §11.2; ADR-1301). The window is taken, so it is said once.
    fn empty_window(&self) -> Vec<String> {
        #[cfg(feature = "temporal")]
        if let Some(window) = take_published_window() {
            return ono_temporal_render::timeline(&window, self.width, &temporal_options());
        }
        Vec::new()
    }

    /// Writes one line of presentation metadata after the rows — the retained-result footer of
    /// ADR-1196 — as the host view tree's status line (ADR-1158), and only at a terminal.
    ///
    /// It is never a column and never a value (v0.7 §6.6): a pipe, a file and a script get the
    /// rows and nothing else (ADR-1159).
    pub fn write_footer(&self, text: &str) {
        // The Deck's primary view states the result's reference in its own header.
        #[cfg(feature = "deck")]
        if crate::deck::output::active() {
            return;
        }
        if !matches!(
            self.presentation,
            Presentation::Terminal | Presentation::Plain
        ) {
            return;
        }
        let lines = Layout::new(self.width).render_nodes_styled(
            &[Node::status(text, Token::Dim)],
            &self.theme,
            self.presentation,
        );
        let mut out = std::io::stdout().lock();
        for line in lines {
            let _ = writeln!(out, "{line}");
        }
        let _ = out.flush();
    }

    /// The lines this sink would write, for a caller that sends them somewhere else.
    ///
    /// Which view family draws the values is the descriptor's answer (v0.7 §5.5, ADR-1156): the
    /// user's requested view, then the producing command's hint, then the family the schema
    /// contract names under `default_view.view` (ADR-1157), then a table. No schema id is named
    /// here; a family that cannot draw these particular values leaves them to the table.
    ///
    /// A renderer that fails does not take the command with it (v0.7 §5.6, §45.2; ADR-1167): a
    /// failing rich rendering is drawn again plain, and one that cannot be drawn at all leaves a
    /// presentation diagnostic on standard error. The command's result and status are untouched.
    #[must_use]
    pub fn render(&self, values: &[Value]) -> Vec<String> {
        let (lines, fallback) = self.render_reporting(values);
        match fallback {
            Fallback::None => {}
            Fallback::Plain => crate::report::notice(
                "presentation: the styled rendering failed, so the result is shown plain",
            ),
            Fallback::Unrendered => crate::report::notice(
                "presentation: the result could not be rendered; it is unchanged — `to json` writes it",
            ),
        }
        lines
    }

    /// What the sink decides about `values` (v0.7 §5.8; ADR-1267), by the steps [`render`] takes:
    /// the request and descriptor, the family that draws, the layout's width budget, and the
    /// fallback a rendering of them — drawn once, written nowhere, reported to nobody — took.
    ///
    /// [`render`]: Self::render
    #[must_use]
    pub fn decisions(&self, values: &[Value]) -> Decisions {
        let resolved = self.resolve(values, self.rich);
        let family = resolved.descriptor.view();
        let family_draws = isolated(|| {
            self.render_family(
                family,
                values,
                #[cfg(feature = "change")]
                resolved.timeline.clone(),
            )
            .is_some()
        })
        .unwrap_or(false);
        let (drawn_as, budget) = if family_draws {
            (family, None)
        } else {
            let builtin = family.builtin().map_or(ViewFamily::Table, ViewFamily::from);
            let budget = isolated(|| {
                self.layout_for(self.rich).budget(
                    &Renderer::new(),
                    values,
                    &resolved.descriptor,
                    &self.theme,
                    self.presentation,
                )
            });
            (builtin, budget)
        };
        let (_, fallback) = self.render_reporting(values);
        Decisions {
            descriptor: resolved.descriptor,
            request: resolved.request,
            drawn_as,
            budget,
            fallback,
        }
    }

    /// The lines `values` render as, and where §5.6's chain ended; nothing is reported here.
    fn render_reporting(&self, values: &[Value]) -> (Vec<String>, Fallback) {
        if values.is_empty() {
            return (Vec::new(), Fallback::None);
        }
        if let Some(lines) =
            isolated(|| self.render_as(values, self.presentation, self.rich, &self.theme))
        {
            return (lines, Fallback::None);
        }
        // The fallback chain of v0.7 §5.6: the rich projection, then the plain one without
        // colour, then a diagnostic (ADR-1167, ADR-1173).
        let plain = match self.presentation {
            Presentation::Terminal => Presentation::Plain,
            other => other,
        };
        if (plain != self.presentation || self.rich.is_some())
            && let Some(lines) = isolated(|| self.render_as(values, plain, None, &self.theme))
        {
            crate::presentation::trace_fallback("plain");
            return (lines, Fallback::Plain);
        }
        crate::presentation::trace_fallback("unrendered");
        (Vec::new(), Fallback::Unrendered)
    }

    /// The request the descriptor of `values` is compiled from, and the descriptor: the user's
    /// view, the producing command's hint, the user's focus and the density (v0.7 §5.5).
    fn resolve(&self, values: &[Value], rich: Option<(bool, Density)>) -> Resolved {
        let mut request = Request::new().focus(self.focus.iter().map(String::as_str));
        if let Some((_, density)) = rich {
            request = request.density(density);
        }
        if let Some(view) = self.view {
            request = request.view(ViewFamily::from(view));
        }
        // §11.4 makes `timeline` a stream of events and the renderer "only a presentation"; the
        // command published the window those events are a statement about, which is its hint
        // that they are drawn as a timeline (ADR-0778).
        #[cfg(feature = "change")]
        let timeline = timeline_view_of(values);
        #[cfg(feature = "change")]
        if timeline.is_some() {
            request = request.hint(ViewFamily::Timeline);
        }
        if let Some(fields) = hinted_fields(values) {
            request = request.hint_columns(fields.iter().map(String::as_str));
        }
        let descriptor = PresentationDescriptor::compile(values, &request);
        Resolved {
            request,
            descriptor,
            #[cfg(feature = "change")]
            timeline,
        }
    }

    /// The layout of this sink's width, in the rich or plain projection, bounded by the display
    /// preview where a person reads it.
    fn layout_for(&self, rich: Option<(bool, Density)>) -> Layout {
        let mut layout = match rich {
            Some((unicode, density)) => Layout::new(self.width).rich(unicode, density),
            None => Layout::new(self.width),
        };
        // The row limit bounds a display, and only a display (v0.7 §15.5, §27.3; ADR-1159): a
        // pipe, a file and a script get every value, because a reader there cannot scroll back to
        // ask for the rest and a truncated file would look complete.
        if let Some(max_rows) = self.max_rows
            && self.at_terminal
        {
            layout = layout.max_rows(max_rows);
        }
        layout
    }

    /// The lines `values` render as in `presentation`.
    fn render_as(
        &self,
        values: &[Value],
        presentation: Presentation,
        rich: Option<(bool, Density)>,
        theme: &Theme,
    ) -> Vec<String> {
        injected_failure(presentation == Presentation::Terminal || rich.is_some());
        let Resolved {
            descriptor,
            #[cfg(feature = "change")]
            timeline,
            ..
        } = self.resolve(values, rich);
        crate::presentation::trace_descriptor(&descriptor, values.len());
        let layout = self.layout_for(rich);
        // Either way the output is nodes of the one host view tree (ADR-1158): a domain family's
        // own lines as text, a graph as its trees, everything else as the built-in view's nodes.
        if let Some(nodes) = self.render_family(
            descriptor.view(),
            values,
            #[cfg(feature = "change")]
            timeline,
        ) {
            crate::presentation::trace_view(descriptor.view(), rich.is_some(), presentation);
            return layout.render_nodes_styled(&nodes, theme, presentation);
        }
        crate::presentation::trace_view(
            descriptor
                .view()
                .builtin()
                .map_or(ViewFamily::Table, ViewFamily::from),
            rich.is_some(),
            presentation,
        );
        // The descriptor compiled above is the one the renderer draws by (v0.7 §46.1).
        layout.render_described_styled(&Renderer::new(), values, &descriptor, theme, presentation)
    }

    /// The nodes a domain view family draws `values` as, or `None` where the family is a
    /// built-in one or cannot draw these values.
    ///
    /// Each family is presentation over a structured record its own renderer knows (spec §42.1,
    /// §13.6; v0.4 §23; v0.5 §39.3; v0.6 §39.3); which schema is drawn by which family is the
    /// contract's to say, never this function's.
    fn render_family(
        &self,
        family: ViewFamily,
        values: &[Value],
        #[cfg(feature = "change")] timeline: Option<RecordValue>,
    ) -> Option<Vec<Node>> {
        let single = match values {
            [value] => value.as_record().ok(),
            _ => None,
        };
        match family {
            // A plan renders as spec §42.1 lays it out, drawn from the record and nothing else, so
            // the text a terminal shows and the value a pipeline receives cannot drift
            // (ADR-0942). The plan quotes source text and paths a user does not control: every
            // line is neutralised before it reaches the terminal or the file (ADR-0015 T1, T9).
            ViewFamily::ExecutionPlan => {
                let [value] = values else { return None };
                single?;
                Some(vec![Node::text(
                    ono_command::render_plan(value)
                        .iter()
                        .map(|line| ono_render::sanitise(line)),
                )])
            }
            // A graph never renders as a table (spec §13.6): its record revives and draws as the
            // trees it holds, wherever it came from — a live trace, a file, a pipe.
            ViewFamily::Graph => {
                let graph = ono_graph::Graph::from_record(single?).ok()?;
                Some(vec![Node::Graph(graph.trees().to_vec())])
            }
            #[cfg(feature = "change")]
            _ => self
                .render_tier_family(family, values, single, timeline)
                .map(|lines| vec![Node::Text(lines)]),
            #[cfg(not(feature = "change"))]
            _ => None,
        }
    }

    /// The views of the spatial, change and temporal tiers (spec v0.4 §23, v0.5 §39.3, v0.6
    /// §39.3), each line with the roles its semantic words play where the view names them
    /// (v0.7 §14.6–§14.8, §25.3; ADR-1237).
    #[cfg(feature = "change")]
    fn render_tier_family(
        &self,
        family: ViewFamily,
        values: &[Value],
        single: Option<&RecordValue>,
        timeline: Option<RecordValue>,
    ) -> Option<Vec<ono_render::Cell>> {
        let plain = |lines: Vec<String>| lines.into_iter().map(ono_render::Cell::new).collect();
        let width = self.width;
        match family {
            // A place view never renders as a table (spec v0.4 §6.1, §23.1): its headings are
            // presentation over a structured object, and the renderer that knows them is
            // `ono-spatial-render`, which may not invent an exit the view did not declare (§45.4).
            ViewFamily::Place => {
                return Some(ono_spatial_render::place_view_cells_in(
                    single?,
                    width,
                    map_charset(),
                ));
            }
            // §20.2's plan view is the one that ends in `PLAN NOT EXECUTED`, which §2.1 and §62.3
            // both turn on: an operator who reads a plan and walks away has to know that nothing
            // has happened yet.
            ViewFamily::ChangePlan => {
                return Some(crate::change::render::plan_cells(single?, &[], width));
            }
            ViewFamily::RecoveryAsset if single.is_some() => {
                return Some(ono_change_render::recovery_asset_cells(
                    single?,
                    width,
                    crate::change::render::charset(),
                ));
            }
            // §13.3 renders a whole comparison at once: the classes are headings and the objects
            // are grouped under them, so a stream of `ono.temporal-change/1` is one rendering
            // rather than one per row.
            ViewFamily::Changes => {
                return Some(ono_temporal_render::changes_cells(
                    &every_change(values)?,
                    width,
                    &temporal_options(),
                ));
            }
            ViewFamily::CausalExplanation => {
                return Some(ono_temporal_render::causal_explanation_cells(
                    single?,
                    width,
                    &temporal_options(),
                ));
            }
            _ => {}
        }
        self.render_tier_lines(family, values, single, timeline)
            .map(plain)
    }

    /// The tier views that draw no roles, as lines.
    #[cfg(feature = "change")]
    fn render_tier_lines(
        &self,
        family: ViewFamily,
        values: &[Value],
        single: Option<&RecordValue>,
        timeline: Option<RecordValue>,
    ) -> Option<Vec<String>> {
        let width = self.width;
        let charset = crate::change::render::charset();
        match family {
            // Nor does a map (spec v0.4 §23.2): "Every terminal MUST have a non-fullscreen textual
            // map representation", and §39.3 makes that representation adapt to the width rather
            // than wrap — the width every view is laid out for (ADR-0979).
            ViewFamily::Map => {
                let record = single?;
                // v0.6 §21.2, §21.3: `map --plan` is the same drawing with the plan laid over it,
                // so the overlay marks the lines the map drew rather than drawing a second map.
                if let Some(overlay) = record.extra().get("ono.change/plan-overlay") {
                    let drawn = ono_spatial_render::map_lines(record, width, map_charset());
                    let pairs: Vec<(&str, Option<&str>)> = drawn
                        .iter()
                        .map(|line| (line.text(), line.node()))
                        .collect();
                    return Some(ono_change_render::plan_overlay(
                        &pairs, overlay, width, charset,
                    ));
                }
                Some(ono_spatial_render::spatial_map(
                    record,
                    width,
                    map_charset(),
                ))
            }
            ViewFamily::RecoveryPlan => {
                Some(ono_change_render::recovery_view(single?, width, charset))
            }
            ViewFamily::Impact => Some(ono_change_render::impact_block(single?, width, charset)),
            // One asset is a block; §37.5's inventory is a table over the whole stream, because
            // the question it answers — what is retained, what does it cost, when does it expire
            // — is a comparison between assets.
            ViewFamily::RecoveryAsset => Some(ono_change_render::recovery_assets(
                &every_asset(values)?,
                jiff::Timestamp::now(),
                width,
            )),
            // §11.7 obliges a timeline to draw a coverage gap inside its window: the events at
            // hand — filtered or not — are drawn against the interval they came from (ADR-0778).
            ViewFamily::Timeline => match timeline {
                Some(view) => Some(ono_temporal_render::timeline(
                    &view,
                    width,
                    &temporal_options(),
                )),
                None => Some(ono_temporal_render::timeline(
                    single?,
                    width,
                    &temporal_options(),
                )),
            },
            // The temporal views are presentation over one record each, and the options — the
            // session's UTC offset and `temporal.ui.show_source_tags` — are handed over rather
            // than read, because §39.2 gives a renderer its settings (ADR-0694).
            ViewFamily::RecorderStatus => Some(ono_temporal_render::recorder_status(
                single?,
                width,
                &temporal_options(),
            )),
            ViewFamily::TemporalHud => Some(ono_temporal_render::temporal_hud(
                single?,
                width,
                &temporal_options(),
            )),
            ViewFamily::Gap => Some(ono_temporal_render::gap_frame(
                single?,
                width,
                &temporal_options(),
            )),
            _ => None,
        }
    }
}

/// Runs one rendering, answering `None` where it panicked (v0.7 §5.6, ADR-1167).
///
/// The panic is the renderer's bug, and its report is the presentation diagnostic the caller
/// writes: while a rendering runs, the process's panic hook stays silent on this thread, so a
/// person sees one line about presentation rather than a crash report.
fn isolated<T>(render: impl FnOnce() -> T) -> Option<T> {
    thread_local! {
        static RENDERING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    static QUIET_WHILE_RENDERING: std::sync::Once = std::sync::Once::new();
    QUIET_WHILE_RENDERING.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !RENDERING.with(std::cell::Cell::get) {
                previous(info);
            }
        }));
    });
    RENDERING.with(|rendering| rendering.set(true));
    let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(render));
    RENDERING.with(|rendering| rendering.set(false));
    rendered.ok()
}

/// A stand-in for a renderer bug, so the fallback can be proven from outside the binary:
/// `ONO_TEST_RENDER_FAILURE=styled` fails the richer first attempt — a rendering that paints
/// colour or draws the rich projection — and `always` fails every one (ADR-1167). Every build
/// reads it, because the referee runs the release binary (ADR-1173) — but only in a run that
/// reads no configuration (`--no-config`), the harness's invocation: inherited by an ordinary
/// session, the variable could hide every view, a plan's risk and protection among them
/// (FINAL-SEC N2, ADR-1332).
fn injected_failure(styled: bool) {
    if !TEST_HOOKS.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let failing = std::env::var_os("ONO_TEST_RENDER_FAILURE");
    let fails = match failing.as_ref().and_then(|value| value.to_str()) {
        Some("always") => true,
        Some("styled") => styled,
        _ => false,
    };
    assert!(!fails, "a renderer failure injected for a test");
}

/// Whether this run reads its test hooks from the environment: a run with `--no-config`.
static TEST_HOOKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Lets this run read its test hooks — called for a run that reads no configuration (ADR-1332).
pub fn allow_test_hooks() {
    TEST_HOOKS.store(true, std::sync::atomic::Ordering::Relaxed);
    // The terminal lease's fault injection is a test hook of the same kind (ADR-1451).
    ono_editor::lease::allow_fault_injection();
}

/// Whether this run reads its test hooks from the environment.
#[must_use]
pub fn test_hooks_allowed() -> bool {
    TEST_HOOKS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Writes text a builtin produced — a help page, a job list, a link report — to standard output, as
/// a `Text` node of the host view tree (ADR-1158): line by line, every line through the sanitiser,
/// none of them shortened, so a value quoted in it can never drive the terminal (ADR-0015 T1, T9).
pub fn write_text(text: &str) {
    let lines = Layout::new(REDIRECTED_TEXT_WIDTH).render_nodes(&[Node::text(text.split('\n'))]);
    let mut out = std::io::stdout().lock();
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    let _ = out.flush();
}

/// A `Text` node is never shortened, so the width it is laid out at says nothing; this one is the
/// redirected default, for the reader of the code.
const REDIRECTED_TEXT_WIDTH: usize = 80;

/// Whether the terminal can be promised box-drawing characters (spec v0.4 §39.2).
///
/// §39.2 requires an ASCII fallback to exist; this is when it is taken. A terminal that says it
/// is `dumb`, and a locale that does not promise UTF-8, both get ASCII — guessing wrong here
/// prints mojibake, which is worse than a plainer drawing.
#[must_use]
#[cfg(feature = "spatial")]
pub fn map_charset() -> ono_spatial_render::Charset {
    // ADR-0166's rule, applied once by the capability layer and overridable by `render.unicode`
    // (ADR-1141).
    if crate::terminal::profile().unicode() {
        ono_spatial_render::Charset::Unicode
    } else {
        ono_spatial_render::Charset::Ascii
    }
}

/// The window the last `timeline` in this process was a statement about (§11.2, §11.7, §8.5).
///
/// §11.4 makes the value a stream of events and the renderer "only a presentation", which leaves
/// the presentation needing something the stream does not carry: the bounds of the window, the
/// coverage behind it and the gaps §11.7 obliges a renderer to draw. The command publishes it here
/// rather than wrapping it around the events, which is what lets both rules hold at once — the
/// pipeline filters events, and this file still knows what interval it is drawing.
///
/// One slot per process, written by `timeline` and read on the same turn. A stage that filters the
/// stream narrows what is drawn and leaves the window it was drawn from intact, which is the
/// honest reading: the gap was in the interval whether or not a `where` kept the events on either
/// side of it.
#[cfg(feature = "temporal")]
fn published_timeline() -> &'static std::sync::RwLock<Option<Arc<RecordValue>>> {
    static PUBLISHED: std::sync::OnceLock<std::sync::RwLock<Option<Arc<RecordValue>>>> =
        std::sync::OnceLock::new();
    PUBLISHED.get_or_init(|| std::sync::RwLock::new(None))
}

/// Records the window `timeline` just answered over, for the renderer that draws it.
#[cfg(feature = "temporal")]
pub fn publish_timeline(record: RecordValue) {
    republish_timeline(Arc::new(record));
}

/// Records `window` for this statement again: the window of a retained timeline result `@-N`
/// replays (ADR-1340).
#[cfg(feature = "temporal")]
pub fn republish_timeline(window: Arc<RecordValue>) {
    if let Ok(mut held) = published_timeline().write() {
        *held = Some(window);
    }
}

/// The window this statement's `timeline` published, where `values` are drawn from it — what
/// the retained result keeps for `@-N` (ADR-1340).
#[cfg(feature = "temporal")]
pub fn published_window_of(values: &[Value]) -> Option<Arc<RecordValue>> {
    timeline_view_of(values)?;
    published_timeline().read().ok()?.clone()
}

/// The fields a command said are its answer, and the schema of the records they belong to: one
/// slot, written by the command and read by the sink on the same statement (ADR-1156's command
/// hint for the fields).
fn published_fields() -> &'static std::sync::RwLock<Option<(String, Vec<String>)>> {
    static PUBLISHED: std::sync::OnceLock<std::sync::RwLock<Option<(String, Vec<String>)>>> =
        std::sync::OnceLock::new();
    PUBLISHED.get_or_init(|| std::sync::RwLock::new(None))
}

/// Says that of the records of `schema` this statement answers with, `fields` are the answer —
/// `inspect presentation` with nothing piped answers the profile, and leaves the rest null.
pub fn publish_fields(schema: &str, fields: &[&str]) {
    if let Ok(mut held) = published_fields().write() {
        *held = Some((
            schema.to_owned(),
            fields.iter().map(|field| (*field).to_owned()).collect(),
        ));
    }
}

/// Forgets the fields the last statement's command hinted.
pub fn forget_fields() {
    if let Ok(mut held) = published_fields().write() {
        *held = None;
    }
}

/// The fields hinted for `values`, where they are records of the schema the hint was for.
fn hinted_fields(values: &[Value]) -> Option<Vec<String>> {
    let held = published_fields().read().ok()?.clone()?;
    values
        .iter()
        .all(|value| {
            value
                .as_record()
                .is_ok_and(|record| record.schema_id().to_string() == held.0)
        })
        .then_some(held.1)
        .filter(|_| !values.is_empty())
}

/// Forgets the window the last `timeline` published, so a later statement that answers nothing
/// does not state it again (ADR-1301).
#[cfg(feature = "temporal")]
pub fn forget_timeline() {
    if let Ok(mut held) = published_timeline().write() {
        *held = None;
    }
}

/// The window the last `timeline` of this statement published, with none of its events, taken
/// from the slot: what an empty answer of `timeline` is drawn as (ADR-1301).
#[cfg(feature = "temporal")]
fn take_published_window() -> Option<RecordValue> {
    let published = published_timeline().write().ok()?.take()?;
    let schema = Arc::clone(published.schema());
    let mut builder = RecordValue::builder(Arc::clone(&schema), published.provenance().clone());
    for (index, field) in schema.fields().iter().enumerate() {
        let held = if field.name() == "events" {
            Value::list(Vec::new())
        } else {
            published.field_at(index).cloned().unwrap_or(Value::Null)
        };
        builder = builder.set(field.name(), held).ok()?;
    }
    Some(builder.build())
}

/// The `ono.temporal-timeline/1` these values are a window on, where they are a timeline's.
///
/// Every value has to be an `ono.temporal-event/1` and the last `timeline` in this process has to
/// have published its window; anything else is a stream of events from somewhere else — `find
/// event`, a `--kind` filter over a saved list — and the ordinary renderer draws it as rows.
#[cfg(feature = "temporal")]
fn timeline_view_of(values: &[Value]) -> Option<RecordValue> {
    if values.is_empty() {
        return None;
    }
    if !values.iter().all(|value| {
        value
            .as_record()
            .is_ok_and(|record| record.schema_id().to_string() == "ono.temporal-event/1")
    }) {
        return None;
    }
    let published = published_timeline().read().ok()?.clone()?;
    let schema = Arc::clone(published.schema());
    let mut builder = RecordValue::builder(Arc::clone(&schema), published.provenance().clone());
    for (index, field) in schema.fields().iter().enumerate() {
        let held = if field.name() == "events" {
            Value::list(values.to_vec())
        } else {
            published.field_at(index).cloned().unwrap_or(Value::Null)
        };
        builder = builder.set(field.name(), held).ok()?;
    }
    Some(builder.build())
}

/// The render options the temporal renderers are handed (v0.5 §39.2, §33).
///
/// The session's zone and `temporal.ui.show_source_tags` reach the renderer as data. §39.2
/// keeps the clock out of pure logic and the same discipline applies to settings: a renderer that
/// read the configuration itself could not be tested and could not be told what to draw.
#[cfg(feature = "temporal")]
pub(crate) fn temporal_options() -> ono_temporal_render::RenderOptions {
    ono_temporal_render::RenderOptions {
        zone: jiff::tz::TimeZone::system(),
        show_source_tags: crate::temporal::session::show_source_tags(),
        ..ono_temporal_render::RenderOptions::default()
    }
}

/// Every value as an `ono.recovery-asset/1`, or `None` where one of them is something else.
#[cfg(feature = "change")]
fn every_asset(values: &[Value]) -> Option<Vec<RecordValue>> {
    values
        .iter()
        .map(|value| {
            let record = value.as_record().ok()?;
            (record.schema_id().to_string() == "ono.recovery-asset/1")
                .then(|| RecordValue::clone(record))
        })
        .collect()
}

/// Every value as an `ono.temporal-change/1`, or `None` where one of them is something else.
#[cfg(feature = "temporal")]
fn every_change(values: &[Value]) -> Option<Vec<RecordValue>> {
    values
        .iter()
        .map(|value| {
            let record = value.as_record().ok()?;
            (record.schema_id().to_string() == "ono.temporal-change/1")
                .then(|| RecordValue::clone(record))
        })
        .collect()
}
