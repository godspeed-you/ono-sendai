//! Pipelines: which stages are native, which are programs, and how the segments meet.
//!
//! A pipeline is cut into segments of one kind each, and the boundary of spec §12.3 between
//! objects and bytes is explicit in both directions. The native segments are run by `native`;
//! everything about assembling and running a child process is here.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use ono_core::{ErrorCode, ExitStatus, Span};
use ono_parser::{
    Argument, Pipeline, RedirectOp, RedirectTarget, Redirection, Stage, StageHead, StageList,
    Statement,
};
use ono_process::{Command, Fd, Redirect};
use ono_value::{ErrorValue, Value};

use crate::builtin;
use crate::expand;
use crate::resolve::{self, Namespace, Resolution};
use crate::session::{HandOver, Mode, Session};

use super::block::each_block_stage;
use super::expression::{eval_expr, text_of};
use super::function::{call_function, called_function};
use super::statement::{expand_alias, is_job_kill, prefix_assignments};
use super::{Eval, Flow};

thread_local! {
    /// Ctrl-C, remembered for as long as the line that received it is still running.
    static REACHED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many pipelines of one line this thread is inside, an `each` body's counted (ADR-0782).
    static RUNNING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// On a background job's evaluator thread, the job's own Ctrl-C (ADR-0952).
    static JOB: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> =
        const { std::cell::RefCell::new(None) };
}

/// Makes this thread a background job's evaluator: from now on its interrupt is `cancel`, set by
/// `kill %N` or by Ctrl-C under `fg`, and never the terminal's — which belongs to the foreground
/// line, and which a job must not take from it (spec §18.4, ADR-0952).
pub(crate) fn enter_background_job(cancel: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    JOB.with(|job| *job.borrow_mut() = Some(cancel));
}

/// The job's own interrupt, on a background job's evaluator thread.
fn job_interrupt() -> Option<bool> {
    JOB.with(|job| {
        job.borrow()
            .as_ref()
            .map(|cancel| cancel.load(std::sync::atomic::Ordering::SeqCst))
    })
}

/// Whether Ctrl-C has reached the shell since the line now running began (spec §18.5).
///
/// `ono_process::take_interrupt` reads the note *and clears it*, which is right for one waiter and
/// wrong for a nest of them. `each { … }` runs a pipeline per item, and every one of those is a
/// foreground run that drops the note before it assembles — so the first item to start after a
/// Ctrl-C swallowed the interrupt meant for the line around it, after which nothing was left to
/// cancel and the query ran to its end (ADR-0782). Taking the note once and remembering it here
/// for the rest of the line lets every level of the nest see the same interrupt, so every level
/// unwinds.
///
/// The memory is per thread because the foreground driver is one thread: the evaluator owns the
/// session, `block_on` runs its futures on the calling thread, and a synchronous read a command
/// makes happens there too. A background job on a runtime worker has a memory of its own that
/// nothing ever sets, so a foreground Ctrl-C cannot reach into it (spec §18.4).
pub(crate) fn interrupt_reached() -> bool {
    // A shell ending on a signal cancels what runs as Ctrl-C would (ADR-0959, review B1).
    if ono_process::terminating() {
        return true;
    }
    if let Some(cancelled) = job_interrupt() {
        return cancelled;
    }
    REACHED.with(|reached| {
        if ono_process::take_interrupt() {
            reached.set(true);
        }
        reached.get()
    })
}

/// The interrupt, as the flow that carries 128 + SIGINT out of wherever it was noticed (ADR-0008).
pub(crate) fn interrupted_flow_now() -> Flow {
    Flow::FailedWith(
        ErrorValue::new(ErrorCode::StreamCancelled, "interrupted")
            .with_metadata(BY_THE_USER, Value::Bool(true)),
        ExitStatus::from_signal(2),
    )
}

/// The metadata key that marks a cancellation as the user's own Ctrl-C (ADR-1298).
const BY_THE_USER: &str = "interrupted_by_user";

/// Whether `error` is the user's own Ctrl-C of a foreground command: the `^C` the terminal echoed
/// is its report, and the status — 128+SIGINT — says the rest, so nothing is printed for it
/// (v0.7 §43.3, §44.2; ADR-0008, ADR-1298). A catch still sees it.
pub(crate) fn is_the_users_interrupt(error: &ErrorValue) -> bool {
    error.code() == ErrorCode::StreamCancelled
        && error.metadata().get(BY_THE_USER) == Some(&Value::Bool(true))
}

/// What a synchronous ledger read asks between batches (v0.5 §32.6).
///
/// Only a thread actually running a foreground pipeline may answer yes: a recorder flush or a
/// background job reading the same store is nobody's Ctrl-C to cancel.
#[cfg(feature = "temporal")]
fn cancelled_inside_a_long_read() -> bool {
    RUNNING.with(std::cell::Cell::get) > 0 && interrupt_reached()
}

/// Held for as long as one pipeline of the foreground line is running.
///
/// The outermost one begins the line: it drops whatever note was left over from the prompt, so a
/// Ctrl-C typed at an idle shell never cancels the command typed after it. The nested ones — the
/// pipelines a block runs, one per item — begin nothing and clear nothing, which is the point.
pub(crate) struct ForegroundRun(());

impl ForegroundRun {
    /// Enters a foreground pipeline, beginning the line where none was running.
    pub(crate) fn begin() -> Self {
        RUNNING.with(|running| {
            // A job's evaluator has no prompt behind it and must not read the terminal's
            // interrupt away from the line that owns it (ADR-0952).
            if running.get() == 0 && job_interrupt().is_none() {
                let _ = ono_process::take_interrupt();
                REACHED.with(|reached| reached.set(false));
                // The shell is the only place that knows both how a long read is asked for and
                // how it is told to stop, so it is the shell that tells the store what to poll
                // between batches of a scan (v0.5 §32.6).
                #[cfg(feature = "temporal")]
                ono_temporal_ledger::watch_for_cancellation(cancelled_inside_a_long_read);
            }
            running.set(running.get() + 1);
        });
        Self(())
    }
}

impl Drop for ForegroundRun {
    fn drop(&mut self) {
        RUNNING.with(|running| running.set(running.get().saturating_sub(1)));
    }
}

/// Runs a pipeline, honouring `&&`, `||` and a trailing `&`.
pub fn run_pipeline(session: &mut Session, pipeline: &Pipeline, source: &str) -> Eval<ExitStatus> {
    // The outermost of these begins the foreground line and drops the interrupt note the prompt
    // may have left behind; the nested ones — a pipeline per item of an `each { … }` — keep the
    // one the line is being cancelled by, which used to be lost here (ADR-0782).
    let _running = ForegroundRun::begin();
    // Spec §11.3: field names are checked against the declared schemas before anything runs, so
    // a typo costs one message instead of one per object.
    super::native::check(session, pipeline, source).map_err(Flow::Failed)?;

    let mut status = run_stage_list(session, &pipeline.head, source, pipeline.background)?;

    for chained in &pipeline.tail {
        let should_run = match chained.op {
            ono_parser::ChainOp::And => status.is_success(),
            ono_parser::ChainOp::Or => !status.is_success(),
        };
        if should_run {
            status = run_stage_list(session, &chained.list, source, pipeline.background)?;
        }
    }
    Ok(status)
}

pub(super) fn run_stage_list(
    session: &mut Session,
    list: &StageList,
    source: &str,
    background: bool,
) -> Eval<ExitStatus> {
    // Step 2 of the resolution order (ADR-0011) holds in every stage, not only the first: a call
    // after another stage reads that stage's stream through its body, and everything up to the last
    // such call is assembled into one stream (v0.4.1 §26.2, ADR-0951). A backgrounded line is the
    // job's to run, and `explain` in front of a pipeline explains it rather than running it.
    if !background
        && list
            .stages
            .first()
            .is_none_or(|first| !is_explain(session, first))
        && let Some(through) = super::native::function_stages(session, list)
            .into_iter()
            .rfind(|index| *index >= 1)
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        if interrupt_reached() {
            return Err(interrupted_flow_now());
        }
        return super::native::run_assembled(session, list, source, through);
    }

    // A backgrounded call needs an evaluator to run its body, and a job gets one of its own
    // (spec §18.4, ADR-0952).
    if background && !super::native::function_stages(session, list).is_empty() {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        return super::native::run_evaluated_job(session, list, source);
    }

    // Step 2 of the resolution order (ADR-0011): a user function wins over everything but a
    // keyword, and the keywords were the parser's.
    if !background
        && let Some(stage) = list.stages.first()
        && let Some(function) = called_function(session, stage)
    {
        return call_function(session, &function, list, source);
    }

    // `explain` answers with one `ono.execution-plan/1` and runs nothing (spec §15.3). With a
    // delimited subject — one quoted string, one block, one variable — it is a producer like any
    // other and the plan flows into the stages after it; written with bare words, its subject is
    // the rest of the list, as spec §11.3 spells it (ADR-0942).
    if let Some(first) = list.stages.first()
        && is_explain(session, first)
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("explain")));
        }
        let subject = crate::explain::subject(session, list, source)?;
        let plan = crate::explain::plan_value(
            session,
            &subject,
            crate::explain::names_glob_targets(list),
        )?;
        if crate::explain::is_delimited(first) {
            return super::native::run_seeded(session, list, source, vec![plan]);
        }
        let mut alone = list.clone();
        alone.stages.truncate(1);
        return super::native::run_seeded(session, &alone, source, vec![plan]);
    }

    // Spec §54: `NAME=value command …` sets the variable for this pipeline alone (ADR-0071 §2).
    if let Some((assignments, stripped)) = prefix_assignments(session, list, source)? {
        let previous: Vec<(String, Option<OsString>)> = assignments
            .iter()
            .map(|(name, _)| (name.clone(), session.env_var(name).map(OsStr::to_os_string)))
            .collect();
        for (name, value) in &assignments {
            session.set_env(name.as_str(), value.clone());
        }
        let outcome = run_stage_list(session, &stripped, source, background);
        for (name, value) in previous {
            match value {
                Some(value) => session.set_env(name, value),
                None => session.remove_env(&name),
            }
        }
        return outcome;
    }

    // Step 3: an alias is expanded exactly once and the result resolved again from the top
    // (ADR-0011, ADR-0070).
    if let Some((name, expanded)) = expand_alias(session, list, source) {
        let expanded = if background {
            format!("{expanded} &")
        } else {
            expanded
        };
        let parsed = ono_parser::parse(&expanded);
        let pipeline = parsed
            .program()
            .statements
            .first()
            .and_then(Statement::as_pipeline)
            .cloned()
            .ok_or_else(|| {
                Flow::Failed(
                    ErrorValue::new(
                        ErrorCode::ParseSyntax,
                        format!("the expansion of alias `{name}` is not a pipeline"),
                    )
                    .with_help(format!("`{name}` expands to `{expanded}`")),
                )
            })?;
        session.begin_expanding(name);
        let outcome = run_pipeline(session, &pipeline, &expanded);
        session.finish_expanding();
        return outcome;
    }

    // A name that belongs to a tier this build was compiled without is refused before anything
    // else resolves it, in whichever stage it stands: it is Ono's vocabulary, never a program's
    // to answer by accident (#127, ADR-0911). The full build refuses nothing here.
    if let Some(refusal) = list.stages.iter().find_map(crate::absent::claims) {
        return Err(Flow::Failed(refusal));
    }

    // `kill %N` names a job, and a job is the shell's (spec §18.1, §18.4; ADR-0071 §4). Any
    // other `kill` is the program or the native verb, untouched.
    if list.stages.len() == 1
        && let Some(stage) = list.stages.first()
        && is_job_kill(stage)
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("kill")));
        }
        let arguments = stage_arguments(session, stage, source)?;
        return builtin::kill_jobs(session, &arguments);
    }

    // `resolve command`, `get config` and `set config` are answered by the shell, which alone
    // sees every stage of the order and every configuration layer (ADR-0011, ADR-0093,
    // ADR-0094). Their values seed whatever follows, as a producer's stream would.
    if !background
        && let Some(stage) = list.stages.first()
        && let Some(request) = crate::meta::claims(stage)
    {
        let alone = list.stages.len() == 1;
        // A configuration file may set a value and nothing more: `get config` in one would
        // print, and a `set config` with stages after it would run them (ADR-0010).
        if session.mode() == Mode::Config && !(request == crate::meta::Request::SetConfig && alone)
        {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        let values = crate::meta::answer(session, stage, source, request)?;
        // `set config` on its own is as quiet as `set env`: a settings line prints nothing at
        // the prompt or in a file. Its ActionResult flows when something consumes it.
        if request == crate::meta::Request::SetConfig && alone && !session.capturing() {
            return Ok(ExitStatus::SUCCESS);
        }
        return super::native::run_seeded(session, list, source, values);
    }

    // v0.5 §4.2, §4.3, §4.8: `at`, `now` and `present` are the session's. `at` and `now` move the
    // temporal coordinate, which lives in this process and which the prompt reads before the next
    // line is typed; `present` runs one external program through the session's own executor. The
    // values they produce seed the pipeline after them, exactly as a producer's stream would
    // (ADR-0690).
    if !background
        && let Some(stage) = list.stages.first()
        && let Some(request) = crate::temporal::claims(stage)
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        let values = crate::temporal::answer(session, stage, source, request)?;
        return super::native::run_seeded(session, list, source, values);
    }

    // v0.6 §5.1: `plan` carries another command inside it, and that command has options of its
    // own. Binding every argument against `plan`'s contract would refuse the first inner option
    // with `type.unknown_field`, so the head is claimed here and the split is made where the
    // options end — the shape `sudo -u x cmd --flag` already has (ADR-0814). The plan it produces
    // seeds the pipeline after it, exactly as a producer's stream would.
    if !background
        && let Some(stage) = list.stages.first()
        && crate::change::claims(stage)
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        let values = crate::change::answer(session, stage, source, &[])?;
        return super::native::run_seeded(session, list, source, values);
    }

    // The link definitions of spec §21 are the session's too (ADR-0104): `add`, `set`, `rename`,
    // `remove` and `detach link` change the link table and the frame stack, and their
    // ActionResult seeds whatever follows.
    if !background
        && let Some(stage) = list.stages.first()
        && let Some(request) = crate::remote::claims(stage)
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        let values = crate::remote::answer(session, stage, source, request)?;
        return super::native::run_seeded(session, list, source, values);
    }

    // A single builtin stage runs in the shell itself: `cd` in a child moves a directory nobody
    // is standing in.
    if list.stages.len() == 1
        && let Some(stage) = list.stages.first()
        && let Some(name) = builtin_name(session, stage)
    {
        // The configuration check comes before the command runs, and covers builtins as well as
        // external programs. Only the declarative ones are allowed: ADR-0010 says configuration
        // "sets values, defines functions and aliases", and a check that stopped `touch` while
        // letting `cd`, `exit` and `jobs` through would be a claim the code did not keep.
        if session.mode() == Mode::Config && !builtin::allowed_in_config(name) {
            return Err(Flow::Failed(config_refusal(name)));
        }
        // A builtin writes through the shell's own output, so a redirection has to be applied
        // here rather than by a child that does not exist. Silently ignoring it would send the
        // output to the terminal while the user was told it went to a file.
        if let Some(redirection) = stage.redirections.first() {
            return Err(Flow::Failed(
                ErrorValue::new(
                    ErrorCode::TypeMismatch,
                    format!("`{name}` runs in the shell itself and cannot be redirected"),
                )
                .with_help(format!(
                    "`{name}` has no child process to redirect. Send it through a command that \
                     does: `{name} | to text > file`. The redirection at {} was not applied.",
                    redirection.span
                )),
            ));
        }

        let arguments = stage_arguments(session, stage, source)?;
        return builtin::run(session, name, &arguments);
    }

    // A builtin in a longer pipeline used to be handed to `exec`, which reported it as not found
    // and then reported the pipeline as successful. Where the name also exists as a program —
    // `true`, `false` — the program is what runs, which is what every other shell does and what
    // keeps `false | true` meaningful. Where it does not, saying so plainly is the least
    // surprising answer: `cd` changes the shell, so there is no process for a pipe to attach to.
    for stage in &list.stages {
        if let Some(name) = builtin_name(session, stage)
            && stage
                .head
                .name()
                .and_then(|head| resolve::find_on_path(session, head))
                .is_none()
        {
            return Err(Flow::Failed(
                ErrorValue::new(
                    ErrorCode::TypeMismatch,
                    format!("`{name}` runs in the shell itself and cannot be a pipeline stage"),
                )
                .with_help(
                    "the shell's own commands change the shell, so there is no process for a pipe \
                     to attach to",
                ),
            ));
        }
    }

    // `enter` inside a pipeline, in either of spec §14.3's spellings. `… | enter socket`: the
    // object to enter arrives through the pipeline, so the stages before it run as the native
    // pipeline they are, with their result kept for the frame instead of shown (ADR-0075).
    // `enter user root | to json`: every `enter <target>` contract declares `output:
    // ono.context/1`, so the stages after it read the frame it pushed, as `get context` would
    // show it on top of the stack (#290). Both change the session either way: the frame stays.
    if list.stages.len() > 1
        && let Some((index, stage)) = list.stages.iter().enumerate().find(|(_, stage)| {
            matches!(
                crate::context::claims(stage),
                Some(crate::context::Request::Enter)
            )
        })
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        let depth_before = session.frames().len();
        if index == 0 {
            crate::context::enter(session, stage, source)?;
        } else {
            let head = &list.stages[..index];
            let prefix = StageList {
                stages: head.to_vec(),
                span: Span::new(
                    list.span.start(),
                    head.last()
                        .map_or(list.span.end(), |stage| stage.span.end()),
                ),
            };
            let values = super::native::run_collecting(session, &prefix, source)?;
            crate::context::enter_piped(session, stage, source, &values)?;
        }
        if index + 1 == list.stages.len() {
            return Ok(ExitStatus::SUCCESS);
        }
        // The value is the frame this `enter` pushed. A spatial move that pushed none — `enter
        // /etc/hostname` stands on the file without narrowing anything — yields nothing, which
        // is what `ono.place.enter` declares.
        let frames = session.frames();
        let pushed = (frames.len() > depth_before)
            .then(|| frames.last())
            .flatten()
            .map(|top| ono_command::context_frame_record(frames.len() as i128, &top.frame));
        return super::native::run_seeded_from(
            session,
            list,
            source,
            index + 1,
            pushed.into_iter().collect(),
        );
    }

    // `get link | remove link`, `get plugin | verify plugin`: a shell-answered command reached
    // through a pipe (ADR-0118). The stages before it run as the native pipeline they are, their
    // values are the command's targets, and what it produces seeds the stages after it — exactly
    // as the head form does. A command whose contract declares no stream input is refused before
    // anything runs, with the head form named.
    if !background && let Some((index, piped)) = crate::piped::claims(list) {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        return crate::piped::run(session, list, source, index, piped);
    }

    // `enter` and `leave` change what later commands mean, which is session state: the same
    // reason `cd` runs in the shell (spec §14.1, ADR-0023).
    if list.stages.len() == 1
        && let Some(stage) = list.stages.first()
        && let Some(request) = crate::context::claims(stage)
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        return match request {
            crate::context::Request::Enter => crate::context::enter(session, stage, source),
            crate::context::Request::Leave => crate::context::leave(session, stage, source),
            crate::context::Request::Link => crate::context::link(session, stage, source),
            crate::context::Request::LoadPlugin => {
                let words: Vec<String> = stage_arguments(session, stage, source)?
                    .iter()
                    .map(|word| word.to_string_lossy().into_owned())
                    .collect();
                let (id, options) = crate::plugins::LoadOptions::from_words(&words);
                match id {
                    Some(id) => crate::plugins::load_plugin_with(session, &id, &options),
                    None => Err(Flow::Failed(
                        ErrorValue::new(
                            ErrorCode::ResolveTargetNotFound,
                            "`load plugin` needs the package to load",
                        )
                        .with_help("`get plugin` lists the installed set (spec §31.8)"),
                    )),
                }
            }
        };
    }

    // `each { … }` with a block runs in the shell: a block holds statements, and a statement may
    // run a command, which the transform engine cannot (spec §19.4, ADR-0071 §1). Since v0.4.1 it
    // runs *as a stage of its own pipeline* rather than in front of one — the native path below
    // assembles it and drives it item by item (§25.1, ADR-0480) — so all that is left here is the
    // one shape that has no pipeline to be a stage of.
    if !background && each_block_stage(list) == Some(0) {
        return Err(Flow::Failed(
            ErrorValue::new(
                ErrorCode::TypeMismatch,
                "`each` needs a stream of values to run its block over, and none reaches it",
            )
            .with_help("put a producer in front of it: `get service | where … | each { … }`"),
        ));
    }

    // A KUANG/11 management command that must both show its record and decide the run's status
    // — `verify plugin` — runs in the shell and seeds the pipeline after it (ADR-0108 §2).
    if !background
        && let Some(stage) = list.stages.first()
        && let Some(request) = crate::plugins::claims(stage)
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        let words: Vec<String> = stage_arguments(session, stage, source)?
            .iter()
            .map(|word| word.to_string_lossy().into_owned())
            .collect();
        let produced = crate::plugins::run(session, request, &words)?;
        let status = super::native::run_seeded(session, list, source, produced.values)?;
        if let Some(failure) = produced.failure {
            crate::terminal::reporter().error(&failure);
            return Ok(ExitStatus::FAILURE);
        }
        return Ok(status);
    }

    // A `<package>:command` head invokes a loaded KUANG/11 package's contribution (spec §31.22,
    // ADR-0011's module namespace). The values it streams seed the rest of the pipeline exactly
    // as a native producer's would.
    if !background
        && let Some(stage) = list.stages.first()
        && let StageHead::Command(name) = &stage.head
        && let Some(namespace) = name.namespace.as_deref()
        && Namespace::from_prefix(Some(namespace)).is_none()
        && crate::plugins::loaded_package(session, namespace).is_some()
    {
        let words = stage_arguments(session, stage, source)?;
        let command = name.name.clone();
        let namespace = namespace.to_owned();
        let values = crate::plugins::invoke(session, &namespace, &command, &words)?;
        return super::native::run_seeded(session, list, source, values);
    }

    // Spec §31.68: a command an installed package *declared* is in the registry before any of
    // that package's code has run, and "invoking the command triggers policy negotiation and
    // load". Both spellings reach it — the bare `get echo-item` the registry resolves, and the
    // qualified `echo:emit` of §31.66 — and neither starts anything until it is invoked. A
    // package that declares nothing has no placeholder to invoke, so `<package>:command` is
    // still a refusal there: the shell does not start a package to discover whether a name
    // exists, which is the cost lazy loading exists to avoid.
    if !background
        && let Some(stage) = list.stages.first()
        && let StageHead::Command(name) = &stage.head
    {
        let contributed = match name.namespace.as_deref() {
            Some(namespace) if Namespace::from_prefix(Some(namespace)).is_none() => {
                crate::plugins::contributed_by_namespace(namespace, &name.name)
            }
            Some(_) => None,
            None => crate::plugins::contributed_command(stage),
        };
        if let Some(contract) = contributed {
            let mut words = stage_arguments(session, stage, source)?;
            // The target word is how the registry resolved the command, not an argument to it.
            if name.namespace.is_none()
                && contract.target().is_some_and(|target| {
                    stage
                        .arguments
                        .first()
                        .and_then(ono_parser::Argument::as_word)
                        == Some(target)
                })
                && !words.is_empty()
            {
                words.remove(0);
            }
            return match crate::plugins::invoke_contributed(session, contract, &words)? {
                crate::plugins::Answered::Values(values) => {
                    super::native::run_seeded(session, list, source, values)
                }
                // A declared unbounded answer continues the pipeline as a stream rather than
                // being read to an end that does not come (ADR-0588). `false` because nothing
                // upstream of this stage ran: a contributed target is the head of its pipeline,
                // so there is no earlier mutation to have reported a failed row.
                crate::plugins::Answered::Live(stream) => {
                    super::native::run_piped(session, list, source, stream, false)
                }
            };
        }
    }

    // A backgrounded line headed by a package's qualified command is a job, whatever follows it:
    // its evaluator runs the head through the branches above. Alone, the head is no native stage,
    // so it used to reach the program path and be refused as an unknown namespace, while the same
    // command with `| to json` after it ran (v0.6.5 review S-F3).
    if background
        && let Some(stage) = list.stages.first()
        && let StageHead::Command(name) = &stage.head
        && let Some(namespace) = name.namespace.as_deref()
        && Namespace::from_prefix(Some(namespace)).is_none()
        && (crate::plugins::loaded_package(session, namespace).is_some()
            || crate::plugins::contributed_by_namespace(namespace, &name.name).is_some())
    {
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        return super::native::run_evaluated_job(session, list, source);
    }

    // A pipeline may start with a value instead of a command: `$hot | where …`, `@-1 | count`
    // (spec §10.2, §20.2). The head is evaluated once and a list splices, because a list *is*
    // several values (ADR-0019); everything after it runs as if a producer had streamed them.
    if !background
        && let Some(stage) = list.stages.first()
        && let StageHead::Value(expression) = &stage.head
    {
        let expression = expression.clone();
        let value = eval_expr(session, &expression, source)?;
        let seed = match value {
            Value::List(items) => items.to_vec(),
            other => vec![other],
        };
        return super::native::run_seeded(session, list, source, seed);
    }

    // `jump @pin`, `jump <kind>/<key>` and `find place --type/--role` may name a kind of place an
    // installed, lazy KUANG/11 package contributes; the package is loaded before they run, as
    // its own contributed command would load it (spec §31.68, #129, ADR-1005).
    #[cfg(all(feature = "spatial", feature = "kuang"))]
    if !background {
        crate::spatial::lazy::load_contributors(session, list, source);
    }

    // A pipeline with a native command in it runs through the object pipeline of spec §5, which
    // threads bytes across the boundary of spec §12.3 where a child process sits on one side.
    // So does an all-external pipeline whose last stage an adapter renders at the terminal
    // (spec v0.3 §1.4), which is what makes `lsblk` typed at the prompt a table.
    if super::native::claims(session, list)
        || (!background && !session.capturing() && super::native::adapts_at_terminal(session, list))
    {
        // A pipeline the shell has already been told to abandon is not started. Inside a block
        // this is the cancellation point between two items: the driver is away from its runtime
        // while an item runs, so the item itself has to be the thing that looks (v0.5 §32.6).
        if !background && interrupt_reached() {
            return Err(interrupted_flow_now());
        }
        // A native command is as much "running something" as a child process is: `set file`
        // reaches the registry now (ADR-0068), and a configuration file that could change a
        // file's mode would be a startup script wearing a settings file's name (ADR-0010).
        if session.mode() == Mode::Config {
            return Err(Flow::Failed(config_refusal("this command")));
        }
        if background {
            // Spec §18.4: a backgrounded native pipeline is a job — listed, addressable,
            // stoppable — never a hidden thread (ADR-0024).
            return super::native::run_background(session, list, source);
        }
        return super::native::run(session, list, source);
    }

    if session.mode() == Mode::Config {
        return Err(Flow::Failed(config_refusal("this command")));
    }

    // v0.5 §4.8: "Arbitrary external programs execute in the present and may have side effects.
    // Therefore they MUST NOT run directly while historical context is active." Every earlier
    // branch has already claimed the pipelines that are the shell's own, so what reaches here is
    // exactly the arbitrary external program the rule is about. `present <command>` is the
    // explicit escape hatch, and it runs the same pipeline with the refusal lifted for its own
    // dynamic extent (§4.8, ADR-0692).
    if let Some(refusal) = crate::temporal::present_only_refusal(list, source) {
        return Err(Flow::Failed(refusal));
    }

    // A stopped job starts no program after the one its stop already signalled (ADR-0952).
    if session.is_background_job() && interrupt_reached() {
        return Err(interrupted_flow_now());
    }

    // A pipeline being captured hands its stdout to the capture rather than the terminal: the
    // text is the value of `(echo hi)` (ADR-0069).
    if !background && session.capturing() {
        let indices: Vec<usize> = (0..list.stages.len()).collect();
        let (_, status, _) = run_external_segment(session, list, &indices, source, None, true)?;
        return Ok(status);
    }

    let mut built = ono_process::Pipeline::new();
    for stage in &list.stages {
        built = built.stage(build_command(session, stage, source)?);
    }

    if background {
        let id = session
            .executor()
            .run_background(&built)
            .map_err(process_error)?;
        session.note_job_started(id.number());
        ono_core::diagnostic!("[{id}]");
        return Ok(ExitStatus::SUCCESS);
    }

    let outcome = session
        .executor()
        .run_foreground(&built)
        .map_err(process_error)?;

    // A stage that could not be started reports both a status and a structured reason. The
    // reason is what the user needs — "no such file" beats "exited 1" — so it is raised rather
    // than left on the outcome for nobody to read.
    if let ono_process::ForegroundOutcome::Completed(completed) = &outcome
        && let Some(failure) = completed.failure()
    {
        return Err(Flow::FailedWith(
            ErrorValue::new(failure.code(), failure.message().to_owned()),
            outcome.status(),
        ));
    }
    Ok(outcome.status())
}

/// Runs a run of adjacent external stages, threading bytes into and out of it.
///
/// Adjacent child processes are joined to each other by real pipes, exactly as before: ADR-0013
/// keeps `yes | head -1` a genuine `SIGPIPE` rather than a buffer the shell drains. Bytes only
/// pass through the shell where a native stage sits on one side of the boundary.
///
/// # Errors
///
/// The structured error of whichever stage could not be built or started.
pub fn run_external_segment(
    session: &mut Session,
    list: &StageList,
    indices: &[usize],
    source: &str,
    input: Option<Vec<u8>>,
    last: bool,
) -> Eval<(Option<Vec<u8>>, ExitStatus, Option<HandOver>)> {
    if session.mode() == Mode::Config {
        return Err(Flow::Failed(config_refusal("this command")));
    }
    if session.is_background_job() && interrupt_reached() {
        return Err(interrupted_flow_now());
    }

    let captured = last && session.capturing();
    let capture = !last || captured;
    let mut built = ono_process::Pipeline::new();
    for (position, index) in indices.iter().enumerate() {
        let mut command = build_command(session, &list.stages[*index], source)?;
        if position == 0
            && let Some(bytes) = input.clone()
        {
            command = command.stdin(ono_process::Input::Bytes(bytes));
        }
        if position + 1 == indices.len() && capture {
            // Every byte a program's output is collected into is bounded by the command's capture
            // ceiling (§23.4): a program that writes without end is cut off there instead of
            // growing the shell until the allocator aborts it (reviews R4, S2).
            command = command.stdout(ono_process::Output::CaptureAtMost(capture_room(session)));
        }
        built = built.stage(command);
    }

    let outcome = session
        .executor()
        .run_foreground(&built)
        .map_err(process_error)?;

    if let ono_process::ForegroundOutcome::Completed(completed) = &outcome
        && let Some(failure) = completed.failure()
    {
        return Err(Flow::FailedWith(
            ErrorValue::new(failure.code(), failure.message().to_owned()),
            outcome.status(),
        ));
    }

    let bytes = capture.then(|| {
        outcome
            .completed()
            .and_then(|completed| completed.stages().last())
            .map(|stage| stage.stdout.clone())
            .unwrap_or_default()
    });
    if captured {
        session.capture_text(bytes.as_deref().unwrap_or_default())?;
        return Ok((None, outcome.status(), None));
    }
    let held = match &bytes {
        Some(bytes) => Some(refuse_past_capture_room(session, bytes).map_err(Flow::Failed)?),
        None => None,
    };
    Ok((bytes, outcome.status(), held))
}

/// Runs an external segment whose last stage is adapted: the same pipeline, with the last
/// command replaced by the adapter's plan and its stdout captured for decoding (ADR-0057).
///
/// # Errors
///
/// As [`run_external_segment`]: the child's own failure, with its status (spec v0.3 §1.20).
pub fn run_adapted_segment(
    session: &mut Session,
    list: &StageList,
    indices: &[usize],
    source: &str,
    input: Option<Vec<u8>>,
    plan: &ono_adapter::AdapterPlan,
) -> Eval<(Vec<u8>, ExitStatus, HandOver)> {
    let built = adapted_pipeline(
        session,
        list,
        indices,
        source,
        input,
        plan,
        ono_process::Output::CaptureAtMost(capture_room(session)),
    )?;
    let outcome = session
        .executor()
        .run_foreground(&built)
        .map_err(process_error)?;
    relay_filtered_stderr(plan, &outcome);
    if let ono_process::ForegroundOutcome::Completed(completed) = &outcome
        && let Some(failure) = completed.failure()
    {
        return Err(Flow::FailedWith(
            ErrorValue::new(failure.code(), failure.message().to_owned()),
            outcome.status(),
        ));
    }
    let bytes = outcome
        .completed()
        .and_then(|completed| completed.stages().last())
        .map(|stage| stage.stdout.clone())
        .unwrap_or_default();
    let held = refuse_past_capture_room(session, &bytes).map_err(Flow::Failed)?;
    Ok((bytes, outcome.status(), held))
}

/// How many bytes of a program's output the shell may still collect in this command: what the
/// command's capture ceiling has left (§23.4).
fn capture_room(session: &Session) -> u64 {
    let budget = session.capture_budget();
    budget
        .max_bytes()
        .saturating_sub(budget.consumed_bytes())
        .saturating_sub(session.handed_over())
}

/// The structured refusal of §21.4 for collected program output that passed [`capture_room`]:
/// the program was cut off at the ceiling, and its truncated output is not handed on.
///
/// What passes is held against the command's ceiling until the native stage after it has read it
/// (the caller releases it then): hand-overs held at the same time stay under one ceiling
/// together, and one already read no longer counts (reviews X4, Y1).
fn refuse_past_capture_room(session: &mut Session, bytes: &[u8]) -> Result<HandOver, ErrorValue> {
    session.hold_hand_over(bytes.len() as u64)
}

/// Starts an adapted segment whose records are decoded while it runs (ADR-0059): the last
/// stage's stdout is handed back as a pipe, the terminal stays with the shell.
///
/// # Errors
///
/// A stage that could not be started, with its status.
pub fn start_adapted_segment(
    session: &mut Session,
    list: &StageList,
    indices: &[usize],
    source: &str,
    input: Option<Vec<u8>>,
    plan: &ono_adapter::AdapterPlan,
) -> Eval<ono_process::Foreground> {
    let built = adapted_pipeline(
        session,
        list,
        indices,
        source,
        input,
        plan,
        ono_process::Output::Pipe,
    )?;
    let started = session
        .executor()
        .start_piped(&built)
        .map_err(process_error)?;
    if let Some(failure) = started.failure() {
        let error = ErrorValue::new(failure.code(), failure.message().to_owned());
        let outcome = session
            .executor()
            .finish_foreground(started)
            .map_err(process_error)?;
        return Err(Flow::FailedWith(error, outcome.status()));
    }
    Ok(started)
}

pub(super) fn adapted_pipeline(
    session: &mut Session,
    list: &StageList,
    indices: &[usize],
    source: &str,
    input: Option<Vec<u8>>,
    plan: &ono_adapter::AdapterPlan,
    stdout: ono_process::Output,
) -> Eval<ono_process::Pipeline> {
    if session.mode() == Mode::Config {
        return Err(Flow::Failed(config_refusal("this command")));
    }
    let mut built = ono_process::Pipeline::new();
    for (position, index) in indices.iter().enumerate() {
        let stage = &list.stages[*index];
        let adapted = position + 1 == indices.len();
        let mut command = if adapted {
            adapted_command(session, stage, plan, source)?
        } else {
            build_command(session, stage, source)?
        };
        if position == 0 {
            if let Some(bytes) = input.clone() {
                command = command.stdin(ono_process::Input::Bytes(bytes));
            } else if adapted && plan.stdin() == ono_adapter::StdinMode::Null {
                command = command.stdin(ono_process::Input::Null);
            }
        }
        if adapted {
            command = command.stdout(stdout);
            // An adapter that declares a stderr protocol gets the child's stderr collected, so
            // the declared diagnostics can be held back and the rest written out once the child
            // has ended (ADR-0966). A live stream keeps its stderr live; the contract refuses
            // the combination, and this guards the same line.
            let contract = plan.invocation().plan();
            if !contract.stderr_filter().is_empty() && !contract.is_unbounded() {
                command = command.stderr(ono_process::Output::Capture);
            }
        }
        built = built.stage(command);
    }
    Ok(built)
}

/// Writes out what an adapted child said on stderr, less the lines its adapter declared as
/// diagnostics about something the invocation did not ask about (spec v0.3 §1.20, ADR-0966).
///
/// Only a child that succeeded has anything held back: a failing child's stderr says why it
/// failed, and every line of it is passed through. Nothing is written for a child whose stderr
/// was inherited, because nothing was collected.
pub fn relay_filtered_stderr(
    plan: &ono_adapter::AdapterPlan,
    outcome: &ono_process::ForegroundOutcome,
) {
    let Some(completed) = outcome.completed() else {
        return;
    };
    let Some(stage) = completed.stages().last() else {
        return;
    };
    if stage.stderr.is_empty() {
        return;
    }
    let succeeded = completed.status() == ExitStatus::SUCCESS;
    let contract = plan.invocation().plan();
    let text = String::from_utf8_lossy(&stage.stderr);
    let mut err = std::io::stderr().lock();
    for line in text.lines() {
        if succeeded && contract.holds_back_stderr_line(line) {
            continue;
        }
        let _ = std::io::Write::write_all(&mut err, format!("{line}\n").as_bytes());
    }
}

/// The command an adapter's plan describes: the pinned executable, the plan's argv, the plan's
/// environment on top of the session's, and the stage's own redirections (spec v0.3 §1.7).
pub(super) fn adapted_command(
    session: &mut Session,
    stage: &Stage,
    plan: &ono_adapter::AdapterPlan,
    source: &str,
) -> Eval<Command> {
    let mut command = Command::new(plan.executable().as_os_str())
        .args(plan.argv().iter().skip(1).map(OsString::from))
        .current_dir(session.cwd())
        .env_clear();
    if session.is_background_job() {
        command = command.stdin(ono_process::Input::Null);
    }
    for (name, value) in session.env() {
        command = command.env(name, value);
    }
    for (name, value) in plan.env() {
        command = command.env(OsString::from(name), OsString::from(value));
    }
    for redirection in &stage.redirections {
        command = command.redirect(build_redirect(session, redirection, source)?);
    }
    Ok(command)
}

/// Opens the file a stage's redirections send its output to, if any.
///
/// A native stage writes through the shell rather than through a child, so its redirection has to
/// be applied here. Only the output forms are meaningful: a native producer reads no bytes.
///
/// # Errors
///
/// The structured error of a redirection that cannot be understood or a file that cannot be
/// opened.
pub fn output_destination(
    session: &mut Session,
    stage: &Stage,
    source: &str,
) -> Eval<Option<std::fs::File>> {
    let Some(redirection) = stage.redirections.last() else {
        return Ok(None);
    };
    // The same reading of a redirection a child process gets, so `> f` means one thing in the
    // shell however the stage on its left is run.
    let (path, append) = match build_redirect(session, redirection, source)? {
        Redirect::Write { path, .. } => (path, false),
        Redirect::Append { path, .. } => (path, true),
        Redirect::Read { .. } | Redirect::Duplicate { .. } => {
            return Err(Flow::Failed(
                ErrorValue::new(
                    ErrorCode::TypeMismatch,
                    "a native command's output can only be sent to a file",
                )
                .with_help("send it through `to json` into a program to redirect it any other way"),
            ));
        }
    };

    // A job's redirection opens its file in the job's directory, as its programs' do (ADR-0957).
    let path = session.anchored_path(&path);
    let mut options = std::fs::OpenOptions::new();
    options.create(true).write(true);
    if append {
        options.append(true);
    } else {
        options.truncate(true);
    }
    options.open(&path).map(Some).map_err(|error| {
        Flow::Failed(ErrorValue::new(
            ErrorCode::IoNotFound,
            format!("cannot open {}: {error}", path.display()),
        ))
    })
}

/// A redirection with no descriptor written means the obvious one: 0 for input, 1 for output.
pub(super) fn descriptor_for(redirection: &Redirection) -> u16 {
    match redirection.fd {
        Some(written) => narrow_fd(written),
        None => match redirection.op {
            RedirectOp::Read | RedirectOp::DupRead => 0,
            _ => 1,
        },
    }
}

/// Descriptor numbers above the process limit cannot exist; saturating keeps a nonsensical one
/// from wrapping into a real descriptor.
pub(super) fn narrow_fd(number: u32) -> u16 {
    u16::try_from(number).unwrap_or(u16::MAX)
}

/// Whether `name` spells one of the value model's type names.
pub(super) fn is_type_name(name: &str) -> bool {
    matches!(
        name,
        "null"
            | "bool"
            | "int"
            | "float"
            | "decimal"
            | "string"
            | "bytes"
            | "path"
            | "timestamp"
            | "duration"
            | "bytesize"
            | "percent"
            | "regex"
            | "uuid"
            | "ip"
            | "ipnetwork"
            | "port"
            | "list"
            | "map"
            | "record"
            | "error"
    )
}

/// Why a configuration file may not run `what` (ADR-0010).
pub(super) fn config_refusal(what: &str) -> ErrorValue {
    ErrorValue::new(
        ErrorCode::SafetyPolicyDenied,
        format!("a configuration file may not run {what}"),
    )
    .with_help(
        "configuration is declarative: it sets values with `set`, removes them with `remove`, and \
         defines functions and aliases. It runs nothing else — not an external command, and not \
         one of the shell's own (ADR-0010).",
    )
}

pub(super) fn process_error(error: ono_process::Error) -> Flow {
    Flow::Failed(ErrorValue::new(error.code(), error.message().to_owned()))
}

/// Whether `stage` is `explain` — the shell's own, bare or spelled `ono:explain` — rather than a
/// function or a program that shares the name (ADR-0011, ADR-0942).
pub(crate) fn is_explain(session: &Session, stage: &Stage) -> bool {
    if let StageHead::Command(name) = &stage.head
        && name.namespace.as_deref() == Some("ono")
        && name.name == "explain"
    {
        return true;
    }
    builtin_name(session, stage) == Some("explain")
}

pub(super) fn builtin_name(session: &Session, stage: &Stage) -> Option<&'static str> {
    let StageHead::Command(name) = &stage.head else {
        return None;
    };
    let namespace = Namespace::from_prefix(name.namespace.as_deref())?;
    if matches!(namespace, Namespace::External) {
        return None;
    }
    match resolve::resolve(session, namespace, &name.name) {
        Ok(Resolution::Builtin(builtin)) => resolve::builtin_for(builtin, first_word(stage)),
        _ => None,
    }
}

/// The literal word after the head, which decides whether `set`/`remove` are the shell's.
/// The registry's refusal when `head` is a verb it knows and only the target word is wrong.
///
/// `None` when the registry does not know the verb at all, or when it would answer something
/// else: nothing here invents a reason the registry did not give (ADR-0217).
pub(super) fn registry_target_refusal(head: &str, arguments: &[Argument]) -> Option<ErrorValue> {
    let registry = super::native::registry().ok()?;
    let error = registry.resolve(head, arguments).err()?;
    (error.code() == ErrorCode::ResolveTargetNotFound).then_some(error)
}

/// The registry's refusal for a stage whose head is a native verb with a target it has no command
/// for, and which no function, alias, builtin or program answers to either: `get history` is
/// refused alike alone and inside a pipeline, never taken for a program `get` to adapt (ADR-0217,
/// ADR-1297).
pub(super) fn unknown_native_target(session: &Session, stage: &Stage) -> Option<ErrorValue> {
    let StageHead::Command(name) = &stage.head else {
        return None;
    };
    if name.namespace.is_some() {
        return None;
    }
    let refusal = registry_target_refusal(&name.name, &stage.arguments)?;
    resolve::resolve(session, Namespace::Any, &name.name)
        .is_err()
        .then_some(refusal)
}

pub(super) fn first_word(stage: &Stage) -> Option<&str> {
    stage
        .arguments
        .first()
        .and_then(ono_parser::Argument::as_word)
}

/// Builds the external command one stage describes.
///
/// Everything that reaches here becomes a child process — a stage the shell runs itself has
/// already been handled — so a name that is both a builtin and a program on `PATH` resolves to
/// the program. That is what keeps `false | true` meaningful.
pub(super) fn build_command(session: &mut Session, stage: &Stage, source: &str) -> Eval<Command> {
    let StageHead::Command(name) = &stage.head else {
        return Err(Flow::Failed(ErrorValue::new(
            ErrorCode::ResolveCommandNotFound,
            "this stage has no command to run",
        )));
    };

    // `raw <program> …` runs the program on PATH and nothing else, with the arguments exactly as
    // typed (spec v0.3 §1.17, ADR-0054). The keyword wins over a program called `raw`, as
    // `explain` does; `exec:raw` reaches such a program.
    if name.namespace.is_none() && name.name == ono_adapter::ADAPT {
        // The native runner claims every `adapt` stage; reaching here means the stage had
        // nothing to adapt — `adapt` alone — or a form the runner does not take (a
        // background job), and a forced adaptation never runs as a plain program.
        let arguments = stage_arguments(session, stage, source)?;
        return Err(Flow::Failed(
            ErrorValue::new(
                ErrorCode::ResolveCommandNotFound,
                if arguments.is_empty() {
                    "`adapt` needs a program to adapt".to_owned()
                } else {
                    "`adapt` cannot run here".to_owned()
                },
            )
            .with_help(
                "`adapt <program> [arguments]` forces the program's output into values \
                 (spec v0.3 §1.18); run it in the foreground",
            ),
        ));
    }
    if name.namespace.is_none() && name.name == ono_adapter::RAW {
        let mut arguments = stage_arguments(session, stage, source)?;
        if arguments.is_empty() {
            return Err(Flow::Failed(
                ErrorValue::new(
                    ErrorCode::ResolveCommandNotFound,
                    "`raw` needs a program to run",
                )
                .with_help(
                    "`raw <program> [arguments]` runs the program with nothing between it and \
                     the terminal: no argv rewrite, no decoder, no renderer (spec v0.3 §1.17)",
                ),
            ));
        }
        let program = arguments.remove(0).to_string_lossy().into_owned();
        let resolution =
            resolve::resolve(session, Namespace::External, &program).map_err(|error| {
                Flow::Failed(error.with_help(format!(
                    "`raw` runs programs only; `{program}` is not one on PATH"
                )))
            })?;
        return assemble_command(session, &resolution, arguments, stage, source);
    }

    let namespace = Namespace::from_prefix(name.namespace.as_deref()).ok_or_else(|| {
        Flow::Failed(
            ErrorValue::new(
                ErrorCode::ResolveCommandNotFound,
                format!(
                    "unknown namespace `{}`",
                    name.namespace.as_deref().unwrap_or_default()
                ),
            )
            .with_help(
                "the namespaces are `ono:`, `exec:`, `fn:` and a loaded package's name \
                 (ADR-0011, spec §31.22)",
            ),
        )
    })?;

    let namespace = if namespace == Namespace::Any
        && resolve::builtin_for(&name.name, first_word(stage)).is_some()
    {
        Namespace::External
    } else {
        namespace
    };

    let resolution = resolve::resolve(session, namespace, &name.name).map_err(|error| {
        // A head word the registry knows as a verb was refused for its target word, not for
        // itself: `trace group root` is `trace` with a target it has no command for. Reporting
        // the verb as missing after the search reached `PATH` hides what was wrong, so the
        // registry's own refusal — which names the target and its near misses — is the answer
        // (spec §15.4, ADR-0217).
        if let Some(refusal) = registry_target_refusal(&name.name, &stage.arguments) {
            return Flow::Failed(refusal);
        }
        let suggestions = resolve::suggestions(session, &name.name);
        let error = if suggestions.is_empty() {
            error
        } else {
            error.with_help(format!("did you mean: {}", suggestions.join(", ")))
        };
        Flow::Failed(error)
    })?;

    let arguments = stage_arguments(session, stage, source)?;
    assemble_command(session, &resolution, arguments, stage, source)
}

pub(super) fn assemble_command(
    session: &mut Session,
    resolution: &resolve::Resolution,
    arguments: Vec<OsString>,
    stage: &Stage,
    source: &str,
) -> Eval<Command> {
    let mut command = Command::new(resolve::program_of(resolution))
        .args(arguments)
        .current_dir(session.cwd())
        .env_clear();
    // Spec §18.4: a background job does not read the terminal. Its programs read an empty input
    // unless the pipeline gives them one, which a pipe or a redirection still does.
    if session.is_background_job() {
        command = command.stdin(ono_process::Input::Null);
    }
    for (name, value) in session.env() {
        command = command.env(name, value);
    }
    for redirection in &stage.redirections {
        command = command.redirect(build_redirect(session, redirection, source)?);
    }
    Ok(command)
}

pub(super) fn build_redirect(
    session: &mut Session,
    redirection: &Redirection,
    source: &str,
) -> Eval<Redirect> {
    let target = match &redirection.target {
        RedirectTarget::Word(word) => {
            let expanded = expand::expand_to_one(session, &word.text)?;
            PathBuf::from(expanded)
        }
        RedirectTarget::Value(expression) => {
            let value = eval_expr(session, expression, source)?;
            PathBuf::from(OsString::from(text_of(&value)?))
        }
        RedirectTarget::Fd(descriptor) => {
            let fd = descriptor_for(redirection);
            return Ok(Redirect::Duplicate {
                fd: Fd::new(fd),
                from: Fd::new(narrow_fd(*descriptor)),
            });
        }
        RedirectTarget::Error(_) => {
            return Err(Flow::Failed(ErrorValue::new(
                ErrorCode::ParseSyntax,
                "this redirection has no target",
            )));
        }
    };

    let descriptor = descriptor_for(redirection);

    Ok(match redirection.op {
        RedirectOp::Read => Redirect::read_from(Fd::new(descriptor), target),
        RedirectOp::Write => Redirect::write_to(Fd::new(descriptor), target),
        RedirectOp::Append => Redirect::append_to(Fd::new(descriptor), target),
        RedirectOp::DupRead | RedirectOp::DupWrite => {
            return Err(Flow::Failed(ErrorValue::new(
                ErrorCode::ParseSyntax,
                "a duplicating redirection needs a descriptor on its right",
            )));
        }
    })
}

/// A stage's argument text and its words-mode reading, for a stage handed to a program.
pub(super) fn argument_region<'a>(
    stage: &Stage,
    source: &'a str,
) -> Option<(Vec<Argument>, &'a str)> {
    let first = stage.arguments.first()?.span();
    let last = stage.arguments.last()?.span();
    let region = source.get(first.start() as usize..last.end() as usize)?;
    Some((ono_parser::words_arguments(region), region))
}

/// Expands a stage's arguments into the argv an external command receives.
///
/// A list contributes one argument per element, because it *is* several values; nothing else
/// contributes more than one (ADR-0019).
///
/// A stage the parser read in expression mode — because the registry declares a native command
/// of that name — and that resolution then handed to a program is read back as the words the
/// user typed: `printf … | sort -r` is coreutils `sort` with the flag `-r`, not a native sort
/// negating a field called `r` (ADR-0028, ADR-0260).
pub fn stage_arguments(session: &mut Session, stage: &Stage, source: &str) -> Eval<Vec<OsString>> {
    // The whole argument region, re-read in words mode, when the parse mode was decided by a
    // native head the resolution did not choose (ADR-0260). Nothing else is re-read: a
    // words-mode stage was already read as words.
    let rewritten = (stage.mode == ono_parser::ArgMode::Expression)
        .then(|| argument_region(stage, source))
        .flatten();
    let (arguments, source) = match &rewritten {
        Some((arguments, region)) => (arguments.as_slice(), *region),
        None => (stage.arguments.as_slice(), source),
    };
    let mut argv = Vec::new();
    for argument in arguments {
        match argument {
            Argument::Word(word) => argv.extend(expand::expand_word(session, &word.text)?),
            Argument::Option(option) => match &option.value {
                Some(value) => {
                    let text = text_of(&eval_expr(session, value, source)?)?;
                    argv.push(OsString::from(format!("--{}={text}", option.name)));
                }
                None => argv.push(OsString::from(format!("--{}", option.name))),
            },
            Argument::Value(expression) => {
                let value = eval_expr(session, expression, source)?;
                match value {
                    Value::List(items) => {
                        for item in items.iter() {
                            argv.push(OsString::from(text_of(item)?));
                        }
                    }
                    single => argv.push(OsString::from(text_of(&single)?)),
                }
            }
            Argument::Error(_) => {
                return Err(Flow::Failed(ErrorValue::new(
                    ErrorCode::ParseSyntax,
                    "this argument could not be read",
                )));
            }
        }
    }
    Ok(argv)
}
