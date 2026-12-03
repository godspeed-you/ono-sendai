//! Loading configuration, in the layers ADR-0010 fixes.
//!
//! The file is Ono source evaluated in a restricted mode: it may set values and define bindings,
//! and it may not run a command, reach the network or load a plugin. A file that cannot be parsed
//! or that asks for something it may not have is reported, and the shell starts anyway — a shell
//! that refuses to start has taken away the tool needed to repair its own configuration.

use std::path::PathBuf;

use ono_core::ErrorCode;
use ono_value::ErrorValue;

use crate::invocation::Options;
use crate::report::Reporter;
use crate::session::{Mode, Session};
pub use crate::settings::Layer;

/// The files this invocation should read, in order.
#[must_use]
pub fn layers(session: &Session, options: &Options) -> Vec<(Layer, PathBuf)> {
    if options.no_config {
        return Vec::new();
    }
    // The one file `--config` or `ONO_CONFIG` names replaces the system and user files, and its
    // settings are the user's (ADR-0094).
    if let Some(path) = options.config.clone() {
        return vec![(Layer::User, path)];
    }
    if let Some(path) = session.env_var("ONO_CONFIG") {
        return vec![(Layer::User, PathBuf::from(path))];
    }

    let mut found = vec![(Layer::System, PathBuf::from("/etc/ono/config.ono"))];
    if let Some(directory) = user_config_dir(session) {
        found.push((Layer::User, directory.join("config.ono")));
    }
    found
}

/// The user's configuration directory as an environment describes it, honouring
/// `ONO_CONFIG_DIR` then XDG (ADR-0010).
///
/// The out-of-session form: `ono --agent` has no [`Session`] to read variables from, and the
/// host-source resolution of ADR-0103 needs the same answer, so there is one definition of the
/// rule rather than three copies of it.
#[must_use]
pub fn config_dir_from_environment<'a>(
    environment: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<PathBuf> {
    let (mut home, mut xdg, mut explicit) = (None, None, None);
    for (name, value) in environment {
        match name {
            "HOME" => home = Some(PathBuf::from(value)),
            "XDG_CONFIG_HOME" => xdg = Some(PathBuf::from(value)),
            "ONO_CONFIG_DIR" => explicit = Some(PathBuf::from(value)),
            _ => {}
        }
    }
    explicit
        .or_else(|| xdg.map(|base| base.join(ono_core::SHORT_NAME)))
        .or_else(|| home.map(|home| home.join(".config").join(ono_core::SHORT_NAME)))
}

/// The user's configuration directory, honouring `ONO_CONFIG_DIR` then XDG (ADR-0010).
#[must_use]
pub fn user_config_dir(session: &Session) -> Option<PathBuf> {
    if let Some(directory) = session.env_var("ONO_CONFIG_DIR") {
        return Some(PathBuf::from(directory));
    }
    if let Some(base) = session.env_var("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(base).join(ono_core::SHORT_NAME));
    }
    session
        .home()
        .map(|home| home.join(".config").join(ono_core::SHORT_NAME))
}

/// The directory for history and other state the user does not edit (ADR-0010).
#[must_use]
pub fn state_dir(session: &Session) -> Option<PathBuf> {
    if let Some(base) = session.env_var("XDG_STATE_HOME") {
        return Some(PathBuf::from(base).join(ono_core::SHORT_NAME));
    }
    session
        .home()
        .map(|home| home.join(".local").join("state").join(ono_core::SHORT_NAME))
}

/// Reads every configuration layer into `session`: the files, then the `ONO_*` variables
/// (ADR-0010).
///
/// Problems are reported and never fatal, and they stay available as values through
/// `get config --problems`.
pub fn load(session: &mut Session, options: &Options, reporter: &Reporter) {
    // A run that reads no configuration is a harness's, and only it takes a test hook from its
    // environment (ADR-1332).
    if options.no_config {
        crate::sink::allow_test_hooks();
    }
    load_settings(session, options, reporter);

    // Every layer is in, so the figures the session enforces can be taken from them. The result
    // history exists before the configuration does, so it starts at Appendix A's defaults and
    // narrows here (v0.4.1 §24.1, §55.1).
    session.apply_retention_limits();

    // `theme.name` can now be resolved into the theme the renderers paint with (spec §44,
    // ADR-0332). A theme that cannot be found never stops the shell.
    crate::theme::load(session, reporter);

    // v0.5 §10.7: the session's own ledger is evidence for the stretch the session has been
    // alive, so the session has to start observing when the session starts — not when the first
    // temporal command happens to be dispatched. Reading it lazily made `at -1s` refuse in a
    // shell that had been up for a minute, because the origin moved to the instant of the
    // question. It also read `temporal.recording.enabled` before Layer 4 had been applied, so a
    // setting given in the environment opened no store (§10.2, §33).
    //
    // §32.1 is unaffected: with recording off this opens nothing and touches no filesystem.
    crate::temporal::configure_from(session.settings());

    // v0.6 §53: the change settings are read once every layer is in, for the same reason. A key
    // that cannot be read keeps its default and is reported here, where every other configuration
    // problem is, rather than disappearing into a silent default.
    for problem in crate::change::configure_from(session.settings()) {
        reporter.error(&problem);
        session.settings_mut().note_problem(&problem);
    }
}

/// Reads the configuration layers into `session`'s settings — the files in ADR-0010's order, then
/// the `ONO_*` variables — and answers every problem met on the way, each already reported.
///
/// This is the part of [`load`] a listening agent shares with the shell (ADR-1042): the same files,
/// the same restricted evaluation and the same precedence, and nothing that starts a session's
/// other machinery. The shell carries on past the problems; an agent about to listen refuses.
pub fn load_settings(
    session: &mut Session,
    options: &Options,
    reporter: &Reporter,
) -> Vec<ErrorValue> {
    let mut problems = Vec::new();
    for (layer, path) in layers(session, options) {
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            // A file that is simply not there is the ordinary case, not a problem.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                let error = crate::builtin::io_error(&path, &error);
                reporter.error(&error);
                session.settings_mut().note_problem(&error);
                problems.push(error);
                continue;
            }
        };

        let parsed = ono_parser::parse(&source);
        for diagnostic in parsed.diagnostics() {
            reporter.diagnostic(&source, diagnostic);
        }
        if parsed.has_errors() {
            let first = parsed.diagnostics().first().map_or_else(
                || "the file could not be parsed".to_owned(),
                |diagnostic| {
                    let (line, column) = diagnostic.span().line_column(&source);
                    format!("{} (line {line}, column {column})", diagnostic.message())
                },
            );
            let error = ErrorValue::new(
                ErrorCode::ParseSyntax,
                format!("{}: {first}", path.display()),
            );
            session.settings_mut().note_problem(&error);
            problems.push(error);
            continue;
        }

        session.settings_mut().begin_file(layer, path.clone());
        session.in_mode(Mode::Config, |session| {
            let mut report = |error: &ErrorValue| {
                reporter.error(error);
                // Kept with the file it came from, which a statement's own error does not name.
                problems.push(ErrorValue::new(
                    error.code(),
                    format!("{}: {}", path.display(), error.message()),
                ));
            };
            crate::eval::run_program(session, parsed.program(), &source, &mut report);
        });
        session.settings_mut().end_file();

        // A configuration file cannot end the session. `exit` in one is already refused as a
        // policy violation, but a request to leave must not survive the load under any
        // circumstance: it would replace the status of every command the shell later runs and
        // short-circuit every statement after the first. ADR-0010 promises that a bad setting
        // never stops the shell from starting, and that promise has to hold for a *hostile*
        // setting too.
        session.stay();
    }

    // Layer 4: `ONO_RENDER_TABLE_MAX_ROWS` sets `render.table.max_rows` (ADR-0010). Skipped
    // with `--no-config`, which reads no configuration at all.
    if !options.no_config {
        problems.extend(load_environment(session, reporter));
    } else {
        // `NO_COLOR` is a person's statement about every program, not configuration of this one,
        // so leaving the configuration out does not leave it out (ADR-1142).
        let environment = session.env().clone();
        session.settings_mut().apply_no_color(&environment);
    }
    // Layer 5: the flags that spell a setting outrank every layer below them (v0.7 §28.4).
    for (key, word) in &options.settings {
        if let Err(error) = session.settings_mut().assign(
            key,
            crate::settings::Given::Word(word.clone()),
            Layer::Invocation,
            None,
            None,
        ) {
            reporter.error(&error);
            problems.push(error);
        }
    }
    problems
}

/// Applies the environment layer alone (`ONO_*`, ADR-0010) and returns its problems.
///
/// A listening agent applies it even under `--no-config` (ADR-1042, amended): its ceilings were
/// read from the environment before any file was, and dropping an operator's tighter
/// `ONO_LIMITS_REMOTE_*` because the files are left out would widen the listener silently.
pub fn load_environment(session: &mut Session, reporter: &Reporter) -> Vec<ErrorValue> {
    let mut problems = Vec::new();
    let environment = session.env().clone();
    let mut report = |error: &ErrorValue| {
        reporter.error(error);
        problems.push(error.clone());
    };
    session
        .settings_mut()
        .apply_environment(&environment, &mut report);
    // A retired name met in the environment is noticed here (ADR-0933).
    for notice in session.settings_mut().take_notices() {
        reporter.notice(&notice);
    }
    problems
}
