//! Foregrounding a native job: its rendering comes back, and Ctrl-C ends it (ADR-0024).

use ono_core::ExitStatus;
use ono_render::{Layout, Renderer, Theme, View};
use ono_value::Value;

use crate::eval::{Eval, Flow};
use crate::session::Session;

/// Stops native job `number` without reattaching it (`kill %N`, ADR-0071 §4).
///
/// The job's evaluator is cancelled and the process group it waits on, if any, is signalled —
/// the same cancellation Ctrl-C performs on a foreground run. The job leaves the table once it
/// has ended; a job whose evaluator is still waiting on a child that has not stopped stays
/// listed, so the thread and the process are never left running untracked (review C2).
///
/// # Errors
///
/// A structured error when no such job exists.
pub fn stop(session: &mut Session, number: u32) -> Eval<()> {
    let Some(job) = session.native_job(number) else {
        return Err(no_such_job(number));
    };
    job.handle.stop(ono_process::Signal::TERM);
    // The job may be waiting on a child; it is given a moment to reap it, so `kill %1; jobs` is
    // not a race (v0.4.1 §28.4, ADR-0952).
    job.handle
        .wait_until_finished(std::time::Duration::from_secs(2));
    if job.handle.is_finished() {
        session.take_native_job(number);
    } else {
        still_stopping(number);
    }
    Ok(())
}

/// Brings native job `number` to the foreground and collects it.
///
/// Foregrounding changes the job's attachment, not its result (issue #301, ADR-0958). `fg` waits
/// for the job, as it waits for a program: the shell holds the terminal meanwhile, and a job
/// whose line ends in a live stream has its table repainted in place while it runs (ADR-0024).
/// Ctrl-C stops the job and its children. When the job has ended, what it produced is shown —
/// once, as the foreground would have shown it — its failures are reported (spec §43), and `fg`
/// returns the status the line ended with (ADR-0008), or `130` when Ctrl-C ended it. Without a
/// terminal nothing changes but the repainting: the job is waited for, never cut short. The job
/// leaves the table, unless Ctrl-C could not end it, and then it stays listed until it has ended
/// (review C2).
///
/// # Errors
///
/// A structured error when no such job exists.
pub fn attach(session: &mut Session, number: u32) -> Eval<ExitStatus> {
    let Some(job) = session.native_job(number) else {
        return Err(no_such_job(number));
    };

    // The table repaints in place only where the cursor may be moved (v0.7 §4.8, ADR-1141): the
    // profile hands out the region, or none. A terminal without one gets the frames appended
    // (ADR-1166, ADR-1188); a standard output that is no terminal gets the job's values once.
    let profile = crate::terminal::profile();
    // In the Deck the job's own live state is bound by the primary view rather than painted here
    // (v0.9 §11.7, ADR-1471).
    // A job the Deck does not bind is not painted either: the host is the terminal's one writer
    // while the Deck runs (v0.8 §20.2, v0.9 §30.1), and the line waits for the job as it did.
    #[cfg(feature = "deck")]
    let bound =
        crate::deck::output::foreground_job(number, &job.model) || crate::deck::output::active();
    #[cfg(not(feature = "deck"))]
    let bound = false;
    let mut region = if bound {
        None
    } else {
        crate::live::Region::at(&profile)
    };
    let appending =
        !bound && region.is_none() && profile.stdout() != ono_render::Presentation::Pipe;
    let mut appended = std::collections::BTreeMap::new();
    let mut frame = crate::live::Frame::default();
    let renderer = Renderer::new();
    let theme = Theme::clone(session.theme());
    let (width, height) = crate::eval::native::live_geometry();
    let layout = Layout::new(width).max_rows(crate::live::rows_for(height));
    let mut shown: Option<Vec<Value>> = None;
    let mut next_frame = std::time::Instant::now();
    let mut interrupted = false;

    // An interrupt noted since this line began is this line's: the line itself dropped whatever
    // the prompt left behind (ADR-0782), so nothing is cleared here — clearing it lost a Ctrl-C
    // typed in the instant before `fg` started waiting.
    while !job.handle.is_finished() {
        if ono_process::take_interrupt() || ono_process::terminating() {
            interrupted = true;
            job.handle.stop(ono_process::Signal::INT);
            job.handle
                .wait_until_finished(std::time::Duration::from_secs(2));
            break;
        }
        // A live table is a presentation over the job's rows (ADR-0024): repainted at most once
        // a frame, and only where a terminal shows it.
        if (region.is_some() || appending) && std::time::Instant::now() >= next_frame {
            let rows = rows_of(&job.model);
            if !rows.is_empty() && shown.as_ref() != Some(&rows) {
                match region.as_mut() {
                    Some(region) => repaint(&layout, &renderer, &theme, &rows, region),
                    None => {
                        frame.compare(&mut appended, &table_of(&job.model));
                        frame.write(&layout, &renderer, &theme);
                    }
                }
                shown = Some(rows);
            }
            next_frame = std::time::Instant::now() + std::time::Duration::from_millis(250);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if interrupted && !job.handle.is_finished() {
        still_stopping(number);
        return Ok(ExitStatus::from_signal(2));
    }
    let Some(job) = session.take_native_job(number) else {
        return Err(no_such_job(number));
    };

    // The table's last state, where it was not already on the screen.
    let rows = rows_of(&job.model);
    if (region.is_some() || appending) && !rows.is_empty() && shown.as_ref() != Some(&rows) {
        match region.as_mut() {
            Some(region) => repaint(&layout, &renderer, &theme, &rows, region),
            None => {
                frame.compare(&mut appended, &table_of(&job.model));
                frame.write(&layout, &renderer, &theme);
            }
        }
        shown = Some(rows.clone());
    }
    let mut values = std::mem::take(
        &mut *job
            .values
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    if shown.is_none() {
        values.extend(rows);
    }
    show(session, &values, shown.as_deref().unwrap_or_default());
    // Spec §43: what a job could not do is reported as the foreground would report it — code,
    // name and help — when the job is collected (ADR-0952).
    let reporter = crate::terminal::reporter();
    for failure in job
        .failures
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
    {
        reporter.error(failure);
    }
    // A job that ended has a status, the one its line ended with — also when Ctrl-C was what
    // made it end, and the line answered it its own way. Only a job that had not ended by the
    // time `fg` gave up waiting is reported as interrupted (above). One whose evaluator could
    // not record a status did not finish its line, which is a failure, never a success
    // (ADR-0958).
    Ok(job.handle.status().unwrap_or(if interrupted {
        ExitStatus::from_signal(2)
    } else {
        ExitStatus::FAILURE
    }))
}

/// The job's table, by identity.
fn table_of(model: &crate::session::LiveModel) -> std::collections::BTreeMap<String, Value> {
    model
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// The job's table rows, in identity order.
fn rows_of(model: &crate::session::LiveModel) -> Vec<Value> {
    model
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .cloned()
        .collect()
}

/// Repaints the job's table over its previous frame.
fn repaint(
    layout: &Layout,
    renderer: &Renderer,
    theme: &Theme,
    rows: &[Value],
    region: &mut crate::live::Region,
) {
    let lines = layout.render_view_styled(
        renderer,
        rows,
        View::Table,
        theme,
        crate::terminal::profile().stdout(),
    );
    let _ = region.draw(&mut std::io::stdout().lock(), &lines);
}

/// Shows what a collected job produced, as the foreground shows a result: the bytes a
/// serializer or a program wrote are written as they were, and values are rendered — in the
/// order the job produced them — and retained for `@-1` (spec §20.2).
///
/// `painted` is the live table already on the screen: it is not printed again, but it is part of
/// what the job produced, so it is retained with the rest — as it is where no terminal showed it.
fn show(session: &mut Session, values: &[Value], painted: &[Value]) {
    let objects: Vec<Value> = painted
        .iter()
        .chain(values)
        .filter(|value| !matches!(value, Value::Bytes(_)))
        .cloned()
        .collect();
    if !objects.is_empty() {
        crate::report::retention_notice(session.retain(&objects));
    }
    if values.is_empty() {
        return;
    }
    let sink = crate::sink::Sink::for_stdout().with_theme(session.theme());
    let mut pending: Vec<Value> = Vec::new();
    for value in values {
        if let Value::Bytes(bytes) = value {
            if !pending.is_empty() {
                sink.write(&std::mem::take(&mut pending));
            }
            use std::io::Write as _;
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(bytes).and_then(|()| out.flush());
        } else {
            pending.push(value.clone());
        }
    }
    if !pending.is_empty() {
        sink.write(&pending);
    }
}

fn no_such_job(number: u32) -> Flow {
    Flow::Failed(ono_value::ErrorValue::new(
        ono_core::ErrorCode::ResolveTargetNotFound,
        format!("no job %{number}"),
    ))
}

/// Says that a signalled job has not ended yet, and stays listed until it has.
fn still_stopping(number: u32) {
    ono_core::diagnostic!(
        "ono: job %{number} has not stopped yet — a program it runs did not end on the signal; \
         it stays listed until it has (`jobs`, `get job`)"
    );
}
