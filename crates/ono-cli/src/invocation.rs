//! How `ono` was started (ADR-0010).
//!
//! Argument handling happens before any I/O, so that `--help` and `--version` cost nothing and a
//! non-interactive invocation never touches a terminal it was not given.

use std::path::PathBuf;

/// What the shell was asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    /// Read from the terminal until the user leaves.
    Interactive(Options),
    /// `ono deck`: the same interactive session, presented as the Deck (v0.8 §5.1, ADR-1454).
    Deck(Options),
    /// Run the given source, then exit with its status.
    Source(String, Options),
    /// Run a script file, then exit with its status.
    Script(PathBuf, Vec<String>, Options),
    /// Read a script from standard input.
    Stdin(Options),
    /// Serve this machine's providers (spec §21.2): the remote end of a link, over stdin/stdout
    /// or over the authenticated transport of §21.5 when `--listen` says where.
    Agent(Options, AgentOptions),
    /// Print this shell's own peer fingerprint and exit (v0.4.1 §8.5).
    ///
    /// The non-secret half of the identity of §8.1, and the canonical spelling: the same
    /// fingerprint `--agent --print-host-key` prints, asked for without claiming to be an agent.
    PrintPeerKey,
    /// Complete `line` at `cursor` the way the prompt would, print the answer as one
    /// `ono.completion/1` JSON document and exit — the non-interactive completion surface
    /// (issue #176, ADR-0945). `cursor` is a byte offset; `None` is the end of the line.
    Complete {
        /// The line to complete.
        line: String,
        /// Where the cursor stands, as a byte offset into `line`.
        cursor: Option<usize>,
        /// The configuration options given before `--complete`.
        options: Options,
    },
    /// Print the version and exit.
    Version,
    /// Print usage and exit.
    Help,
    /// The command line could not be understood.
    Usage(String),
}

/// What `--agent` was asked to serve, and with which identity (spec §21.4, §21.5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentOptions {
    /// The address to listen on for Ono's own authenticated transport; `None` serves
    /// stdin/stdout, which is what an ssh-carried agent reads.
    pub listen: Option<String>,
    /// The file the host identity lives in, overriding the configuration directory's.
    pub host_key: Option<PathBuf>,
    /// Print this host's key fingerprint and exit — what a person pins the host by.
    pub print_host_key: bool,
    /// The links a listening agent holds of its own, `<name>=<host:port>` each (ADR-1097).
    pub links: Vec<String>,
}

/// Settings taken from the command line rather than from configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// Skip every configuration layer below the command line (ADR-0010).
    pub no_config: bool,
    /// A configuration file replacing the system and user layers.
    pub config: Option<PathBuf>,
    /// Settings the command line spells as flags — `--plain`, `--rich`, `--no-color`,
    /// `--color` — applied at the invocation layer, in the order given (ADR-1129, ADR-1142).
    pub settings: Vec<(&'static str, String)>,
}

/// The presentation flags, each the invocation-layer spelling of a setting (v0.7 §4.6, §39.1,
/// ADR-1142): the flag, the setting it sets and the word it sets it to. `--color` takes its word
/// from the command line.
pub const SETTING_FLAGS: &[(&str, &str, Option<&str>)] = &[
    ("--plain", "render.tty", Some("plain")),
    ("--rich", "render.tty", Some("rich")),
    ("--no-color", "render.color", Some("never")),
    ("--color", "render.color", None),
];

impl Invocation {
    /// Reads the command line, which is `args` without the program name.
    ///
    /// ```
    /// # use ono_cli::invocation::Invocation;
    /// let invocation = Invocation::from_args(["-c", "echo hi"].map(String::from));
    /// assert!(matches!(invocation, Invocation::Source(source, _) if source == "echo hi"));
    /// ```
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Options::default();
        let mut rest = args.into_iter().peekable();
        let mut after_separator = false;

        while let Some(argument) = rest.peek().cloned() {
            match argument.as_str() {
                "--version" | "-V" => {
                    rest.next();
                    return Self::Version;
                }
                "--help" | "-h" => {
                    rest.next();
                    return Self::Help;
                }
                "--print-peer-key" => {
                    rest.next();
                    return Self::PrintPeerKey;
                }
                "--agent" => {
                    rest.next();
                    let mut agent = AgentOptions::default();
                    while let Some(argument) = rest.next() {
                        match argument.as_str() {
                            // v0.4.1 §11.1: the socket is opened by this flag and by nothing
                            // else. The address is optional because a first `--listen` on a
                            // machine should reach the machine rather than the building, and
                            // `DEFAULT_LISTEN_ADDRESS` is that — never a trust decision, which
                            // §11.3 forbids a loopback address from being.
                            "--listen" => {
                                let given = match rest.peek() {
                                    Some(next) if !next.starts_with('-') => rest.next(),
                                    _ => None,
                                };
                                agent.listen = Some(given.unwrap_or_else(default_listen_address));
                            }
                            "--host-key" => match rest.next() {
                                Some(path) => agent.host_key = Some(PathBuf::from(path)),
                                None => return Self::Usage("--host-key needs a path".to_owned()),
                            },
                            "--print-host-key" => agent.print_host_key = true,
                            "--link" => match rest.next() {
                                Some(link) => agent.links.push(link),
                                None => {
                                    return Self::Usage(
                                        "--link needs <name>=<host:port>".to_owned(),
                                    );
                                }
                            },
                            other => {
                                return Self::Usage(format!(
                                    "unrecognised arguments after --agent: {other}"
                                ));
                            }
                        }
                    }
                    // ADR-1097: an agent reached over stdio serves one caller and holds no
                    // links of its own; only a listening agent does.
                    if !agent.links.is_empty() && agent.listen.is_none() {
                        return Self::Usage(
                            "--link needs --listen: an agent that serves one caller over stdio \
                             holds no links of its own"
                                .to_owned(),
                        );
                    }
                    return Self::Agent(options, agent);
                }
                "--complete" => {
                    rest.next();
                    let Some(line) = rest.next() else {
                        return Self::Usage("--complete needs a line to complete".to_owned());
                    };
                    let cursor = match rest.next().as_deref() {
                        None => None,
                        Some("--cursor") => match rest.next().map(|n| n.parse::<usize>()) {
                            Some(Ok(cursor)) => Some(cursor),
                            _ => {
                                return Self::Usage(
                                    "--cursor needs a byte offset into the line".to_owned(),
                                );
                            }
                        },
                        Some(other) => {
                            return Self::Usage(format!(
                                "unrecognised arguments after --complete: {other}"
                            ));
                        }
                    };
                    if let Some(extra) = rest.next() {
                        return Self::Usage(format!(
                            "unrecognised arguments after --complete: {extra}"
                        ));
                    }
                    if cursor.is_some_and(|at| at > line.len() || !line.is_char_boundary(at)) {
                        return Self::Usage(
                            "--cursor must be a byte offset at a character boundary of the line"
                                .to_owned(),
                        );
                    }
                    return Self::Complete {
                        line,
                        cursor,
                        options,
                    };
                }
                "--plain" | "--rich" | "--no-color" => {
                    rest.next();
                    if let Some((_, key, Some(word))) = SETTING_FLAGS
                        .iter()
                        .find(|(flag, ..)| *flag == argument.as_str())
                    {
                        options.settings.push((key, (*word).to_owned()));
                    }
                }
                flag if flag == "--color" || flag.starts_with("--color=") => {
                    rest.next();
                    let word = match flag.strip_prefix("--color=") {
                        Some(word) => Some(word.to_owned()),
                        None => rest.next(),
                    };
                    match word {
                        Some(word) if ono_render::ColorPreference::from_word(&word).is_some() => {
                            options.settings.push(("render.color", word));
                        }
                        _ => {
                            return Self::Usage(format!(
                                "--color takes one of {}",
                                ono_render::ColorPreference::WORDS.join(", ")
                            ));
                        }
                    }
                }
                "--no-config" => {
                    rest.next();
                    options.no_config = true;
                }
                "--config" => {
                    rest.next();
                    match rest.next() {
                        Some(path) => options.config = Some(PathBuf::from(path)),
                        None => return Self::Usage("--config needs a path".to_owned()),
                    }
                }
                "-c" => {
                    rest.next();
                    return match rest.next() {
                        Some(source) => Self::Source(source, options),
                        None => Self::Usage("-c needs a command to run".to_owned()),
                    };
                }
                "-" => {
                    rest.next();
                    return Self::Stdin(options);
                }
                "--" => {
                    rest.next();
                    after_separator = true;
                    break;
                }
                flag if flag.starts_with('-') && flag.len() > 1 => {
                    return Self::Usage(format!("unrecognised arguments: {flag}"));
                }
                _ => break,
            }
        }

        match rest.next() {
            // `deck` alone, as the first word after the options and not after `--`, asks for the
            // Deck; a script named `deck` is still `ono ./deck` or `ono -- deck` (ADR-1454).
            Some(word) if word == "deck" && !after_separator && rest.peek().is_none() => {
                Self::Deck(options)
            }
            Some(path) => Self::Script(PathBuf::from(path), rest.collect(), options),
            None => Self::Interactive(options),
        }
    }
}

/// Where `--agent --listen` binds when no address follows it (v0.4.1 §11.1).
#[cfg(feature = "remote")]
fn default_listen_address() -> String {
    ono_remote::DEFAULT_LISTEN_ADDRESS.to_owned()
}

/// A build without the remote tier refuses `--agent` before anything binds (ADR-0910), so there
/// is no address to default to.
#[cfg(not(feature = "remote"))]
const fn default_listen_address() -> String {
    String::new()
}
