//! The interactive loop.
//!
//! Everything a person sees is here: the identity line of spec §4.1, the prompt as a HUD of
//! spec §4.2, the editor, and history. The loop itself is small because every decision it needs
//! has already been made somewhere that can be tested without a terminal.

use std::io::Write;
use std::path::Path;

use ono_command::{Candidate, CandidateKind};
use ono_core::{ExitStatus, Span};
use ono_editor::{Completer, Completion, Editor, Highlighter, Outcome};
use ono_history::{History, Outcome as HistoryOutcome, Policy};
use ono_render::{Presentation, Theme, Token};

use crate::invocation::Options;
use crate::report::Reporter;
use crate::resolve;
use crate::session::Session;

/// Highlighting driven by the real parser, which is what keeps what the user sees and what the
/// shell runs the same thing (spec §24.4). Public so the keystroke benchmark drives the editor the
/// shell installs (v0.7 §30.2).
pub struct ParserHighlighter;

impl Highlighter for ParserHighlighter {
    fn highlight(&self, line: &str) -> Vec<(Span, Token)> {
        ono_parser::tokens(line)
            .into_iter()
            .map(|token| (token.span, token_colour(token.kind)))
            .collect()
    }

    fn is_complete(&self, line: &str) -> bool {
        // ADR-0009: only `parse.incomplete` means "keep typing". A syntax error is submitted, so
        // the user sees the diagnostic instead of a prompt that will not let go.
        ono_parser::parse(line).is_complete()
    }
}

fn token_colour(kind: ono_parser::TokenKind) -> Token {
    use ono_parser::TokenKind;
    match kind {
        TokenKind::Str | TokenKind::RawStr => Token::ValueString,
        TokenKind::UnterminatedStr
        | TokenKind::UnterminatedRawStr
        | TokenKind::UnterminatedRegex => Token::Warning,
        TokenKind::Int | TokenKind::Float | TokenKind::Unit => Token::ValueNumber,
        TokenKind::Variable | TokenKind::CurrentValue => Token::PromptContext,
        TokenKind::Regex | TokenKind::Ip => Token::ValueUnit,
        TokenKind::Pipe | TokenKind::AndAnd | TokenKind::OrOr | TokenKind::Amp => Token::Accent,
        TokenKind::Gt | TokenKind::GtGt | TokenKind::Lt | TokenKind::GtAmp | TokenKind::LtAmp => {
            Token::Dim
        }
        _ => Token::Foreground,
    }
}

/// Completion over what the shell can actually resolve.
///
/// Three sources, in the order a user would expect them: the command registry, which knows every
/// verb, target and option and their documentation (spec §15.1, §27.1); the executables and
/// builtins a name could resolve to (ADR-0011); and the filesystem. The registry is consulted
/// first because it is the only one that can offer a *target* or an *option*, and spec §34
/// budgets 50 ms for the first results from local metadata — which is a lookup, not a search.
pub struct ShellCompleter {
    commands: Vec<String>,
    /// What only a provider can complete: the users on this machine, the services of this host
    /// (spec §15.1, ADR-0252). `None` where no provider should be asked at all.
    values: Option<crate::complete::ProviderValues>,
    /// The adapter registry, so completion after an adapted program knows the schema its
    /// records have, and before the pipe offers only the flags the adapter declares (spec v0.3
    /// §1.59): what the contracts say, and nothing invented.
    adapters: Option<std::sync::Arc<ono_adapter::Registry>>,
    resolver: Option<ono_command::Resolver>,
    /// The session's functions and aliases, kept current while the prompt runs (issue #223).
    definitions: Option<crate::session::SharedDefinitions>,
    /// The host of the link frame the session stands in, kept current at every prompt. Inside
    /// one, this machine's providers are not the context the next command runs in, so no value
    /// of theirs is offered (v0.7 §12.2, ADR-1230).
    link: SharedLink,
}

/// The link frame the session stands in, as the completer reads it (ADR-1230).
pub type SharedLink = std::sync::Arc<std::sync::RwLock<Option<String>>>;

/// What the shell's completer answers for one line and cursor — what Tab shows, as data.
///
/// Each candidate is the completion pipeline's own `ono_command::Candidate`, carried to the editor
/// and to `ono --complete` unchanged (v0.6.1 §17, ADR-1137): its kind, its doc and the types the
/// registry declares for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The bytes of the line the candidates replace.
    pub span: Span,
    /// The candidates, in the order they are offered.
    pub candidates: Vec<Candidate>,
    /// Whether the candidates are a neighbourhood shown at once, each by its display line (§9.4).
    pub discovery: bool,
    /// Whether the candidates are every candidate there is (v0.4.1 §36.2, ADR-0944).
    pub complete: bool,
    /// Whether a name here was left out because the language cannot write it (DELTA-REV N4).
    pub unwritable: bool,
}

impl ShellCompleter {
    /// The completer the prompt installs for `session`: its commands, its provider values within
    /// the session's §36.2 budgets, its adapters and its `PATH` (ADR-0252, ADR-0945).
    #[must_use]
    pub fn for_session(session: &mut Session) -> Self {
        let (soft, hard) = crate::limits::completion(session.settings());
        Self {
            commands: resolve::candidates(session, ""),
            values: Some(
                crate::complete::ProviderValues::new(
                    session
                        .env()
                        .iter()
                        .map(|(name, value)| {
                            (
                                name.to_string_lossy().into_owned(),
                                value.to_string_lossy().into_owned(),
                            )
                        })
                        .collect(),
                )
                .budgeted(soft, hard),
            ),
            adapters: Some(session.shared_adapters()),
            resolver: Some(resolve::resolver(session)),
            definitions: Some(session.shared_definitions()),
            link: std::sync::Arc::new(std::sync::RwLock::new(session.link_host())),
        }
    }

    /// The handle the prompt keeps the link frame current through (ADR-1230).
    #[must_use]
    pub fn link_frame(&self) -> SharedLink {
        std::sync::Arc::clone(&self.link)
    }

    /// The host of the link frame the session stands in, if it stands in one.
    fn remote_frame(&self) -> Option<String> {
        self.link.read().ok().and_then(|link| link.clone())
    }

    /// The schema flowing out of the stages before the one under the cursor, planned the way
    /// the pipeline would be — so an adapted `ps aux |` answers with Process fields, operators
    /// and values exactly as `get process |` does (spec v0.3 §1.59, §1.61).
    fn upstream_schema(
        &self,
        line: &str,
        cursor: usize,
    ) -> Option<std::sync::Arc<ono_value::Schema>> {
        let typed = &line[..cursor.min(line.len())];
        let cut = typed.rfind('|')?;
        let upstream = typed[..cut].trim();
        if upstream.is_empty() || upstream.ends_with([';', '&']) {
            return None;
        }
        let registry = crate::eval::native::registry().ok()?;
        // Planned with a structured consumer after it, because that is what the stage under
        // the cursor is about to be: alone, a program at the end of a line is raw bytes.
        let upstream = format!("{upstream} | count");
        let parsed = ono_parser::parse(&upstream);
        let pipeline = parsed
            .program()
            .statements
            .first()
            .and_then(ono_parser::Statement::as_pipeline)?;
        let resolver = self.resolver.clone();
        let executables = |name: &str| resolver.as_ref().and_then(|resolve| resolve(name));
        let plan = ono_command::plan_with(
            registry,
            None,
            pipeline,
            &upstream,
            &ono_command::PlanContext {
                stdout: ono_adapter::Stdout::Stream,
                adapters: self.adapters.as_deref(),
                executables: Some(&executables),
                context: &[],
                limits: ono_pipeline::MaterializationLimits::default(),
                functions: None,
                may_run_version_probes: false,
            },
        );
        let stages = plan.stages();
        stages
            .len()
            .checked_sub(2)
            .and_then(|producer| stages.get(producer))
            .and_then(ono_command::StagePlan::element_schema)
            .and_then(|id| id.parse::<ono_value::SchemaId>().ok())
            .and_then(|id| ono_value::builtin_schemas().get(&id))
    }

    /// The flags an adapter declares for the program at the head of the stage under the
    /// cursor; empty when nothing adapts it, so ordinary completion applies.
    fn declared_flags(&self, line: &str, start: usize) -> Vec<String> {
        let Some(adapters) = self.adapters.as_deref() else {
            return Vec::new();
        };
        let stage = &line[..start];
        let stage = &stage[stage.rfind(['|', ';', '&']).map_or(0, |at| at + 1)..];
        let mut words = stage.split_whitespace();
        let head = match words.next() {
            Some("raw" | "adapt") => words.next(),
            head => head,
        };
        head.map(|program| adapters.declared_flags(program))
            .unwrap_or_default()
    }
}

impl ShellCompleter {
    /// `line` and `cursor` with the stage's head resolved as ADR-0011 resolves it: an alias's
    /// expansion in its place, once; `None` for a session function, which declares no option.
    fn resolved(&self, line: &str, cursor: usize) -> Option<(String, usize)> {
        let unresolved = Some((line.to_owned(), cursor));
        let Some(Ok(definitions)) = self.definitions.as_ref().map(|shared| shared.read()) else {
            return unresolved;
        };
        let context = ono_command::StageContext::from_line(line, cursor);
        let Some(head) = context.head() else {
            return unresolved;
        };
        let named = |kind| {
            definitions
                .iter()
                .find(|defined| defined.name == head && defined.kind == kind)
        };
        if named(CandidateKind::Function).is_some() {
            return None;
        }
        let Some(alias) = named(CandidateKind::Alias) else {
            return unresolved;
        };
        let stage_start = line[..cursor].rfind(['|', ';', '&']).map_or(0, |at| at + 1);
        let head_at = stage_start + line[stage_start..cursor].find(head)?;
        let expansion = alias.doc.trim();
        Some((
            format!(
                "{}{expansion}{}",
                &line[..head_at],
                &line[head_at + head.len()..]
            ),
            cursor - head.len() + expansion.len(),
        ))
    }

    /// What the word ending at `cursor` could become: the one completion pipeline behind both the
    /// prompt's Tab and `ono --complete` (ADR-0945).
    #[must_use]
    pub fn answer(&self, line: &str, cursor: usize) -> Answer {
        // Inside a string the person opened — or one a completed common prefix opened — the word
        // is the string, from its quote, and the text it holds so far is what is completed; what
        // may stand there is what may stand where the string begins (DELTA-REV SF5, ADR-1346).
        let string = open_string(&line[..cursor]);
        // The word starts after the separator, which may be wider than a byte: U+00A0 and U+3000
        // are whitespace too, and a slice inside one panics.
        let mut start = string.as_ref().map_or_else(
            || {
                line[..cursor]
                    .char_indices()
                    .rfind(|&(_, c)| c.is_whitespace() || c == '|')
                    .map_or(0, |(at, c)| at + c.len_utf8())
            },
            |(at, _, _)| *at,
        );
        let prefix = string
            .as_ref()
            .map_or(&line[start..cursor], |(_, _, text)| text);
        let quote = string.as_ref().map(|(_, quote, _)| *quote);
        let (asked, asked_cursor) = if string.is_some() {
            (&line[..start], start)
        } else {
            (line, cursor)
        };
        let is_head = line[..start].trim().is_empty() || line[..start].trim_end().ends_with('|');

        // §9.4: after a spatial verb, completion is a lightweight local map — the places or
        // relations the session can see from where it stands, offered at once and *before* the
        // broader matches the registry and the filesystem know about.
        let (neighbourhood, pending) = if is_head || prefix.starts_with('-') || quote.is_some() {
            (Vec::new(), false)
        } else {
            spatial_offers(line, start, prefix)
        };

        // Each candidate with its kind and the doc the registry gives it, which the editor shows
        // beside it and never inserts (issue #136).
        let mut candidates: Vec<Candidate> = Vec::new();
        // Whether a path can stand here is a property of the position, decided with everything
        // else the registry knows about it — not a fallback for an empty answer (issue #133).
        let mut paths = true;
        // Whether a source stopped short of everything it could offer (v0.4.1 §36.2).
        let mut incomplete = false;
        let mut unwritable = false;
        // Inside a link frame the next command runs on the far side, and neither this machine's
        // providers nor its filesystem are that context (v0.7 §12.2, ADR-1230, ADR-1294).
        let remote = self.remote_frame().is_some();

        // The candidates describe the command the line will run, as the facts do (ADR-1231): an
        // alias's stage is completed as its expansion, and a function declares no option, so
        // none of the native command it shadows is offered (ADR-1367).
        let resolved = if is_head {
            Some((asked.to_owned(), asked_cursor))
        } else {
            self.resolved(asked, asked_cursor)
        };
        if let Some((resolved_line, resolved_cursor)) = resolved
            && let Ok(registry) = crate::eval::native::registry()
        {
            let context = ono_command::StageContext::from_line(&resolved_line, resolved_cursor)
                .with_schema(if is_head {
                    None
                } else {
                    self.upstream_schema(asked, asked_cursor)
                });
            paths = ono_command::accepts_path(registry, &context);
            // In an expression the token under the cursor is the lexer's, not the word's: in
            // `size>5G` it is `5G`, and that is what a candidate replaces.
            if quote.is_none() && context.in_expression() {
                start = cursor - context.prefix().len();
            }
            // Inside a link frame the values this machine's providers hold are not the far
            // side's: none is offered, and the set says it is not whole (v0.7 §12.2, ADR-1230).
            let values = if is_head || remote {
                None
            } else {
                self.values
                    .as_ref()
                    .map(|values| values as &dyn ono_command::ValueCompleter)
            };
            let completions = ono_command::complete(registry, &context, values);
            incomplete = !completions.is_complete() || (remote && !is_head);
            // A value comes from a provider — a user's, a unit's, a process's name — and is
            // inserted as the line must hold it (ADR-1329). Inside a string only a path is
            // offered: a verb, a target or a field is not text a string holds (ADR-1346).
            if quote.is_none() {
                candidates.extend(completions.into_iter().map(|candidate| {
                    if candidate.kind() == CandidateKind::Value {
                        insertable_candidate(candidate)
                    } else {
                        candidate
                    }
                }));
            }
        }

        let undocumented = |kind: CandidateKind| move |text: String| Candidate::new(text, kind);
        if is_head {
            // Steps 2 and 3 of the resolution order are the session's own names, and a function
            // stands at any stage position (ADR-0011, ADR-0951, issue #223).
            if let Some(definitions) = &self.definitions
                && let Ok(definitions) = definitions.read()
            {
                candidates.extend(
                    definitions
                        .iter()
                        .filter(|defined| defined.name.starts_with(prefix))
                        .map(|defined| {
                            Candidate::new(defined.name.clone(), defined.kind)
                                .with_doc(defined.doc.clone())
                        }),
                );
            }
            candidates.extend(
                self.commands
                    .iter()
                    .filter(|name| name.starts_with(prefix))
                    .map(|name| {
                        // A program on `PATH` is offered by name and kind only: nothing in the
                        // registries describes its arguments or its output (v0.7 §13.4).
                        let kind = if resolve::BUILTINS.contains(&name.as_str()) {
                            CandidateKind::Builtin
                        } else {
                            CandidateKind::Program
                        };
                        Candidate::new(name.clone(), kind)
                    }),
            );
        } else if prefix.starts_with('-') && quote.is_none() {
            // An adapter's declared invocations are the only flags it can vouch for (spec v0.3
            // §1.59); an undeclared flag is not offered, and not refused either.
            candidates.extend(
                self.declared_flags(line, start)
                    .into_iter()
                    .filter(|flag| flag.starts_with(prefix))
                    .map(undocumented(CandidateKind::Option)),
            );
        } else if paths && !remote {
            // An option is the registry's business; a path is the filesystem's — this machine's,
            // which is not the one a command in a link frame runs on (ADR-1294).
            let (paths, skipped) = path_candidates(prefix);
            unwritable = skipped;
            incomplete |= skipped;
            candidates.extend(paths.into_iter().map(|path| {
                // A directory is not a whole name yet: its quote stays open, so the next Tab
                // goes on inside it (ADR-1346).
                let open = path.ends_with('/');
                let text = match quote {
                    Some(quote) => quoted(&path, quote, open),
                    None if bare(&path) => path,
                    None => quoted(&path, '"', open),
                };
                Candidate::new(text, CandidateKind::Path)
            }));
        }

        // One candidate per text, keeping a doc wherever one of its sources had it.
        ono_core::complete::sort_by_text(&mut candidates);
        candidates.dedup_by(|later, kept| {
            if later.text() != kept.text() {
                return false;
            }
            if kept.doc().is_none() {
                *kept = kept.clone().documented(later.doc());
            }
            true
        });

        let span = Span::new(start as u32, cursor as u32);
        if neighbourhood.is_empty() {
            return Answer {
                span,
                candidates,
                discovery: false,
                complete: !incomplete && !pending,
                unwritable,
            };
        }

        // §9.4: "prioritize services visible in the current neighborhood and then offer broader
        // matches" — in that order, and shown, because the point is to teach the neighbourhood.
        // Each neighbour is shown by its line — the name and the count or state §9.4 allows.
        let kind = neighbourhood_kind(line, start);
        let mut merged: Vec<Candidate> = neighbourhood
            .into_iter()
            .map(|offer| Candidate::new(insertable(&offer.insert), kind).with_display(offer.line))
            .collect();
        for candidate in candidates {
            if !merged.iter().any(|kept| kept.text() == candidate.text()) {
                let line = format!("  {}", candidate.text());
                merged.push(candidate.with_display(line));
            }
        }
        Answer {
            span,
            candidates: merged,
            discovery: true,
            complete: !incomplete && !pending,
            unwritable,
        }
    }
}

impl Completer for ShellCompleter {
    fn complete(&self, line: &str, cursor: usize) -> Completion {
        let answer = self.answer(line, cursor);
        // What the registries say about the command being written, for the guidance region
        // (v0.7 §13); the editor shows it only beside a listing, and only with guidance on.
        let piped = self
            .upstream_schema(line, cursor)
            .map(|schema| schema.id().to_string());
        let definitions = self
            .definitions
            .as_ref()
            .and_then(|definitions| definitions.read().ok().map(|held| held.clone()))
            .unwrap_or_default();
        let mut facts = crate::guidance::facts_resolving(
            &definitions,
            self.adapters.as_deref(),
            self.resolver.as_ref(),
            line,
            cursor,
            piped.as_deref(),
        );
        if let Some(host) = self.remote_frame().filter(|_| !facts.is_empty()) {
            facts.push(ono_editor::Fact::new(
                "values",
                format!(
                    "not offered: the command runs on {host}, and only this machine's providers \
                     can be asked here"
                ),
            ));
        }
        if answer.unwritable {
            facts.push(ono_editor::Fact::new(
                "paths",
                "a name here is not UTF-8: the language cannot write it, so it is not offered",
            ));
        }
        let completion = Completion::of(answer.span, answer.candidates)
            .incomplete(!answer.complete)
            .with_facts(facts);
        if answer.discovery {
            completion.discovered()
        } else {
            completion
        }
    }
}

/// What the spatial verb before the cursor offers: places, or the relations of `follow`.
fn neighbourhood_kind(line: &str, start: usize) -> CandidateKind {
    let stage = &line[..start];
    let stage = &stage[stage.rfind(['|', ';', '&']).map_or(0, |at| at + 1)..];
    if stage.trim() == "follow" {
        CandidateKind::Relation
    } else {
        CandidateKind::Place
    }
}

/// The neighbourhood a spatial verb is asking about, where the word under the cursor is the one
/// that names a place or a relation (spec v0.4 §9.4).
///
/// Only the verb's *first* word is answered this way: `enter` takes one place and `follow` takes
/// one relation, and a second word is a selector inside that relation, which is another question.
/// The answer is prepended to the ordinary candidates rather than replacing them, because
/// `enter service nginx` is still the v0.2 spelling and its targets are still offered — §9.4 asks
/// for the neighbourhood *first*, not alone.
///
/// The second half says whether the neighbourhood is pending: the spatial state was held by a
/// reader behind the prompt, so what is offered is not all there is (ADR-1203).
fn spatial_offers(
    line: &str,
    start: usize,
    prefix: &str,
) -> (Vec<crate::spatial::complete::Offer>, bool) {
    let stage = &line[..start];
    let stage = &stage[stage.rfind(['|', ';', '&']).map_or(0, |at| at + 1)..];
    let neighbourhood = match stage.trim() {
        // §6.3, §6.5, §6.9: all three take a place, and the places are the same ones.
        "enter" | "jump" | "map" => crate::spatial::complete::places_here(prefix),
        // §6.4, §9.4's second half: the relations this place actually has.
        "follow" => crate::spatial::complete::relations_here(),
        _ => return (Vec::new(), false),
    };
    let prefix = prefix.to_lowercase();
    let offers = neighbourhood
        .offers
        .into_iter()
        .filter(|offer| offer.insert.to_lowercase().starts_with(&prefix))
        .collect();
    (offers, neighbourhood.pending)
}

/// `candidate` with its text as the line must hold it — which is also what the listing shows, so
/// it says what Tab inserts (ADR-1329).
fn insertable_candidate(candidate: Candidate) -> Candidate {
    let text = insertable(candidate.text());
    candidate.with_text(text)
}

/// `text` as the line must hold it to mean `text` and nothing more: as it stands when it is a bare
/// word, and otherwise as the language's double-quoted string. A file named `x; touch PWNED`
/// completes to one argument, never to a second statement (FINAL-SEC S2, ADR-1329).
fn insertable(text: &str) -> String {
    if bare(text) {
        text.to_owned()
    } else {
        quoted(text, '"', false)
    }
}

/// Whether `text` reads as itself as a bare word: letters, digits and `_ - . / + % : @ ~`, not
/// beginning with `-`, `@` or `~` — a bare `~` is the home directory (ADR-1329, ADR-1349).
fn bare(text: &str) -> bool {
    let bare = |c: char| {
        c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '+' | '%' | ':' | '@' | '~')
    };
    !text.is_empty() && !text.starts_with(['-', '@', '~']) && text.chars().all(bare)
}

/// `text` as a string in `quote`: a raw string where it can hold the text — no `'`, nothing the
/// sanitiser would escape — and otherwise a double-quoted one with `\`, `"` and `$` escaped and a
/// control character written as its `\u{…}` escape. `open` leaves the closing quote off, for a
/// directory a path goes on inside (ADR-1329, ADR-1346).
fn quoted(text: &str, quote: char, open: bool) -> String {
    let raw = quote == '\'' && !text.contains('\'') && ono_render::sanitise(text) == text;
    let quote = if raw { '\'' } else { '"' };
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push(quote);
    for c in text.chars() {
        if !raw && matches!(c, '\\' | '"' | '$') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    // The sanitiser writes a control or invisible character as `\u{…}`, which is the language's
    // own escape for it, so the string means the name it was made from.
    let mut quoted = ono_render::sanitise(&quoted);
    if !open {
        quoted.push(quote);
    }
    quoted
}

/// The string `before` ends inside, where it does: where it opens, its quote, and the text it
/// holds so far. The language's own lexer finds it, so a `;` inside it is text. Its text is taken
/// as written: a double-quoted string holding an escape or an interpolation is not completed
/// (DELTA-REV SF5, ADR-1346).
fn open_string(before: &str) -> Option<(usize, char, &str)> {
    let last = ono_parser::tokens(before).pop()?;
    let quote = match last.kind {
        ono_parser::TokenKind::UnterminatedStr => '"',
        ono_parser::TokenKind::UnterminatedRawStr => '\'',
        _ => return None,
    };
    let at = last.span.start() as usize;
    let text = before.get(at + 1..)?;
    (last.span.end() as usize == before.len() && (quote == '\'' || !text.contains(['\\', '$'])))
        .then_some((at, quote, text))
}

/// The paths `prefix` can become here, and whether a name was left out because it is not UTF-8:
/// no string of the language names it, and a lossy candidate would name another file
/// (DELTA-REV N4, ADR-1349).
fn path_candidates(prefix: &str) -> (Vec<String>, bool) {
    let mut skipped = false;
    let found = path_candidates_in(Path::new("."), prefix, &mut skipped);
    (found, skipped)
}

/// The paths `prefix` can become, read relative to `root`.
///
/// The word is split at its last `/`; the directory half is read and the entries whose name
/// starts with the stem are offered, a directory with its `/`. `read_dir` never yields `.` or
/// `..`, so a prefix that itself names an existing directory — `.`, `..`, `../..` — is offered
/// with its `/` as well, which is what readline does and what makes `cd ..<Tab>` answer.
fn path_candidates_in(root: &Path, prefix: &str, skipped: &mut bool) -> Vec<String> {
    let (directory, stem) = match prefix.rfind('/') {
        Some(at) => (&prefix[..=at], &prefix[at + 1..]),
        None => ("", prefix),
    };
    let base = if directory.is_empty() {
        root.to_path_buf()
    } else {
        root.join(directory)
    };
    let mut found: Vec<String> = std::fs::read_dir(base)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let Ok(name) = entry.file_name().into_string() else {
                *skipped = true;
                return None;
            };
            if !name.starts_with(stem) || (stem.is_empty() && name.starts_with('.')) {
                return None;
            }
            let suffix = if entry.path().is_dir() { "/" } else { "" };
            Some(format!("{directory}{name}{suffix}"))
        })
        .collect();
    if !prefix.is_empty() && !prefix.ends_with('/') && root.join(prefix).is_dir() {
        found.push(format!("{prefix}/"));
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// Runs the interactive loop until the user leaves.
pub fn run(session: &mut Session, options: &Options, reporter: &Reporter) -> ExitStatus {
    let turns = match Turns::open(session, options, reporter) {
        Ok(turns) => turns,
        Err(status) => return status,
    };
    serve(session, turns, reporter, None)
}

/// The prompt after the Deck was left (v0.8 §5.4, ADR-1454 decision 6): the same turns — the same
/// history session, recall and result references — with what was being typed in the editor.
#[cfg(feature = "deck")]
pub(crate) fn continue_after_deck(
    session: &mut Session,
    turns: Turns,
    reporter: &Reporter,
    draft: String,
) -> ExitStatus {
    serve(session, turns, reporter, Some(draft))
}

/// The prompt's loop over `turns`; `draft` is the line it starts with when it continues a session
/// the Deck began, which has shown where it runs already. A build without the Deck has one caller
/// and no draft, so the loop is folded into it (the core size budget, #127).
#[cfg_attr(not(feature = "deck"), inline(always))]
fn serve(
    session: &mut Session,
    mut turns: Turns,
    reporter: &Reporter,
    draft: Option<String>,
) -> ExitStatus {
    let theme = Theme::clone(session.theme());
    // Every presentation decision of the loop comes from the session's profile (ADR-1141): how
    // the prompt is painted, whether the editor may move the cursor at all, and whether the
    // terminal may be asked where its cursor stands. Without cursor movement — `TERM=dumb`,
    // `--plain`, standard output redirected — the line is read the way the terminal's own line
    // discipline reads it, and nothing but the prompt's text is written (v0.7 §4.8, ADR-1144); the
    // loop below asks at every prompt.
    let presentation = crate::terminal::profile().stdout();
    let continuing = draft.is_some();
    let completer = ShellCompleter::for_session(session);
    let link_frame = completer.link_frame();
    let mut editor = Editor::new()
        .with_highlighter(ParserHighlighter)
        .with_completer(completer);
    editor.set_history(turns.recalled());
    if let Some(draft) = draft {
        editor.set_line(draft);
    }

    if !continuing && crate::terminal::capabilities().facts().stdout_is_tty {
        print_identity_line(session, &theme, presentation);
    }

    // From here on this process is an interactive session: a picker may open, and a map may take
    // the screen (spec v0.4 §29.1, §29.3).
    crate::spatial::mark_interactive();
    // The horizon is the spatial tier's `look`; a build without that tier starts at the prompt
    // (ADR-0911).
    #[cfg(feature = "spatial")]
    if !continuing && crate::terminal::capabilities().facts().stdin_is_tty {
        print_startup_horizon(session, reporter);
    }

    prepare_interactive(session, reporter);

    // The renderer is stateful: it remembers how tall the last frame was so it can paint over it.
    // A fresh one per keystroke would leave every previous frame on the screen.
    let mut renderer = ono_editor::Renderer::new(std::io::stdout());
    // Whether the terminal is asked where its cursor is before each prompt (issue #132): the
    // capability layer says whether this terminal can answer at all, and is told when it once
    // did not, so its bounded wait is paid at most once a session (v0.7 §30.5, ADR-1141).
    let cursor_reports = || crate::terminal::capabilities().cursor_position_report();
    // Until the first command runs, everything on the terminal is the shell's own — the identity
    // line and the startup horizon, written line by line — so the first prompt knows its cursor
    // stands in the first column and asks nothing. The question would cost a round trip inside
    // the §34 startup budget, and two seconds at a terminal that never answers (ADR-0861).
    let mut first_prompt = true;

    loop {
        // Every prompt counts the jobs, so the table is asked first — after a command, and after
        // an empty Enter, which asks for a fresh prompt and nothing else, alike: a job that ended
        // meanwhile is in it (FINAL-PUX S4).
        let _ = session.executor().poll_jobs();
        session.report_failed_jobs(false);
        // Read again at every prompt: `set config render.color never` at the prompt holds from
        // the next line on (ADR-1141).
        let profile = crate::terminal::profile();
        let theme = crate::terminal::theme();
        let presentation = profile.stdout();
        // The editor drives the line wherever the terminal can be driven: `--plain` changes the
        // formatting, not the editor (v0.7 §4.4, §16.4; ADR-1165).
        let line_oriented = !profile.line_editing();
        // The Guidance Surface where the profile allows it (`completion.guidance`, a terminal that
        // can be driven), bounded by the terminal's height (v0.7 §12.6, §13; ADR-1202).
        editor.set_guidance(profile.guidance());
        editor.set_height(profile.height());
        // Completion offers values only from the context the next command runs in (ADR-1230).
        if let Ok(mut link) = link_frame.write() {
            *link = session.link_host();
        }
        let prompt = prompt_of(session);
        let read = if line_oriented {
            read_plain_line(&prompt, &theme, presentation)
        } else {
            editor.set_prompt(prompt);
            let asking = cursor_reports() && !first_prompt;
            let mut answered = asking;
            let read = read_line(
                &mut editor,
                &mut renderer,
                &theme,
                presentation,
                profile.bracketed_paste(),
                &mut answered,
            );
            if asking && !answered {
                crate::terminal::cursor_position_unanswered();
            }
            read
        };
        first_prompt = false;
        let line = match read {
            Some(line) => line,
            None => break,
        };
        if line.trim().is_empty() {
            continue;
        }

        if let Err(status) = turns.run(session, &line, reporter, true) {
            return status;
        }
        // Recall is conventional history whether or not a file keeps it: under `--no-config`, and
        // when the file could not be opened, Up still reaches what this session ran (v0.7 §16.4;
        // T-REV S15).
        editor.push_history(line.clone());

        if let Some(status) = session.leaving() {
            return status;
        }
    }

    session.status()
}

/// What a session does once it becomes interactive, at the prompt or in the Deck: the signals a
/// terminal generates for the foreground job are noted rather than obeyed, so Ctrl-C reaches the
/// running command and leaves the shell standing (spec §18.1), and finished children are watched.
/// Children have the signals reset before `exec`, so a program still sees a normal signal
/// environment.
pub(crate) fn prepare_interactive(session: &mut Session, reporter: &Reporter) {
    let _ = session;
    if let Err(error) = ono_process::install_shell_signals() {
        reporter.error(&ono_value::ErrorValue::new(
            error.code(),
            error.message().to_owned(),
        ));
    }
    if let Err(error) = ono_process::install_child_watch() {
        reporter.error(&ono_value::ErrorValue::new(
            error.code(),
            error.message().to_owned(),
        ));
    }
}

/// One interactive turn after a line was read — run it, put the terminal's modes back after a
/// program had it, discover behind the prompt, record history — shared by the normal prompt and
/// the Deck, so both run a line the same way (v0.8 §2 invariant 1, ADR-1455 decision 1).
pub(crate) struct Turns {
    history: Option<History>,
    /// A flush that failed is reported once, not after every command (ADR-1195).
    flush_failing: bool,
}

impl Turns {
    /// Opens the persistent history for the session's turns.
    pub(crate) fn open(
        session: &Session,
        options: &Options,
        reporter: &Reporter,
    ) -> Result<Self, ExitStatus> {
        Ok(Self {
            history: open_history(session, options, reporter)?,
            flush_failing: false,
        })
    }

    /// The command texts recall starts with.
    pub(crate) fn recalled(&self) -> Vec<String> {
        self.history
            .as_ref()
            .map(|history| {
                history
                    .entries()
                    .iter()
                    .map(|entry| entry.command_text().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// This session's identity in the history file, which its result references belong to.
    #[cfg(feature = "deck")]
    pub(crate) fn session_id(&self) -> Option<&str> {
        self.history.as_ref().map(History::session)
    }

    /// The newest `count` history entries, oldest first.
    #[cfg(feature = "deck")]
    pub(crate) fn entries(&self, count: usize) -> Vec<&ono_history::HistoryEntry> {
        self.history.as_ref().map_or_else(Vec::new, |history| {
            let entries = history.entries();
            entries[entries.len().saturating_sub(count)..]
                .iter()
                .collect()
        })
    }

    /// Runs `line` and records it. `restore_terminal` puts back the modes a program the terminal
    /// was handed to may have left — the prompt's job; the Deck reacquires its own.
    ///
    /// # Errors
    ///
    /// The status to leave with when history must be durable and could not be written.
    pub(crate) fn run(
        &mut self,
        session: &mut Session,
        line: &str,
        reporter: &Reporter,
        restore_terminal: bool,
    ) -> Result<ExitStatus, ExitStatus> {
        let started = std::time::Instant::now();
        let _ = session.take_adaptations();
        let newest_before = session.result_history().newest();
        let status = run_source(session, line, reporter);
        // A program that had the terminal may have left modes behind; they are put back before
        // the next prompt (v0.7 §41.3, §45.8; ADR-1189).
        if ono_process::take_handover() && restore_terminal {
            crate::terminal::restore_after_child();
        }
        // §34.1: "Expensive discovery SHOULD occur asynchronously after prompt availability."
        // The command may have moved the place; what is in the collection it now stands in is
        // read behind the prompt, so completion has members to offer (§9.4, ADR-0984).
        crate::spatial::discover_behind_the_prompt(session);
        let (adapters, plans): (Vec<String>, Vec<String>) =
            session.take_adaptations().into_iter().unzip();

        if let Some(history) = self.history.as_mut() {
            let outcome = HistoryOutcome::new(status, started.elapsed())
                .adapted_by(adapters, plans)
                .with_context(context_snapshot(session))
                .with_variables(expandable_variables(session));
            let outcome = with_result(session, newest_before, outcome);
            history.record(line, session.cwd(), outcome);
            match history.flush() {
                Ok(()) => self.flush_failing = false,
                Err(error) => {
                    if strict_durability(session) {
                        reporter.error(&history_failure(&error));
                        return Err(ExitStatus::from_code(EX_IOERR));
                    }
                    if !self.flush_failing {
                        reporter.warning(&format!(
                            "{error}; this command was not saved to history, and the shell keeps \
                             running (v0.7 §45.6)"
                        ));
                    }
                    self.flush_failing = true;
                }
            }
        }
        Ok(status)
    }
}

/// Reads one statement as the terminal's own line discipline delivers it: the prompt as plain
/// text, then lines until the statement is complete (ADR-1144).
///
/// This is the editor of a terminal that cannot be driven — `TERM=dumb`, an unnamed terminal, a
/// redirected standard output (ADR-1165) — so it writes nothing but the prompt's characters: no
/// cursor movement, no region clear, no query. The prompt goes to standard output where that is
/// the terminal, and to standard error where standard output is a file, so a redirected session's
/// file holds the answers and nothing typed at it. `None` at the end of input.
///
/// Ctrl-C abandons the statement being read, a `..` continuation included, as it does in the
/// editor (v0.7 §46.3): the line discipline discards only the physical line, so the statement
/// gathered so far is dropped here and the answer is an empty line, which prompts afresh.
fn read_plain_line(
    prompt: &ono_editor::Prompt,
    theme: &Theme,
    presentation: Presentation,
) -> Option<String> {
    let to_stdout = crate::terminal::capabilities().facts().stdout_is_tty;
    let say = |text: &str| {
        if to_stdout {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
        } else {
            let mut out = std::io::stderr().lock();
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
        }
    };
    // An interrupt noted before this prompt was written belongs to what ran before it.
    let _ = ono_process::take_interrupt();
    say(&prompt.render(theme, presentation));
    let mut statement = String::new();
    let mut input = std::io::stdin().lock();
    loop {
        let line = match read_terminal_line(&mut input) {
            TerminalLine::Line(line) => line,
            TerminalLine::Interrupted => {
                say("\n");
                return Some(String::new());
            }
            TerminalLine::End => {
                return (!statement.is_empty()).then_some(statement);
            }
        };
        let line = line.strip_suffix('\n').unwrap_or(&line);
        let line = line.strip_suffix('\r').unwrap_or(line);
        statement.push_str(line);
        if ono_parser::parse(&statement).is_complete() {
            return Some(statement);
        }
        statement.push('\n');
        say(".. ");
    }
}

/// What one read from a terminal's line discipline gave.
pub(crate) enum TerminalLine {
    /// A line, its newline included where it had one.
    Line(String),
    /// Ctrl-C was typed while the line was being read.
    Interrupted,
    /// The end of input, or a terminal that can no longer be read.
    End,
}

/// Reads one line through the terminal's own line discipline, telling a Ctrl-C from the other
/// signals that interrupt a read: the shell's `SIGINT` disposition has no `SA_RESTART`, so the
/// read returns, and the note `take_interrupt` reads says which it was (ADR-1165).
pub(crate) fn read_terminal_line(input: &mut std::io::StdinLock<'_>) -> TerminalLine {
    use std::io::BufRead as _;

    let terminal = crate::terminal::capabilities().facts().stdin_is_tty;
    let mut bytes = Vec::new();
    loop {
        // A Ctrl-C typed before the read blocks — while `..` was being written, or the shell was
        // waiting for the processor — interrupts no read; its note does. So the note is read
        // before each wait, and the wait is bounded, so a note taken between that check and the
        // read is seen at the next one rather than lost until the next line arrives (v0.7 §46.3).
        // A terminal's line discipline hands over at most one line a read, and every read here
        // takes through its newline, so nothing is left buffered behind a terminal to wait past.
        if terminal {
            if ono_process::take_interrupt() {
                return TerminalLine::Interrupted;
            }
            if !readable_soon(input) {
                continue;
            }
        }
        let available = match input.fill_buf() {
            Ok(available) => available,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                if ono_process::take_interrupt() {
                    return TerminalLine::Interrupted;
                }
                continue;
            }
            Err(_) => return TerminalLine::End,
        };
        if available.is_empty() {
            return if bytes.is_empty() {
                TerminalLine::End
            } else {
                TerminalLine::Line(String::from_utf8_lossy(&bytes).into_owned())
            };
        }
        let (taken, ended) = match available.iter().position(|byte| *byte == b'\n') {
            Some(at) => (at + 1, true),
            None => (available.len(), false),
        };
        bytes.extend_from_slice(&available[..taken]);
        input.consume(taken);
        if ended {
            return TerminalLine::Line(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
}

/// Whether `input` has something to read — a line, the end of input, or an error the read will
/// report — within a tenth of a second. A signal ends the wait early and reads as nothing yet.
fn readable_soon(input: &std::io::StdinLock<'_>) -> bool {
    use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
    let mut descriptors = [PollFd::new(
        std::os::fd::AsFd::as_fd(input),
        PollFlags::POLLIN,
    )];
    match poll(&mut descriptors, PollTimeout::from(100u16)) {
        Ok(ready) => ready > 0,
        Err(nix::errno::Errno::EINTR) => false,
        // A descriptor poll cannot wait on is left to the read to report.
        Err(_) => true,
    }
}

/// Reads one line, in raw mode.
///
/// Raw mode is entered around reading and left around running, so a child program finds the
/// terminal exactly as it would have under any other shell (ADR-0013, spec §29.3).
fn read_line(
    editor: &mut Editor,
    renderer: &mut ono_editor::Renderer<std::io::Stdout>,
    theme: &Theme,
    presentation: Presentation,
    bracketed_paste: bool,
    cursor_reports: &mut bool,
) -> Option<String> {
    // The line is read under an inline terminal lease (v0.8 §14, ADR-1451): raw input, and
    // bracketed paste where the profile allows it. Held while the line is read and released before
    // anything runs, so a child finds the terminal as it would under any other shell (v0.7 §20.5,
    // §43.4; ADR-1145).
    let mut lease = ono_editor::lease::Lease::acquire(
        ono_editor::lease::Mode::inline().with_bracketed_paste(bracketed_paste),
    )
    .ok()?;

    // The first frame of a prompt starts on a line of its own, because a program may have left
    // the cursor after output without a trailing newline (issue #132). Only the first frame
    // asks — a redraw of the same prompt stays where it is — and a terminal that let the
    // question go unanswered is not asked again, so its bounded wait is paid once.
    let column = if *cursor_reports {
        ono_editor::cursor_column()
    } else {
        None
    };
    *cursor_reports &= column.is_some();
    let _ = renderer.start_prompt(column);

    // The size the last frame was drawn for, how many rows it held, and whether the next input
    // needs a frame at all.
    let mut drawn_for = None;
    let mut drawn_rows = 0;
    let mut resized = false;
    loop {
        // The region is bounded by the terminal as it is now, not as it was when the prompt was
        // drawn: one sized for a taller window would scroll its own rows, and the line, into the
        // scrollback (v0.7 §10.5, §45.4; ADR-1233).
        let size = (terminal_width(), crate::terminal::profile().height());
        // A resize the frame already fits — one a view handled before the prompt came back —
        // draws nothing again, and neither does one under a frame of a single row: a prompt
        // waiting on the keyboard lays nothing out until a key needs it, so a burst of resizes
        // writes nothing at all (v0.7 §45.4, §46.2; ADR-1290). The next key draws the line for
        // the size the terminal has then.
        if !resized || (drawn_for != Some(size) && drawn_rows > 1) {
            editor.set_height(size.1);
            renderer.set_height(size.1);
            let frame = editor.frame(size.0, presentation, theme);
            let _ = renderer.draw(&frame);
            drawn_for = Some(size);
            drawn_rows = frame.lines.len();
        }
        resized = false;

        let outcome = match ono_editor::read_input().ok()? {
            ono_editor::Input::Key(key) => editor.feed(key),
            ono_editor::Input::Paste(text) => editor.paste(&text),
            // Drawn again at the top of the loop, for the size the terminal has now.
            ono_editor::Input::Resize => {
                resized = true;
                continue;
            }
        };
        match outcome {
            Outcome::Submit(line) => {
                // The lease is given back before the line is finished, so the request to leave
                // paste mode stays in the editor's own frame and the command's output starts on a
                // clean line.
                lease.release();
                // The commit boundary of v0.7 §10.5: the committed line is drawn once more, whole,
                // with the cursor after its last row and nothing transient below it — so a listing
                // is cleared rather than left for the output to overwrite, and the rows of a
                // wrapped or multiline command after the cursor stay in scrollback (§10.4).
                editor.set_line(line.clone());
                let frame = editor.frame(terminal_width(), presentation, theme);
                // Committed whole: the rows of a statement taller than the screen reach the
                // scrollback here, once (FINAL-COD S1).
                renderer.set_height(None);
                let _ = renderer.draw(&frame);
                let _ = renderer.finish(&frame);
                editor.reset();
                return Some(line);
            }
            Outcome::EndOfInput => {
                lease.release();
                let frame = editor.frame(terminal_width(), presentation, theme);
                renderer.set_height(None);
                let _ = renderer.draw(&frame);
                let _ = renderer.finish(&frame);
                return None;
            }
            Outcome::Redraw => {
                let frame = editor.frame(terminal_width(), presentation, theme);
                let _ = renderer.redraw_from_top(&frame);
            }
            Outcome::Cancelled | Outcome::Continue => {}
        }
    }
}

/// The path as a prompt should show it.
///
/// Spec §4.2 asks that the prompt stay short, and a prompt wider than the terminal wraps and
/// takes the line the user is typing with it. Home becomes `~`, and once the path is long the
/// leading components shrink to their first character — the last component, which is the one
/// that tells you where you are, always stays whole.
fn short_path(path: &std::path::Path, home: Option<&std::path::Path>) -> String {
    const BUDGET: usize = 32;

    let mut shown = path.display().to_string();
    if let Some(home) = home
        && let Ok(rest) = path.strip_prefix(home)
    {
        shown = if rest.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", rest.display())
        };
    }
    // Measured in the cells the terminal draws (v0.7 §20.3, ADR-1143).
    if ono_render::display_width(&shown) <= BUDGET {
        return shown;
    }

    let absolute = shown.starts_with('/');
    let mut parts: Vec<String> = shown
        .split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    if parts.len() < 2 {
        return shown;
    }

    // Shrink from the left, one component at a time, and stop as soon as it fits. The last
    // component is the one that says where you are, so it is never touched.
    let render = |parts: &[String]| {
        let joined = parts.join("/");
        if absolute {
            format!("/{joined}")
        } else {
            joined
        }
    };
    for index in 0..parts.len() - 1 {
        // Whole grapheme clusters, so a shrunk component keeps its first letter's accents.
        let shrunk = match ono_render::graphemes(&parts[index]).next() {
            // A leading dot is part of the name, not decoration, so `.config` keeps two.
            Some(".") => ono_render::graphemes(&parts[index]).take(2).collect(),
            Some(first) => first.to_owned(),
            None => String::new(),
        };
        parts[index] = shrunk;
        if ono_render::display_width(&render(&parts)) <= BUDGET {
            break;
        }
    }
    render(&parts)
}

/// How wide the terminal is, with a usable answer when nobody can say.
///
/// A pseudo-terminal opened without a window size reports zero columns, and a zero-wide terminal
/// wraps every single character onto its own line. Anything implausibly narrow is treated as
/// unknown, and `COLUMNS` is honoured because that is how a caller says what the size is when the
/// terminal itself cannot.
fn terminal_width() -> usize {
    crate::terminal::profile().editor_width()
}

/// The one-line identifier of spec §4.1 — printed only to a terminal, and never before a pipe.
fn print_identity_line(session: &Session, theme: &Theme, presentation: Presentation) {
    if !crate::terminal::capabilities().facts().stdin_is_tty {
        return;
    }
    let link = theme.paint("local", Token::PromptLink, presentation);
    let _ = writeln!(
        std::io::stdout(),
        "{}/{}  {link}  {}/{}",
        ono_core::PRODUCT_NAME,
        ono_core::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let _ = session;
}

/// The prompt as a HUD (spec §4.2): where commands will run, and where you are — fitted to the
/// room the terminal leaves for typing (v0.7 §10.3).
pub(crate) fn prompt_of(session: &mut Session) -> ono_editor::Prompt {
    let elevated = ono_process::effective_uid() == 0;
    fit_prompt(
        prompt_segments(session, elevated),
        prompt_budget(terminal_width()),
    )
}

/// What one prompt segment is, which decides what width pressure may do to it (v0.7 §10.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Where the next command runs: `local`, or the linked host. Never dropped.
    Link,
    /// ` disconnected`: the link frame's connection died (v0.7 §11.2). Never dropped.
    LinkState,
    /// The spatial place beside the link (v0.4 §21.2).
    Place,
    /// ` root`: an elevated identity (v0.7 §11.5). Never dropped.
    Root,
    /// `://`, which ties the link to the location.
    Separator,
    /// The entered object, or the working directory.
    Location,
    /// `git:<branch>`: decoration (§10.3 item 5).
    Vcs,
    /// `@12:07:14`: decoration of the historical marker beside it.
    Clock,
    /// `[PAST]` or `[PAST?]`, verbatim from v0.5 (v0.7 §11.3). Never dropped.
    Marker,
    /// `+N`: the jobs the shell holds (§10.3 item 4, §18.6).
    Jobs,
    /// ` > ` or ` # `. Never dropped.
    Terminator,
}

/// One segment of the prompt: its text, the token that paints it, and its role.
#[derive(Debug, Clone)]
struct Segment {
    text: String,
    token: Token,
    role: Role,
}

impl Segment {
    fn new(text: impl Into<String>, token: Token, role: Role) -> Self {
        Self {
            text: text.into(),
            token,
            role,
        }
    }
}

/// The segments of the prompt, read from the context sources the earlier releases defined — the
/// context stack, the published spatial standing, the published temporal coordinate and the job
/// tables — and nothing else (v0.7 §3.8, ADR-1136).
fn prompt_segments(session: &mut Session, elevated: bool) -> Vec<Segment> {
    // Spec §14.4: the active link frame determines where provider calls and processes run, and
    // the prompt MUST make that unambiguous — the host takes `local`'s place entirely.
    // v0.4 §19.2/§21.1: standing on a linked host is the same fact about where the next command
    // operates, whether `enter link` or `jump` put the session there, and §21.3 requires it to be
    // recognisable without colour — so the host takes `local`'s place in the text itself.
    let linked = session.frames().iter().rev().find_map(|frame| {
        matches!(frame.frame.kind(), ono_command::FrameKind::Link)
            .then(|| frame.frame.identity().to_string())
    });
    #[cfg(feature = "spatial")]
    let linked = linked.or_else(crate::spatial::host_segment);
    let location = linked.unwrap_or_else(|| "local".to_owned());
    let mut segments = vec![Segment::new(location, Token::PromptLink, Role::Link)];

    // Spec v0.4 §21.1: the current spatial place is a semantic component of the prompt beside the
    // link, and §21.2 keeps it to `<host>/<place-kind>/<display-name>` so a deep traversal never
    // takes the line the user is typing with it. The link segment above is the path's first
    // segment, so only what the place adds to it is painted here.
    if let Some(place) = spatial_place(session) {
        segments.push(Segment::new(place, Token::PromptContext, Role::Place));
    }

    // v0.7 §11.2: a degraded link is exceptional context and reads differently from a live one,
    // after the path the link and its place spell, in the word v0.4 §35.2's link states give it —
    // `disconnected` — never a new token (ADR-1227). Asking the connection sends nothing.
    if link_frame_disconnected(session) {
        segments.push(Segment::new(
            " disconnected",
            Token::Warning,
            Role::LinkState,
        ));
    }

    // Spec §17.2: an elevated context must be impossible to miss. The kernel's answer, not
    // `$USER`'s — and painted in the token the theme reserves for exactly this.
    if elevated {
        segments.push(Segment::new(" root", Token::PromptRoot, Role::Root));
    }
    segments.push(Segment::new("://", Token::Dim, Role::Separator));

    // Spec §14.3: inside an object context the prompt names the object — `local://service/nginx`
    // — because a frame that changes what commands act on must be impossible to miss
    // (ADR-0023). The working directory returns to the prompt when the frame is left, shown the
    // way `prompt.path` asks (v0.2 §30, ADR-1200).
    let object = session.frames().iter().rev().find_map(|entry| {
        matches!(entry.frame.kind(), ono_command::FrameKind::Object)
            .then(|| format!("{}/{}", entry.frame.target(), entry.frame.identity()))
    });
    let shown = object.unwrap_or_else(|| {
        let style = session.settings().text("prompt.path").unwrap_or("smart");
        path_in_style(session.cwd(), session.home().as_deref(), style)
    });
    segments.push(Segment::new(shown, Token::PromptContext, Role::Location));

    // Spec §4.2's optional `vcs` segment: `git:main` when the working directory is inside a
    // checkout, and nothing at all when it is not (ADR-0250).
    if let Some(branch) = vcs_segment(session) {
        segments.push(Segment::new(format!(" {branch}"), Token::Dim, Role::Vcs));
    }

    // v0.5 §4.6: `local/service/nginx:// @12:07:14 [PAST] >`. Two segments, because they carry
    // two different facts: the dim clock says which instant is being read, and the emphasised
    // marker says that a historical instant is being read at all. §45.2 requires the second to
    // survive monochrome, so it is a word — the colour is decoration over a meaning the
    // characters already have. The word is v0.5's own (`TemporalContext::prompt_marker`), and an
    // exceptional context gets the theme's warning emphasis, not the privilege token (v0.7 §11.2).
    if let Some((clock, marker)) = crate::temporal::marker_segments() {
        if !clock.is_empty() {
            segments.push(Segment::new(format!(" {clock}"), Token::Dim, Role::Clock));
        }
        segments.push(Segment::new(
            format!(" {marker}"),
            Token::Warning,
            Role::Marker,
        ));
    }

    // v0.7 §18.6, ADR-1136 decision 2: every job the shell holds — a program's and a native
    // background pipeline's alike. ADR-1187: the ones that wait on the person — stopped, or ended
    // with a failure nobody has collected — are counted in words after it.
    let programs = session.executor().jobs();
    let jobs = programs.len() + session.native_jobs().len();
    if jobs > 0 {
        segments.push(Segment::new(format!(" +{jobs}"), Token::Accent, Role::Jobs));
        let stopped = programs
            .iter()
            .filter(|job| matches!(job.state, ono_process::JobState::Stopped(_)))
            .count();
        let failed = programs
            .iter()
            .filter(|job| {
                matches!(job.state, ono_process::JobState::Exited(status) if !status.is_success())
            })
            .count()
            + session
                .native_jobs()
                .iter()
                .filter(|job| job.handle.status().is_some_and(|status| !status.is_success()))
                .count();
        let waiting: Vec<String> = [(stopped, "stopped"), (failed, "failed")]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, word)| format!("{count} {word}"))
            .collect();
        if !waiting.is_empty() {
            segments.push(Segment::new(
                format!(" ({})", waiting.join(", ")),
                Token::Warning,
                Role::Jobs,
            ));
        }
    }
    let terminator = if elevated { " # " } else { " > " };
    segments.push(Segment::new(terminator, Token::Dim, Role::Terminator));
    segments
}

/// Whether the session stands in a link frame whose connection is gone: none was made, or the
/// agent's link has seen a transport failure or a hang-up (v0.4 §35.2 `disconnected`). The
/// agentless fallback holds no connection to lose, and reads as connected.
#[cfg(feature = "remote")]
fn link_frame_disconnected(session: &Session) -> bool {
    if session.link_host().is_none() {
        return false;
    }
    match session.remote_link() {
        None => true,
        Some(connection) => connection
            .agent_link()
            .is_some_and(|link| !link.protocol().is_alive()),
    }
}

#[cfg(not(feature = "remote"))]
fn link_frame_disconnected(_session: &Session) -> bool {
    false
}

/// How many cells the prompt may take of a terminal `width` wide: two thirds, so the line being
/// typed keeps at least a third of the row (v0.7 §10.3, ADR-1200).
fn prompt_budget(width: usize) -> usize {
    (width * 2 / 3).max(16)
}

/// The prompt, reduced in v0.7 §10.3's order until it fits `budget` cells: the decoration first
/// (the branch, then the clock), then the jobs summary, then the location and the place shrink to
/// their last component, the location to `…`, and the place goes. The link identity, the
/// privilege segment, the historical marker and the terminator are never dropped — a prompt that
/// cannot fit without them wraps instead (invariant 13, ADR-1136 decision 6).
fn fit_prompt(mut segments: Vec<Segment>, budget: usize) -> ono_editor::Prompt {
    let width = |segments: &[Segment]| -> usize {
        segments
            .iter()
            .map(|segment| ono_render::display_width(&ono_render::sanitise(&drawn(segment))))
            .sum()
    };
    let reductions: [fn(&mut Vec<Segment>); 7] = [
        |segments| segments.retain(|segment| segment.role != Role::Vcs),
        |segments| segments.retain(|segment| segment.role != Role::Clock),
        |segments| segments.retain(|segment| segment.role != Role::Jobs),
        |segments| shorten(segments, Role::Location, last_component),
        |segments| shorten(segments, Role::Place, last_component),
        |segments| shorten(segments, Role::Location, |_| "…".to_owned()),
        |segments| segments.retain(|segment| segment.role != Role::Place),
    ];
    for reduce in reductions {
        if width(&segments) <= budget {
            break;
        }
        reduce(&mut segments);
    }
    segments
        .into_iter()
        .fold(ono_editor::Prompt::plain(""), |prompt, segment| {
            prompt.segment(drawn(&segment), segment.token)
        })
}

/// The text a segment is drawn with. The link, the place, the location and the branch are data
/// — a process names itself, a directory is named by whoever made it, a checkout names its
/// branch — so a component of theirs is drawn bare only when every character of it is a visible
/// one, and otherwise as the language quotes a string. Every marker of the prompt — ` [PAST]`,
/// ` [PAST?]`, ` disconnected`, ` root`, ` +N`, ` # `, ` > ` — stands after a blank, and bare data
/// holds nothing that draws as one, so outside quotes a marker is only ever the shell's own, with
/// colour or without (v0.7 §11, §2 invariant 12; FINAL-SEC S1, DELTA-REV SF1, ADR-1327,
/// ADR-1342).
fn drawn(segment: &Segment) -> String {
    let (lead, data, plain): (&str, &str, fn(char) -> bool) = match segment.role {
        Role::Link | Role::Place | Role::Location => ("", &segment.text, |c| {
            visible(c) && !matches!(c, '[' | ']' | '#' | '>' | '"' | '\\')
        }),
        // A branch is what git accepted (ADR-1327), and `#` in it is a person's issue number.
        Role::Vcs => match segment.text.strip_prefix(" git:") {
            Some(branch) => (" git:", branch, |c| visible(c) && c != '"'),
            None => return segment.text.clone(),
        },
        _ => return segment.text.clone(),
    };
    let quoted: Vec<String> = data
        .split('/')
        .map(|component| {
            if component.chars().all(plain) {
                return component.to_owned();
            }
            let mut quoted = String::with_capacity(component.len() + 2);
            quoted.push('"');
            for c in component.chars() {
                if matches!(c, '"' | '\\') {
                    quoted.push('\\');
                }
                quoted.push(c);
            }
            quoted.push('"');
            quoted
        })
        .collect();
    format!("{lead}{}", quoted.join("/"))
}

/// Whether `c` draws as a mark a reader sees: a printable ASCII character, or a letter or digit
/// of any script, or the `…` width pressure leaves — never a space, a blank that is not
/// whitespace (U+2800), a format character, or one of the letters that draw nothing (the Hangul
/// and Khmer fillers).
fn visible(c: char) -> bool {
    c.is_ascii_graphic()
        || c == '…'
        || (!c.is_ascii()
            && c.is_alphanumeric()
            && !matches!(
                c,
                '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{3164}' | '\u{ffa0}'
            ))
}

/// Rewrites the text of every segment playing `role`.
fn shorten(segments: &mut [Segment], role: Role, rewrite: fn(&str) -> String) {
    for segment in segments.iter_mut().filter(|segment| segment.role == role) {
        segment.text = rewrite(&segment.text);
    }
}

/// `…/nginx` for `/compute/process/nginx`, `…/five` for `~/one/two/three/four/five`: the
/// component that says where you are, kept whole.
fn last_component(text: &str) -> String {
    let leading = if text.starts_with('/') { "/" } else { "" };
    let trimmed = text.trim_matches('/');
    match trimmed.rsplit_once('/') {
        Some((_, last)) => format!("{leading}…/{last}"),
        None => text.to_owned(),
    }
}

/// The working directory in the style `prompt.path` names (v0.2 §30, ADR-1200): `smart` (the
/// default, and what an unknown word reads as) shortens the leading components of a long path,
/// `full` shows it whole, `name` shows its last component. Home is `~` in every style.
fn path_in_style(path: &std::path::Path, home: Option<&std::path::Path>, style: &str) -> String {
    match style {
        "full" => {
            if let Some(home) = home
                && let Ok(rest) = path.strip_prefix(home)
            {
                if rest.as_os_str().is_empty() {
                    return "~".to_owned();
                }
                return format!("~/{}", rest.display());
            }
            path.display().to_string()
        }
        "name" => {
            if home.is_some_and(|home| path == home) {
                return "~".to_owned();
            }
            path.file_name().map_or_else(
                || path.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            )
        }
        _ => short_path(path, home),
    }
}

/// The source-control segment of spec §4.2, or nothing when there is none to show.
///
/// The segment is read from the repository's own files rather than from `git`: a prompt drawn
/// before every line must not fork a process, and spec §34 budgets the prompt. The branch is
/// what `.git/HEAD` says, which is the one fact that is both cheap and always true; the
/// specification's `*` for a dirty tree is deliberately not shown (ADR-0250). Switched off by
/// `prompt.vcs`.
fn vcs_segment(session: &Session) -> Option<String> {
    if session.settings().flag("prompt.vcs") == Some(false) {
        return None;
    }
    vcs_branch(session.cwd()).map(|branch| format!("git:{branch}"))
}

/// The branch `directory` is on, looking upwards for the checkout it belongs to.
fn vcs_branch(directory: &std::path::Path) -> Option<String> {
    let mut candidate = Some(directory);
    while let Some(here) = candidate {
        if let Some(branch) = branch_of(&here.join(".git")) {
            return Some(branch);
        }
        candidate = here.parent();
    }
    None
}

/// The branch named by the `HEAD` of the checkout `git` points at.
///
/// `git` is a directory in an ordinary clone and a file holding `gitdir: <path>` in a worktree
/// or a submodule; both are followed, once, because a chain deeper than that is git's business
/// and not a prompt's.
fn branch_of(git: &std::path::Path) -> Option<String> {
    let metadata = std::fs::metadata(git).ok()?;
    let directory = if metadata.is_dir() {
        git.to_path_buf()
    } else {
        let pointer = read_small_file(git)?;
        let target = pointer.trim().strip_prefix("gitdir:")?.trim();
        let target = std::path::Path::new(target);
        if target.is_absolute() {
            target.to_path_buf()
        } else {
            git.parent()?.join(target)
        }
    };
    let head = read_small_file(&directory.join("HEAD"))?;
    let head = head.trim();
    match head.strip_prefix("ref: refs/heads/") {
        // A detached HEAD is a commit, and forty hex characters in a prompt is a wall: the
        // short form is what every other tool shows and what a person can compare.
        None => head
            .chars()
            .all(|c| c.is_ascii_hexdigit())
            .then(|| head.chars().take(7).collect::<String>())
            .filter(|short| short.len() == 7),
        Some(branch) => branch_name(branch).then(|| branch.to_owned()),
    }
}

/// Whether `name` is a branch name `git check-ref-format --branch` accepts, and holds no
/// whitespace: `.git/HEAD` is whatever the checkout says, and a name git would refuse — `main
/// [PAST] # disconnected` — is not drawn at all, so it cannot pass for the prompt's own markers
/// (FINAL-SEC S1, ADR-1327).
fn branch_name(name: &str) -> bool {
    !name.is_empty()
        && name != "@"
        && !name.starts_with('-')
        && !name.ends_with(['/', '.'])
        && !name.contains("..")
        && !name.contains("@{")
        && !name.contains("//")
        && !name.chars().any(|c| {
            c.is_ascii_control()
                || c.is_whitespace()
                || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
        && name
            .split('/')
            .all(|part| !part.starts_with('.') && !part.ends_with(".lock"))
}

/// The most a checkout file the prompt reads may hold: a `HEAD` or a `gitdir:` pointer is one
/// short line, and anything larger is not one.
const CHECKOUT_FILE_LIMIT: u64 = 4096;

/// `path` as text, when it is a regular file of at most [`CHECKOUT_FILE_LIMIT`] bytes.
///
/// The prompt reads these before every line, and an untrusted checkout decides what they are: a
/// FIFO blocked the open and the read for ever, and a `HEAD` that is `/dev/zero` read without end
/// (T-REV S1, ADR-1226). The file is opened without blocking, its type is checked on the open
/// descriptor — so nothing can be swapped in between — and the read stops at the limit.
fn read_small_file(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;

    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(nix::libc::O_NONBLOCK);
    let file = options.open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > CHECKOUT_FILE_LIMIT {
        return None;
    }
    let mut text = String::new();
    file.take(CHECKOUT_FILE_LIMIT + 1)
        .read_to_string(&mut text)
        .ok()?;
    (u64::try_from(text.len()).ok()? <= CHECKOUT_FILE_LIMIT).then_some(text)
}

/// What the current spatial place adds to the link segment already painted (spec v0.4 §21.2).
///
/// `local` at the root adds nothing — the link says that — so the prompt stays exactly what v0.2
/// showed until the user has moved somewhere. Switched off entirely by `spatial.enabled`, which
/// §47 requires to leave the typed shell working.
fn spatial_place(session: &Session) -> Option<String> {
    if session.settings().flag("spatial.enabled") == Some(false) {
        return None;
    }
    let path = crate::spatial::place_segment()?;
    let (_, rest) = path.split_once('/')?;
    Some(format!("/{rest}"))
}

/// How long the startup horizon waits for a provider: v0.4 §34's "interactive startup to usable
/// prompt < 150 ms target".
#[cfg(feature = "spatial")]
const HORIZON_PATIENCE: std::time::Duration = std::time::Duration::from_millis(150);

/// The compact spatial horizon of spec v0.4 §5, drawn once when an interactive session starts.
///
/// §5: "Starting an interactive Ono session MUST provide enough information to establish place
/// and nearby possibilities without requiring an explicit discovery command" — the host identity,
/// the canonical domains, their counts and the current landmarks. That is exactly what `look`
/// answers at the root, so the horizon is `look`, not a second renderer that could disagree with
/// it (§49.5). §29.1 is the other half: it is drawn only at a terminal, so a script's streams
/// carry nothing it did not ask for.
#[cfg(feature = "spatial")]
fn print_startup_horizon(session: &mut Session, reporter: &Reporter) {
    if session.settings().flag("spatial.enabled") == Some(false)
        || session.settings().flag("spatial.startup_horizon") == Some(false)
    {
        return;
    }
    let before = session.status();
    // §5: the horizon "MUST NOT block startup on expensive global scans". A provider that has
    // not answered inside §34's startup target is drawn as still being read, and its answer
    // reaches the session when it arrives (ADR-0982).
    crate::spatial::set_horizon_patience(Some(HORIZON_PATIENCE));
    // The horizon is the shell's own output, not a command anyone typed: it is retained as `look`
    // always was, and it carries no footer (ADR-1196).
    session.set_footer_quiet(true);
    let _ = run_source(session, "look", reporter);
    session.set_footer_quiet(false);
    crate::spatial::set_horizon_patience(None);
    session.set_status(before);
}

/// `EX_IOERR` of `sysexits.h`: what the shell leaves with when history it was told must be durable
/// cannot be kept (ADR-1195).
const EX_IOERR: u8 = 74;

/// Whether the user's policy makes a history failure fatal (v0.7 §45.6, ADR-1195).
fn strict_durability(session: &Session) -> bool {
    session.settings().flag("history.strict_durability") == Some(true)
}

/// A history failure as the structured error a strict policy reports it as.
fn history_failure(error: &ono_history::HistoryError) -> ono_value::ErrorValue {
    let code = match error.kind() {
        std::io::ErrorKind::NotFound => ono_core::ErrorCode::IoNotFound,
        std::io::ErrorKind::NotADirectory | std::io::ErrorKind::IsADirectory => {
            ono_core::ErrorCode::IoNotDirectory
        }
        _ => ono_core::ErrorCode::IoPermissionDenied,
    };
    ono_value::ErrorValue::new(code, error.to_string()).with_help(
        "`history.strict_durability` is on, so the shell does not run commands it cannot record \
         (v0.7 §45.6, ADR-1195)",
    )
}

/// Opens the persistent history, saying what went wrong rather than losing it silently (v0.7
/// §42.3, §45.6, ADR-1195): unreadable entries are skipped with a warning, and a history that
/// cannot be opened leaves the session without one — or, under `history.strict_durability`, ends
/// it with `EX_IOERR`.
fn open_history(
    session: &Session,
    options: &Options,
    reporter: &Reporter,
) -> Result<Option<History>, ExitStatus> {
    if options.no_config {
        return Ok(None);
    }
    let Some(path) = config::history_path(session) else {
        return Ok(None);
    };
    match History::open(&path, Policy::default()) {
        Ok(history) => {
            let skipped = history.unreadable();
            if skipped > 0 {
                reporter.warning(&format!(
                    "{skipped} history {} in {} could not be read and {} skipped; the rest of the \
                     history is intact",
                    if skipped == 1 { "entry" } else { "entries" },
                    path.display(),
                    if skipped == 1 { "was" } else { "were" },
                ));
            }
            Ok(Some(history))
        }
        Err(error) if strict_durability(session) => {
            reporter.error(&history_failure(&error));
            Err(ExitStatus::from_code(EX_IOERR))
        }
        Err(error) => {
            reporter.warning(&format!(
                "{error}; this session's commands will not be remembered (v0.7 §45.6)"
            ));
            Ok(None)
        }
    }
}

/// The context the command ran in, projected onto the history entry (v0.2 §20.1, ADR-1194): the
/// link, the spatial place and the historical instant the prompt shows — the same sources, never a
/// second context record (v0.7 §3.8).
fn context_snapshot(session: &Session) -> ono_history::ContextSnapshot {
    let mut context = ono_history::ContextSnapshot::default();
    let linked = session.frames().iter().rev().find_map(|frame| {
        matches!(frame.frame.kind(), ono_command::FrameKind::Link)
            .then(|| frame.frame.identity().to_string())
    });
    #[cfg(feature = "spatial")]
    let linked = linked.or_else(crate::spatial::host_segment);
    if let Some(link) = linked {
        context = context.with_link(link);
    }
    if session.settings().flag("spatial.enabled") != Some(false)
        && let Some(place) = crate::spatial::place_segment()
    {
        context = context.with_place(place);
    }
    if let Some(at) = crate::temporal::historical_instant() {
        context = context.with_at(at);
    }
    context
}

/// Every variable a command's expansion could read — the environment and the session's text
/// bindings — so history can redact a secret-named one's value wherever expansion put it (v0.7
/// §32.5, ADR-1207).
fn expandable_variables(session: &Session) -> Vec<(String, String)> {
    let environment = session.env().iter().map(|(name, value)| {
        (
            name.to_string_lossy().into_owned(),
            value.to_string_lossy().into_owned(),
        )
    });
    let bindings = session
        .bindings()
        .into_iter()
        .filter_map(|(name, value)| match value {
            ono_value::Value::String(text) => Some((name, text.to_string())),
            _ => None,
        });
    environment.chain(bindings).collect()
}

/// The reference, summary and mutation summary of the last result the command retained, if it
/// retained one (ADR-1194). A summary and counts — never a value (v0.7 §16.5).
fn with_result(
    session: &Session,
    newest_before: Option<ono_history::ResultRef>,
    outcome: HistoryOutcome,
) -> HistoryOutcome {
    let results = session.result_history();
    let Some(reference) = results
        .newest()
        .filter(|newest| Some(*newest) != newest_before)
    else {
        return outcome;
    };
    let state = results.inspect(reference);
    let Some(summary) = state.summary() else {
        return outcome;
    };
    let mutations = results
        .resolve(reference)
        .map(|values| ono_history::MutationSummary::of(values))
        .unwrap_or_default();
    outcome
        .with_result(reference, summary.clone())
        .with_mutations(mutations)
}

mod config {
    use std::path::PathBuf;

    use crate::session::Session;

    pub fn history_path(session: &Session) -> Option<PathBuf> {
        crate::config::state_dir(session).map(|directory| directory.join("history.jsonl"))
    }
}

/// Parses and runs one piece of source, reporting anything that goes wrong.
pub fn run_source(session: &mut Session, source: &str, reporter: &Reporter) -> ExitStatus {
    let parsed = ono_parser::parse(source);
    if parsed.has_errors() || !parsed.is_complete() {
        for diagnostic in parsed.diagnostics() {
            reporter.diagnostic(source, diagnostic);
        }
        let status = ExitStatus::USAGE;
        session.set_status(status);
        return status;
    }

    let mut report = |error: &ono_value::ErrorValue| reporter.error(error);
    crate::eval::run_program(session, parsed.program(), source, &mut report)
}

/// Reads a whole script from a reader and runs it.
pub fn run_from_reader(
    session: &mut Session,
    reporter: &Reporter,
    reader: &mut impl std::io::Read,
) -> ExitStatus {
    let mut source = String::new();
    if let Err(error) = reader.read_to_string(&mut source) {
        reporter.error(&crate::builtin::io_error(
            std::path::Path::new("<stdin>"),
            &error,
        ));
        return ExitStatus::FAILURE;
    }
    run_source(session, &source, reporter)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ono_editor::Completer;

    use super::{ShellCompleter, path_candidates_in, short_path};

    fn completer() -> ShellCompleter {
        ShellCompleter {
            commands: vec!["cd".to_owned(), "git".to_owned()],
            // These tests are about the parts of a line the contracts and the filesystem
            // answer; a provider that would read the real machine has no place in them.
            values: None,
            adapters: None,
            resolver: None,
            definitions: None,
            link: super::SharedLink::default(),
        }
    }

    #[test]
    fn should_offer_a_target_from_the_registry_when_a_verb_has_been_typed() {
        // Spec §15.1: completion is system exploration, and the registry is the only source that
        // knows a verb has targets at all.
        let completion = completer().complete("get pro", 7);
        assert!(
            completion.texts().contains(&"process"),
            "got {:?}",
            completion.candidates
        );
        assert_eq!(
            completion.span.start(),
            4,
            "the target word is what gets replaced"
        );
        assert_eq!(completion.span.end(), 7);
    }

    #[test]
    fn should_offer_a_verb_at_the_start_of_a_stage() {
        let completion = completer().complete("ge", 2);
        assert!(
            completion.texts().contains(&"get"),
            "got {:?}",
            completion.candidates
        );
    }

    #[test]
    fn should_offer_a_verb_after_a_pipe_because_a_new_stage_starts_there() {
        let completion = completer().complete("get process | whe", 17);
        assert!(
            completion.texts().contains(&"where"),
            "got {:?}",
            completion.candidates
        );
    }

    #[test]
    fn should_offer_an_option_the_command_declares_when_a_dash_has_been_typed() {
        let completion = completer().complete("get process --tr", 16);
        assert!(
            completion
                .candidates
                .iter()
                .any(|candidate| candidate.text().contains("tree")),
            "got {:?}",
            completion.candidates
        );
    }

    #[test]
    fn should_complete_the_line_when_the_editor_is_given_a_tab() {
        // The completer is only useful if the editor actually reaches it, and the wiring between
        // them is the kind of thing that looks right and is not.
        use ono_editor::{Editor, KeyCode, KeyPress, Outcome};

        let mut editor = Editor::new().with_completer(completer());
        for character in "get pro".chars() {
            assert!(matches!(
                editor.feed(KeyPress::char(character)),
                Outcome::Continue | Outcome::Redraw
            ));
        }
        editor.feed(KeyPress::key(KeyCode::Tab));
        assert_eq!(
            editor.line(),
            "get process",
            "Tab must complete the target the registry knows"
        );
    }

    #[test]
    fn should_not_offer_a_filesystem_path_where_an_option_was_asked_for() {
        // A path is the filesystem's business and an option is the registry's; offering both
        // would bury the answer the user asked for.
        let completion = completer().complete("get process --", 14);
        assert!(
            completion
                .candidates
                .iter()
                .all(|candidate| !candidate.text().contains('/')),
            "got {:?}",
            completion.candidates
        );
    }

    #[test]
    fn should_offer_only_targets_when_a_verb_waits_for_its_target() {
        // Spec §15.1: `get <tab>` shows the targets. Sorted in among the working directory's
        // entries they were lost in any directory holding more than a screenful of files. The
        // tests run in the crate's directory, so `Cargo.toml` and `src/` are always there to leak.
        let completion = completer().complete("get ", 4);
        assert!(
            completion.texts().contains(&"process"),
            "got {:?}",
            completion.candidates
        );
        assert!(
            !completion.texts().contains(&"Cargo.toml") && !completion.texts().contains(&"src/"),
            "a target position is not a path, got {:?}",
            completion.candidates
        );
    }

    #[test]
    fn should_offer_only_fields_when_a_filter_waits_for_one() {
        // Spec §15.1: `get process | where <tab>` shows Process fields, and nothing from the disk.
        let line = "get process | where ";
        let completion = completer().complete(line, line.len());
        assert!(
            completion.texts().contains(&"pid"),
            "got {:?}",
            completion.candidates
        );
        assert!(
            !completion.texts().contains(&"Cargo.toml") && !completion.texts().contains(&"src/"),
            "a field position is not a path, got {:?}",
            completion.candidates
        );
    }

    #[test]
    fn should_offer_no_directory_entry_inside_a_predicate() {
        // Issue #133: after the first word of a predicate the registry had nothing to say, and
        // the working directory answered instead. The tests run in the crate's directory, so
        // `Cargo.toml` and `src/` are always there to leak.
        for line in ["get process | where cpu ", "get process | where cpu > "] {
            let completion = completer().complete(line, line.len());
            assert!(
                !completion.texts().contains(&"Cargo.toml")
                    && !completion.texts().contains(&"src/"),
                "`{line}` is not a path position, got {:?}",
                completion.candidates
            );
        }
    }

    #[test]
    fn should_offer_the_operators_of_a_field_at_the_prompt() {
        let line = "get process | where cpu ";
        let completion = completer().complete(line, line.len());
        assert!(
            completion.texts().contains(&">="),
            "issue #134: after a field its comparisons, got {:?}",
            completion.candidates
        );
    }

    #[test]
    fn should_replace_only_the_token_under_the_cursor_in_a_compact_expression() {
        // `size>5G` is one word; the candidate `5GiB` replaces the `5G` and nothing before it.
        let line = "get filesystem | where size>5G";
        let completion = completer().complete(line, line.len());
        assert!(
            completion.texts().contains(&"5GiB"),
            "got {:?}",
            completion.candidates
        );
        assert_eq!(completion.span.start() as usize, line.len() - 2);
    }

    #[test]
    fn should_carry_each_candidates_doc_to_the_editor() {
        // Issue #136: the registry's docs used to be dropped here, before the editor saw them.
        let line = "get process | where pi";
        let completion = completer().complete(line, line.len());
        let pid = completion
            .candidates
            .iter()
            .find(|candidate| candidate.text() == "pid")
            .expect("`pid` is offered");
        assert_eq!(pid.doc(), Some("The process id."));
    }

    #[test]
    fn should_still_offer_paths_where_the_registry_has_no_vocabulary() {
        // `get file` takes a path; the registry declares no word for it, so the disk answers.
        let completion = completer().complete("get file sr", 11);
        assert!(
            completion.texts().contains(&"src/"),
            "got {:?}",
            completion.candidates
        );
    }

    #[test]
    fn should_offer_the_parent_directory_with_its_slash_when_two_dots_are_typed() {
        // Issue #123: `read_dir` never yields `..`, so nothing could ever start with it and Tab
        // after `cd ..` was silent. The prefix names a directory; it is offered as one.
        let directory = ono_testkit::scratch();
        std::fs::create_dir_all(directory.path().join("child")).expect("fixture");
        let here = directory.path().join("child");

        assert_eq!(
            path_candidates_in(&here, "..", &mut false),
            vec!["../".to_owned()]
        );
        assert_eq!(
            path_candidates_in(&here, "../..", &mut false),
            vec!["../../".to_owned()]
        );
    }

    #[test]
    fn should_offer_the_current_directory_beside_its_hidden_entries_when_a_dot_is_typed() {
        let directory = ono_testkit::scratch();
        directory.write(".hidden", "");
        std::fs::create_dir_all(directory.path().join(".git")).expect("fixture");

        assert_eq!(
            path_candidates_in(directory.path(), ".", &mut false),
            vec!["./".to_owned(), ".git/".to_owned(), ".hidden".to_owned()]
        );
    }

    #[test]
    fn should_offer_an_ordinary_directory_once_however_it_is_reached() {
        // The entry branch already answers `src/`; the directory rule must not answer it twice.
        let directory = ono_testkit::scratch();
        std::fs::create_dir_all(directory.path().join("src")).expect("fixture");
        directory.write("srv.txt", "");

        assert_eq!(
            path_candidates_in(directory.path(), "src", &mut false),
            vec!["src/".to_owned()]
        );
        assert_eq!(
            path_candidates_in(directory.path(), "sr", &mut false),
            vec!["src/".to_owned(), "srv.txt".to_owned()]
        );
    }

    #[test]
    fn should_show_a_short_path_whole_when_it_already_fits() {
        assert_eq!(short_path(Path::new("/etc"), None), "/etc");
        assert_eq!(
            short_path(Path::new("/var/log/nginx"), None),
            "/var/log/nginx"
        );
    }

    #[test]
    fn should_write_the_home_directory_as_a_tilde_when_the_path_is_inside_it() {
        let home = Path::new("/home/case");
        assert_eq!(short_path(Path::new("/home/case"), Some(home)), "~");
        assert_eq!(short_path(Path::new("/home/case/src"), Some(home)), "~/src");
    }

    #[test]
    fn should_keep_the_last_component_whole_however_long_the_path_is() {
        let shown = short_path(
            Path::new("/home/case/projects/ono-sendai/crates/ono-cli/src"),
            None,
        );
        assert!(shown.ends_with("/src"), "got {shown}");
    }

    #[test]
    fn should_shrink_only_as_far_as_it_must_to_fit_the_prompt() {
        // Spec §4.2 asks the prompt to stay short; a prompt wider than the terminal wraps and
        // takes the line being typed with it.
        let shown = short_path(Path::new("/home/case/projects/ono-sendai/crates"), None);
        assert!(ono_render::display_width(&shown) <= 32, "got {shown}");
        assert!(
            shown.contains("ono-sendai") || shown.contains("crates"),
            "the components nearest the end must survive, got {shown}"
        );
    }

    #[test]
    fn should_measure_the_prompt_path_in_display_cells() {
        // v0.7 §20.3 (ADR-1143): the prompt's budget is the cells the terminal draws. A path of
        // CJK names is twice as wide as it has characters, and one with combining marks is
        // narrower — each is shrunk exactly as far as its drawn width demands.
        let wide = short_path(
            Path::new("/データ/プロジェクト/東京サーバー/設定ファイル"),
            None,
        );
        assert!(
            ono_render::display_width(&wide) <= 32,
            "got {wide} ({} cells)",
            ono_render::display_width(&wide)
        );
        let combining = "/e\u{301}\u{302}\u{303}te\u{301}\u{302}\u{303}/a\u{300}\u{301}\u{302}ge\u{301}\u{302}\u{303}/o\u{308}\u{301}\u{302}l/u\u{308}\u{301}\u{302}ber";
        assert_eq!(
            short_path(Path::new(combining), None),
            combining,
            "20 cells fit whole, however many characters draw them"
        );
    }

    #[test]
    fn should_keep_two_characters_of_a_dotted_component_so_it_stays_recognisable() {
        let shown = short_path(
            Path::new("/home/case/.config/some-application/with/a/deep/tree"),
            None,
        );
        assert!(shown.contains(".c"), "got {shown}");
    }

    #[test]
    fn should_leave_a_single_component_alone_however_long_it_is() {
        let long = "/a-directory-with-an-unreasonably-long-single-name";
        assert_eq!(short_path(Path::new(long), None), long);
    }

    /// The prompt as a person reads it at a terminal of `width` columns, without colour.
    fn prompt_at(session: &mut crate::session::Session, elevated: bool, width: usize) -> String {
        super::fit_prompt(
            super::prompt_segments(session, elevated),
            super::prompt_budget(width),
        )
        .render(
            &ono_render::Theme::default(),
            ono_render::Presentation::Pipe,
        )
    }

    #[test]
    fn should_mark_an_elevated_identity() {
        // v0.7 §11.5: "When Ono knows it is operating with materially elevated privileges, the
        // prompt SHOULD make that visible without resorting to alarm fatigue" — v0.2's ` root`
        // segment and `#` terminator, in words, and at every width (ADR-1136 decision 4).
        let mut session = crate::session::Session::new(false);
        for width in [20, 40, 80, 120] {
            let elevated = prompt_at(&mut session, true, width);
            assert!(
                elevated.contains(" root") && elevated.ends_with(" # "),
                "at {width} columns an elevated identity is named and ends in `#`: {elevated:?}"
            );
            let ordinary = prompt_at(&mut session, false, width);
            assert!(
                !ordinary.contains("root") && ordinary.ends_with(" > "),
                "an ordinary identity carries neither: {ordinary:?}"
            );
        }
    }

    #[test]
    fn should_shorten_the_location_before_it_drops_the_place_or_the_link() {
        // v0.7 §10.3: the place and path rank below the link identity and above decoration, so
        // under width pressure they shrink to the component that says where you are.
        let segments = vec![
            super::Segment::new("testbox", ono_render::Token::PromptLink, super::Role::Link),
            super::Segment::new(
                "/compute/process/nginx",
                ono_render::Token::PromptContext,
                super::Role::Place,
            ),
            super::Segment::new("://", ono_render::Token::Dim, super::Role::Separator),
            super::Segment::new(
                "~/one/two/three/four",
                ono_render::Token::PromptContext,
                super::Role::Location,
            ),
            super::Segment::new(" git:main", ono_render::Token::Dim, super::Role::Vcs),
            super::Segment::new(" [PAST?]", ono_render::Token::Warning, super::Role::Marker),
            super::Segment::new(" > ", ono_render::Token::Dim, super::Role::Terminator),
        ];
        let shown = |budget: usize| {
            super::fit_prompt(segments.clone(), budget).render(
                &ono_render::Theme::default(),
                ono_render::Presentation::Pipe,
            )
        };
        assert_eq!(
            shown(200),
            "testbox/compute/process/nginx://~/one/two/three/four git:main [PAST?] > "
        );
        assert_eq!(
            shown(70),
            "testbox/compute/process/nginx://~/one/two/three/four [PAST?] > ",
            "the decoration goes first"
        );
        assert_eq!(
            shown(49),
            "testbox/compute/process/nginx://…/four [PAST?] > ",
            "then the location shrinks to where you are"
        );
        assert_eq!(
            shown(36),
            "testbox/…/nginx://…/four [PAST?] > ",
            "then the place does"
        );
        assert_eq!(
            shown(10),
            "testbox://… [PAST?] > ",
            "and what cannot shrink further stays, wider than the budget, rather than lose the \
             link or the marker"
        );
    }

    #[test]
    fn should_quote_a_place_or_a_location_that_could_pass_for_a_marker_of_the_prompt() {
        // FINAL-SEC S1: a process names itself and a directory is named by whoever made it, and
        // `comm = "x [PAST?] #"` or `cd "dirx [PAST]"` drew markers no colour told from the
        // shell's own. Data that holds whitespace or a marker's characters is drawn quoted.
        let segments = |place: &str, location: &str| {
            vec![
                super::Segment::new("local", ono_render::Token::PromptLink, super::Role::Link),
                super::Segment::new(place, ono_render::Token::PromptContext, super::Role::Place),
                super::Segment::new("://", ono_render::Token::Dim, super::Role::Separator),
                super::Segment::new(
                    location,
                    ono_render::Token::PromptContext,
                    super::Role::Location,
                ),
                super::Segment::new(" > ", ono_render::Token::Dim, super::Role::Terminator),
            ]
        };
        let shown = |segments: Vec<super::Segment>, budget: usize| {
            super::fit_prompt(segments, budget).render(
                &ono_render::Theme::default(),
                ono_render::Presentation::Pipe,
            )
        };
        assert_eq!(
            shown(segments("/process/x [PAST?] #", "~/dirx [PAST]"), 200),
            "local/process/\"x [PAST?] #\"://~/\"dirx [PAST]\" > "
        );
        assert_eq!(
            shown(segments("/process/x disconnected", "~/a\" [PAST] \"b"), 200),
            "local/process/\"x disconnected\"://~/\"a\\\" [PAST] \\\"b\" > ",
            "a quote inside the name is escaped, so the quoted form has one reading"
        );
        assert_eq!(
            shown(segments("/process/nginx", "~/src/ono"), 200),
            "local/process/nginx://~/src/ono > ",
            "a plain name is drawn as it is"
        );
        let narrow = shown(
            segments("/process/x [PAST?] #", "~/one/two/three/dirx [PAST]"),
            20,
        );
        assert!(
            !narrow.contains(" [PAST") || narrow.contains("\"x [PAST?] #\""),
            "under width pressure the shortened data stays quoted: {narrow:?}"
        );
    }

    #[test]
    fn should_quote_data_that_holds_a_character_drawn_blank_before_a_marker_of_the_prompt() {
        // DELTA-REV SF1: quoting only whitespace left the characters that draw as a blank cell
        // and are not whitespace — U+2800 above all, which git accepts in a branch name — so
        // `main⠀#⠀disconnected` and a directory `x⠀disconnected` still drew markers no colour
        // told from the shell's own. Data is drawn bare only when every character of it is a
        // visible one; otherwise it is quoted, and a marker inside quotes is never the shell's.
        let blanks = [
            '\u{2800}', '\u{3164}', '\u{115f}', '\u{1160}', '\u{ffa0}', '\u{2000}', '\u{2005}',
            '\u{200a}', '\u{205f}', '\u{a0}', '\u{180e}', '\u{3000}', '\u{200b}', '\u{17b5}',
        ];
        let markers = ["[PAST]", "[PAST?]", "#", "disconnected", "root", "+2", ">"];
        let shown = |link: &str, place: &str, location: &str, branch: &str| {
            super::fit_prompt(
                vec![
                    super::Segment::new(link, ono_render::Token::PromptLink, super::Role::Link),
                    super::Segment::new(
                        place,
                        ono_render::Token::PromptContext,
                        super::Role::Place,
                    ),
                    super::Segment::new("://", ono_render::Token::Dim, super::Role::Separator),
                    super::Segment::new(
                        location,
                        ono_render::Token::PromptContext,
                        super::Role::Location,
                    ),
                    super::Segment::new(
                        format!(" git:{branch}"),
                        ono_render::Token::Dim,
                        super::Role::Vcs,
                    ),
                    super::Segment::new(" > ", ono_render::Token::Dim, super::Role::Terminator),
                ],
                400,
            )
            .render(
                &ono_render::Theme::default(),
                ono_render::Presentation::Pipe,
            )
        };
        for blank in blanks {
            for marker in markers {
                let hostile = format!("x{blank}{marker}");
                let quoted = ono_render::sanitise(&format!("\"{hostile}\""));
                let prompt = shown(
                    &hostile,
                    &format!("/process/{hostile}"),
                    &format!("~/{hostile}"),
                    &format!("main{blank}{marker}"),
                );
                assert_eq!(
                    prompt,
                    format!(
                        "{quoted}/process/{quoted}://~/{quoted} git:{} > ",
                        ono_render::sanitise(&format!("\"main{blank}{marker}\""))
                    ),
                    "U+{:04X} before {marker:?} is drawn only inside quotes",
                    u32::from(blank)
                );
            }
        }
        assert_eq!(
            shown(
                "local",
                "/process/nginx",
                "~/src/ono",
                "feature/v0.7-fix#12"
            ),
            "local/process/nginx://~/src/ono git:feature/v0.7-fix#12 > ",
            "plain names, and a branch a person names with `#`, are drawn as they are"
        );
        assert_eq!(
            shown("local", "/process/données", "~/日本語/Ωmega", "main"),
            "local/process/données://~/日本語/Ωmega git:main > ",
            "the letters and digits of every script are visible, and drawn bare"
        );
    }

    #[test]
    fn should_not_draw_a_branch_whose_name_git_would_refuse() {
        // FINAL-SEC S1: `.git/HEAD` is whatever the checkout says, and `ref: refs/heads/main
        // [PAST] # disconnected` drew three of the prompt's markers after `git:`.
        let checkout = ono_testkit::scratch();
        std::fs::create_dir_all(checkout.path().join(".git")).expect("a checkout");
        let head = |text: &str| {
            std::fs::write(checkout.path().join(".git/HEAD"), text).expect("a HEAD");
            super::branch_of(&checkout.path().join(".git"))
        };
        for hostile in [
            "ref: refs/heads/main [PAST] # disconnected\n",
            "ref: refs/heads/main[PAST]\n",
            "ref: refs/heads/a\u{a0}disconnected\n",
            "ref: refs/heads/a..b\n",
            "ref: refs/heads/.hidden\n",
            "ref: refs/heads/x.lock\n",
        ] {
            assert_eq!(head(hostile), None, "{hostile:?} is not drawn");
        }
        for (plain, branch) in [
            ("ref: refs/heads/main\n", "main"),
            (
                "ref: refs/heads/feature/v0.7-fix#12\n",
                "feature/v0.7-fix#12",
            ),
        ] {
            assert_eq!(head(plain).as_deref(), Some(branch), "{plain:?}");
        }
    }

    #[cfg(feature = "spatial")]
    #[tokio::test]
    async fn should_say_the_neighbourhood_is_pending_while_the_spatial_state_is_busy() {
        // v0.7 §45.3, ADR-1203 decision 3: while something behind the prompt holds the spatial
        // state, `enter <Tab>` cannot read the neighbourhood — and says so, marking the set
        // partial, instead of answering an empty set as if the place had no neighbours (#311).
        let held = crate::spatial::session::spatial_session().await;
        let answer = completer().answer("enter ", 6);
        drop(held);
        assert!(
            !answer.complete,
            "a neighbourhood that could not be read is pending, not empty: {answer:?}"
        );
        let free = completer().answer("enter ", 6);
        assert!(
            free.complete,
            "and once the state is free it is read: {free:?}"
        );
    }
}
