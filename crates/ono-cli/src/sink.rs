//! Where a native pipeline's values go when nothing else consumes them.
//!
//! Spec §13.1 keeps presentation out of the language and out of providers: a pipeline carries
//! typed values, and this is the one place they become characters. Spec §4.6 decides how many:
//! a terminal gets a table, a pipe and a file get the same table with no escape sequences, and
//! nothing about the values themselves changes either way.

use std::io::{IsTerminal, Write};
#[cfg(feature = "temporal")]
use std::sync::Arc;

use ono_pipeline::{StreamEvent, ValueStream};
use ono_render::{
    Layout, Node, Presentation, PresentationDescriptor, Renderer, Request, Theme, Token, View,
    ViewFamily,
};
#[cfg(feature = "change")]
use ono_value::RecordValue;
use ono_value::{ErrorValue, Value};

/// How wide the output is, and how much decoration it may carry.
#[derive(Debug, Clone)]
pub struct Sink {
    width: usize,
    presentation: Presentation,
    theme: Theme,
    view: Option<View>,
    max_rows: Option<usize>,
}

impl Sink {
    /// A sink for the shell's standard output, sized and styled for whatever is on the other end.
    #[must_use]
    pub fn for_stdout(environment: &[(&str, &str)]) -> Self {
        let is_terminal = std::io::stdout().is_terminal();
        Self {
            width: terminal_width(is_terminal),
            presentation: Presentation::choose(is_terminal, environment),
            theme: Theme::default(),
            view: None,
            max_rows: None,
        }
    }

    /// A sink for a file, laid out at the fixed width redirected output uses.
    ///
    /// Spec §4.6 requires deterministic bytes when the destination is not a terminal, so nothing
    /// about this depends on the terminal that happens to be attached to the shell.
    #[must_use]
    pub fn for_file() -> Self {
        Self {
            width: terminal_width(false),
            presentation: Presentation::Redirect,
            theme: Theme::default(),
            view: None,
            max_rows: None,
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
        let lines = self.render(values);
        if lines.is_empty() {
            return;
        }
        let mut out = std::io::stdout().lock();
        for line in lines {
            let _ = writeln!(out, "{line}");
        }
        let _ = out.flush();
    }

    /// Writes one line of presentation metadata after the rows — the retained-result footer of
    /// ADR-1196 — as the host view tree's status line (ADR-1158), and only at a terminal.
    ///
    /// It is never a column and never a value (v0.7 §6.6): a pipe, a file and a script get the
    /// rows and nothing else (ADR-1159).
    pub fn write_footer(&self, text: &str) {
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
    #[must_use]
    pub fn render(&self, values: &[Value]) -> Vec<String> {
        if values.is_empty() {
            return Vec::new();
        }
        let mut request = Request::new();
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
        let descriptor = PresentationDescriptor::compile(values, &request);

        let mut layout = Layout::new(self.width);
        // The row limit bounds a display, and only a display (v0.7 §15.5, §27.3; ADR-1159): a
        // pipe, a file and a script get every value, because a reader there cannot scroll back to
        // ask for the rest and a truncated file would look complete.
        if let Some(max_rows) = self.max_rows
            && matches!(
                self.presentation,
                Presentation::Terminal | Presentation::Plain
            )
        {
            layout = layout.max_rows(max_rows);
        }
        // Either way the output is nodes of the one host view tree (ADR-1158): a domain family's
        // own lines as text, a graph as its trees, everything else as the built-in view's nodes.
        if let Some(nodes) = self.render_family(
            descriptor.view(),
            values,
            #[cfg(feature = "change")]
            timeline,
        ) {
            return layout.render_nodes_styled(&nodes, &self.theme, self.presentation);
        }
        let view = descriptor.view().builtin().unwrap_or(View::Table);
        layout.render_view_styled(
            &Renderer::new(),
            values,
            view,
            &self.theme,
            self.presentation,
        )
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
                .map(|lines| vec![Node::text(lines)]),
            #[cfg(not(feature = "change"))]
            _ => None,
        }
    }

    /// The views of the spatial, change and temporal tiers (spec v0.4 §23, v0.5 §39.3, v0.6
    /// §39.3).
    #[cfg(feature = "change")]
    fn render_tier_family(
        &self,
        family: ViewFamily,
        values: &[Value],
        single: Option<&RecordValue>,
        timeline: Option<RecordValue>,
    ) -> Option<Vec<String>> {
        let width = self.width;
        let charset = crate::change::render::charset();
        match family {
            // A place view never renders as a table (spec v0.4 §6.1, §23.1): its headings are
            // presentation over a structured object, and the renderer that knows them is
            // `ono-spatial-render`, which may not invent an exit the view did not declare (§45.4).
            ViewFamily::Place => Some(ono_spatial_render::place_view(single?, width)),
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
            // §20.2's plan view is the one that ends in `PLAN NOT EXECUTED`, which §2.1 and §62.3
            // both turn on: an operator who reads a plan and walks away has to know that nothing
            // has happened yet.
            ViewFamily::ChangePlan => Some(crate::change::render::plan_lines(single?, &[], width)),
            ViewFamily::RecoveryPlan => {
                Some(ono_change_render::recovery_view(single?, width, charset))
            }
            ViewFamily::Impact => Some(ono_change_render::impact_block(single?, width, charset)),
            // One asset is a block; §37.5's inventory is a table over the whole stream, because
            // the question it answers — what is retained, what does it cost, when does it expire
            // — is a comparison between assets.
            ViewFamily::RecoveryAsset => match single {
                Some(record) => Some(ono_change_render::recovery_asset_block(
                    record, width, charset,
                )),
                None => Some(ono_change_render::recovery_assets(
                    &every_asset(values)?,
                    jiff::Timestamp::now(),
                    width,
                )),
            },
            // §13.3 renders a whole comparison at once: the classes are headings and the objects
            // are grouped under them, so a stream of `ono.temporal-change/1` is one rendering
            // rather than one per row.
            ViewFamily::Changes => Some(ono_temporal_render::changes(
                &every_change(values)?,
                width,
                &temporal_options(),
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
            ViewFamily::CausalExplanation => Some(ono_temporal_render::causal_explanation(
                single?,
                width,
                &temporal_options(),
            )),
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

/// The width a view is laid out for: the one the environment states, the terminal's own, or the
/// width a redirected stream gets when nobody stated one (ADR-0979).
///
/// A stated `COLUMNS` is the width wherever it is stated — on a terminal, where it is how a
/// caller overrides a size the terminal reports wrongly, and off one, where it is the only way
/// to say how wide the reader is. Without it a redirected stream is laid out at a fixed eighty
/// columns, so its bytes do not depend on the terminal that happened to be attached (spec §4.6);
/// the environment is part of a deterministic run, and a terminal is not.
fn terminal_width(is_terminal: bool) -> usize {
    const REDIRECTED: usize = 80;
    const NARROWEST_USABLE: usize = 20;

    if let Ok(columns) = std::env::var("COLUMNS")
        && let Ok(columns) = columns.parse::<usize>()
        && columns >= NARROWEST_USABLE
    {
        return columns;
    }
    if !is_terminal {
        return REDIRECTED;
    }
    ono_editor::terminal_size()
        .ok()
        .map(|(columns, _)| columns)
        .filter(|columns| *columns >= NARROWEST_USABLE)
        .unwrap_or(REDIRECTED)
}

/// Whether the terminal can be promised box-drawing characters (spec v0.4 §39.2).
///
/// §39.2 requires an ASCII fallback to exist; this is when it is taken. A terminal that says it
/// is `dumb`, and a locale that does not promise UTF-8, both get ASCII — guessing wrong here
/// prints mojibake, which is worse than a plainer drawing.
#[must_use]
#[cfg(feature = "spatial")]
pub fn map_charset() -> ono_spatial_render::Charset {
    let utf8 = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .is_some_and(|locale| {
            let locale = locale.to_ascii_uppercase();
            locale.contains("UTF-8") || locale.contains("UTF8")
        });
    let dumb = std::env::var("TERM").is_ok_and(|term| term == "dumb");
    if utf8 && !dumb {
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
    if let Ok(mut held) = published_timeline().write() {
        *held = Some(Arc::new(record));
    }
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
/// The session's zone offset and `temporal.ui.show_source_tags` reach the renderer as data. §39.2
/// keeps the clock out of pure logic and the same discipline applies to settings: a renderer that
/// read the configuration itself could not be tested and could not be told what to draw.
#[cfg(feature = "temporal")]
pub(crate) fn temporal_options() -> ono_temporal_render::RenderOptions {
    let now = jiff::Timestamp::now();
    let offset = i128::from(jiff::tz::TimeZone::system().to_offset(now).seconds());
    ono_temporal_render::RenderOptions {
        utc_offset: ono_value::Duration::from_nanoseconds(offset.saturating_mul(1_000_000_000)),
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
