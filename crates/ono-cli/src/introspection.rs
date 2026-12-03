//! `inspect presentation`: the session's presentation profile and, for values given to it, the
//! presentation decisions about them (v0.7 §5.8, §39.2, §43.1; ADR-1266, ADR-1267).
//!
//! Metadata only. It reads the published terminal profile and asks the sink of the session's
//! standard output what it decides about the values — the descriptor, the family that draws, the
//! width budget, the fallback — and changes nothing: no setting, no retained state, no line drawn.

use std::sync::Arc;

use ono_command::{CommandImpl, Invocation, Outcome};
use ono_core::ErrorCode;
use ono_pipeline::{Boundedness, StreamEvent, ValueStream};
use ono_render::{ColorPreference, TtyPreference, UnicodePreference, ViewFamily, WidthTier};
use ono_value::{ErrorValue, Provenance, RecordValue, SchemaId, Value};

use crate::presentation::{
    color_word, density_word, presentation_word, progress_word, shape_word, source_word,
    styling_word, tier_word,
};
use crate::sink::{Decisions, Fallback, Sink};

/// The command's registry id.
pub const ID: &str = "ono.presentation.inspect";

/// The argument the evaluator fills with the user's focus — the key the stages before this one
/// sorted by (ADR-1172, ADR-1271). Nobody types it: the contract declares no such option, so the
/// binder refuses `--focus`, and only the evaluator supplies it.
pub const FOCUS: &str = "focus";

/// The schema of the answer (`docs/contracts/schemas/presentation.v1.yaml`).
const SCHEMA: (&str, u32) = ("ono.presentation", 1);

/// The built-in views a person can ask for by name (v0.2 §13.6), and `record`, the list form of
/// one value.
const VIEWS: [&str; 6] = ["table", "list", "record", "tree", "raw", "hex"];

/// `inspect presentation` (`ono.presentation.inspect`).
#[derive(Debug)]
pub struct InspectPresentation;

impl CommandImpl for InspectPresentation {
    fn id(&self) -> &str {
        ID
    }

    fn invoke(&self, ctx: &mut Invocation<'_>) -> Result<Outcome, ErrorValue> {
        let arguments = ctx.arguments().evaluated(ctx.scope())?;
        let view = match arguments.option("view") {
            None | Some(Value::Null) => None,
            Some(value) => Some(requested_view(value.as_str().unwrap_or_default())?),
        };
        let focus: Vec<String> = arguments
            .option(FOCUS)
            .and_then(|value| value.as_list().ok())
            .map(|fields| {
                fields
                    .iter()
                    .filter_map(|field| field.as_str().ok().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let asked = Asked { view, focus };
        let Some(input) = ctx.take_input() else {
            return Ok(Outcome::Values(ValueStream::from_values([record(
                None, &asked,
            )?])));
        };
        // The values are described once they have all arrived, because the descriptor and the
        // width budget are decisions about all of them; a failure upstream still reaches the
        // pipeline's error channel unchanged.
        Ok(Outcome::Values(input.stage(
            Boundedness::Bounded,
            move |mut input, sink| async move {
                let mut values = Vec::new();
                while let Some(event) = input.recv().await {
                    match event {
                        StreamEvent::Value(value) => values.push(value),
                        StreamEvent::Failure(error) => {
                            if sink.fail(error).await.is_err() {
                                return;
                            }
                        }
                    }
                }
                match record(Some(&values), &asked) {
                    Ok(answer) => {
                        let _ = sink.send(answer).await;
                    }
                    Err(error) => {
                        let _ = sink.fail(error).await;
                    }
                }
            },
        )))
    }
}

/// What the stage was asked beyond its values: the user's view, and the focus the stages before
/// it gave.
struct Asked {
    view: Option<ViewFamily>,
    focus: Vec<String>,
}

/// The family `word` names where a built-in view draws it, or `type.mismatch` naming the six a
/// person can ask for. The family is kept as asked: `record` is drawn as the list form of its
/// value, and is still what was asked for (FINAL-ARC N2, ADR-1348).
fn requested_view(word: &str) -> Result<ViewFamily, ErrorValue> {
    ViewFamily::from_name(word)
        .filter(|family| family.builtin().is_some())
        .ok_or_else(|| {
            ErrorValue::new(
                ErrorCode::TypeMismatch,
                format!("`{word}` is not a view `inspect presentation --view` can ask for"),
            )
            .with_help(format!("one of {}", VIEWS.join(", ")))
        })
}

/// The fields of `ono.presentation/1` that describe the profile, answered with or without values.
const PROFILE_FIELDS: [&str; 23] = [
    "styling",
    "stdout",
    "stderr",
    "interactive",
    "stdin_terminal",
    "stdout_terminal",
    "stderr_terminal",
    "dumb",
    "width",
    "height",
    "width_tier",
    "color",
    "color_setting",
    "unicode",
    "unicode_setting",
    "tty_setting",
    "cursor_movement",
    "bracketed_paste",
    "hyperlinks",
    "density",
    "guidance",
    "guidance_setting",
    "progress",
];

/// The `ono.presentation/1` record: the profile, and — where `values` were given — what the
/// session's standard output decides about them.
fn record(values: Option<&[Value]>, asked: &Asked) -> Result<Value, ErrorValue> {
    let profile = crate::terminal::profile();
    let capabilities = crate::terminal::capabilities();
    let preferences = crate::terminal::preferences_in_force();
    let facts = capabilities.facts();
    let mut fields: Vec<(&str, Value)> = vec![
        ("styling", word(styling_word(profile.styling()))),
        ("stdout", word(presentation_word(profile.stdout()))),
        ("stderr", word(presentation_word(profile.stderr()))),
        ("interactive", Value::Bool(facts.interactive)),
        ("stdin_terminal", Value::Bool(facts.stdin_is_tty)),
        ("stdout_terminal", Value::Bool(facts.stdout_is_tty)),
        ("stderr_terminal", Value::Bool(facts.stderr_is_tty)),
        ("dumb", Value::Bool(capabilities.is_dumb())),
        ("width", count(profile.width())),
        ("height", profile.height().map_or(Value::Null, count)),
        (
            "width_tier",
            word(tier_word(WidthTier::of(profile.width(), profile.density()))),
        ),
        ("color", word(color_word(profile.color_depth()))),
        ("color_setting", word(color_setting(preferences.color))),
        ("unicode", Value::Bool(profile.unicode())),
        (
            "unicode_setting",
            word(unicode_setting(preferences.unicode)),
        ),
        ("tty_setting", word(tty_setting(preferences.tty))),
        ("cursor_movement", Value::Bool(profile.cursor_movement())),
        ("bracketed_paste", Value::Bool(profile.bracketed_paste())),
        ("hyperlinks", Value::Bool(profile.hyperlinks())),
        ("density", word(density_word(profile.density()))),
        ("guidance", Value::Bool(profile.guidance())),
        ("guidance_setting", Value::Bool(preferences.guidance)),
        ("progress", word(progress_word(profile.progress()))),
    ];
    fields.extend(described(values, asked));

    let id = SchemaId::new(SCHEMA.0, SCHEMA.1);
    let schema = ono_value::builtin_schemas().get(&id).ok_or_else(|| {
        ErrorValue::new(
            ErrorCode::ProviderUnsupported,
            "this build carries no `ono.presentation/1` schema",
        )
    })?;
    let mut builder = RecordValue::builder(schema, Provenance::local("ono.presentation", id));
    for (name, value) in fields {
        builder = builder.set(name, value)?;
    }
    Ok(Value::Record(Arc::new(builder.build())))
}

/// The value half of the record: null throughout when no values were given.
fn described(values: Option<&[Value]>, asked: &Asked) -> Vec<(&'static str, Value)> {
    let names = [
        "values",
        "schema",
        "shape",
        "requested_view",
        "hint",
        "schema_view",
        "view",
        "view_source",
        "fields",
        "fields_source",
        "identity_fields",
        "drawn_as",
        "layout",
        "kept",
        "dropped_for_tier",
        "dropped_for_width",
        "cut",
        "fallback",
    ];
    let Some(values) = values else {
        // Nothing was piped: the answer is the profile, and the value-only fields are not drawn
        // as a column of nulls (dogfood DF-16); the value still carries them, null.
        crate::sink::publish_fields(&format!("{}/{}", SCHEMA.0, SCHEMA.1), &PROFILE_FIELDS);
        return names.iter().map(|name| (*name, Value::Null)).collect();
    };
    // Given values, every field is the answer — a stage before may have hinted otherwise.
    crate::sink::forget_fields();
    let mut sink = Sink::for_stdout()
        .with_theme(&crate::terminal::theme())
        .with_focus(asked.focus.clone());
    if let Some(limit) = crate::terminal::table_row_limit() {
        sink = sink.with_max_rows(limit);
    }
    if let Some(view) = asked.view.and_then(ViewFamily::builtin) {
        sink = sink.with_view(view);
    }
    let Decisions {
        descriptor,
        request,
        drawn_as,
        budget,
        fallback,
    } = sink.decisions(values);
    let schema_view = values
        .first()
        .and_then(|value| value.as_record().ok())
        .filter(|_| descriptor.source().is_some())
        .and_then(|record| {
            ono_value::presentation_of(record.schema())
                .preferred_view()
                .map(str::to_owned)
        });
    let budget = budget.as_ref();
    let list = |names: Option<&[String]>| {
        names.map_or(Value::Null, |names| {
            Value::list(names.iter().map(|name| Value::string(name.as_str())))
        })
    };
    vec![
        ("values", count(values.len())),
        (
            "schema",
            descriptor
                .source()
                .map_or(Value::Null, |id| Value::string(&id.to_string())),
        ),
        ("shape", word(shape_word(descriptor.shape()))),
        (
            "requested_view",
            asked
                .view
                .or(request.requested_view())
                .map_or(Value::Null, |family| word(family.name())),
        ),
        (
            "hint",
            request
                .hinted_view()
                .map_or(Value::Null, |family| word(family.name())),
        ),
        (
            "schema_view",
            schema_view.map_or(Value::Null, |view| Value::string(&view)),
        ),
        ("view", word(descriptor.view().name())),
        ("view_source", word(source_word(descriptor.view_tier()))),
        ("fields", list(Some(descriptor.summary_fields()))),
        (
            "fields_source",
            word(source_word(descriptor.columns_tier())),
        ),
        ("identity_fields", list(Some(descriptor.identity_fields()))),
        ("drawn_as", word(drawn_as.name())),
        (
            "layout",
            budget.map_or(Value::Null, |budget| word(budget.arrangement().name())),
        ),
        ("kept", list(budget.map(|budget| budget.kept()))),
        (
            "dropped_for_tier",
            list(budget.map(|budget| budget.dropped_for_tier())),
        ),
        (
            "dropped_for_width",
            list(budget.map(|budget| budget.dropped_for_width())),
        ),
        ("cut", list(budget.map(|budget| budget.cut()))),
        (
            "fallback",
            word(match fallback {
                Fallback::None => "none",
                Fallback::Plain => "plain",
                Fallback::Unrendered => "unrendered",
            }),
        ),
    ]
}

fn word(word: &str) -> Value {
    Value::string(word)
}

fn count(count: usize) -> Value {
    Value::Int(i128::try_from(count).unwrap_or(i128::MAX))
}

const fn color_setting(preference: ColorPreference) -> &'static str {
    match preference {
        ColorPreference::Auto => "auto",
        ColorPreference::Always => "always",
        ColorPreference::Never => "never",
    }
}

const fn unicode_setting(preference: UnicodePreference) -> &'static str {
    match preference {
        UnicodePreference::Auto => "auto",
        UnicodePreference::On => "on",
        UnicodePreference::Off => "off",
    }
}

const fn tty_setting(preference: TtyPreference) -> &'static str {
    match preference {
        TtyPreference::Auto => "auto",
        TtyPreference::Rich => "rich",
        TtyPreference::Plain => "plain",
    }
}
