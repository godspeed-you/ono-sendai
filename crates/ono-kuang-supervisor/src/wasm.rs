//! The `wasm-component` tier of spec §31.10 (issue #3 (b), ADR-0569): a package's component
//! runs inside the WebAssembly component runtime Ono embeds, and speaks the same framed protocol
//! over its WASI standard streams that a native process speaks over its pipes.
//!
//! What the tier gives by construction, because the guest is not a process: no descriptors, no
//! filesystem, no network, no environment — the WASI context is built with none of them — and a
//! memory ceiling the runtime enforces on every growth. What it does not give is a CPU ceiling:
//! a component that spins is preempted at every epoch so the host stays responsive, and is not
//! stopped; the confinement table says so as `not_provided`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tokio::io::DuplexStream;
use wasmtime::component::{Linker, ResourceTable};
use wasmtime::{Config, Engine, ResourceLimiter, Store};
use wasmtime_wasi::cli::{AsyncStdinStream, AsyncStdoutStream};
use wasmtime_wasi::p2::bindings::Command;
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

use crate::compiled::LoadFailure;

/// How often the runtime is asked to yield, so one busy component cannot hold the thread.
const EPOCH: Duration = Duration::from_millis(10);

/// The bytes a guest stream may hold before the host has read it.
const PIPE: usize = 64 * 1024;

/// What the runtime saw of the guest's memory: the last size it grew to, and the largest.
#[derive(Debug, Default)]
pub struct Gauge {
    current: AtomicU64,
    peak: AtomicU64,
}

impl Gauge {
    fn record(&self, bytes: u64) {
        self.current.store(bytes, Ordering::Relaxed);
        self.peak.fetch_max(bytes, Ordering::Relaxed);
    }

    /// The guest's linear memory now, in bytes.
    #[must_use]
    pub fn current(&self) -> u64 {
        self.current.load(Ordering::Relaxed)
    }

    /// The most linear memory the guest has had, in bytes.
    #[must_use]
    pub fn peak(&self) -> u64 {
        self.peak.load(Ordering::Relaxed)
    }
}

/// The store's state: the WASI context, the resource table, and the ceiling.
struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    memory: MemoryBudget,
    gauge: Arc<Gauge>,
}

/// The most core instances, linear memories and tables one component instance may create
/// (#326, ADR-1435). A component built by the usual tool chains has a handful of each; wasmtime's
/// defaults are ten thousand, each with its own cost in the shell's memory.
const MAX_INSTANCES: usize = 256;
const MAX_MEMORIES: usize = 16;
const MAX_TABLES: usize = 64;

/// What one component instance has committed across all of its linear memories, against the
/// plugin's memory ceiling (#326, ADR-1435).
///
/// A component instantiates several core modules, each of which may own a memory, and each memory
/// grows on its own. The ceiling is the plugin's, so it bounds their total: a component with four
/// memories cannot commit four ceilings.
#[derive(Debug)]
struct MemoryBudget {
    ceiling: u64,
    committed: u64,
}

impl MemoryBudget {
    const fn new(ceiling: u64) -> Self {
        Self {
            ceiling,
            committed: 0,
        }
    }

    /// Whether one memory may grow from `current` to `desired` bytes — a new memory starts at
    /// zero — counting the growth when it may.
    fn grow(&mut self, current: usize, desired: usize) -> bool {
        let current = u64::try_from(current).unwrap_or(u64::MAX);
        let desired = u64::try_from(desired).unwrap_or(u64::MAX);
        let total = self
            .committed
            .saturating_sub(current)
            .saturating_add(desired);
        if total > self.ceiling {
            return false;
        }
        self.committed = total;
        true
    }

    /// The bytes committed across every memory so far.
    const fn committed(&self) -> u64 {
        self.committed
    }
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl ResourceLimiter for State {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let allowed =
            maximum.is_none_or(|max| desired <= max) && self.memory.grow(current, desired);
        if allowed {
            self.gauge.record(self.memory.committed());
        }
        Ok(allowed)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(desired <= 1 << 20 && maximum.is_none_or(|max| desired <= max))
    }

    fn instances(&self) -> usize {
        MAX_INSTANCES
    }

    fn memories(&self) -> usize {
        MAX_MEMORIES
    }

    fn tables(&self) -> usize {
        MAX_TABLES
    }
}

/// The one engine every component shares, and the one `kuang-compile` compiles with: an artifact
/// loads only into an engine configured as the one that wrote it, so there is one configuration
/// (ADR-0870).
pub(crate) fn engine() -> Result<&'static Engine, String> {
    static ENGINE: OnceLock<Result<Engine, String>> = OnceLock::new();
    ENGINE
        .get_or_init(|| Engine::new(&config()?).map_err(|error| error.to_string()))
        .as_ref()
        .map_err(Clone::clone)
}

/// The exact wasmtime release this build links, as `Cargo.lock` resolves it; a test holds the
/// two together, so a bump cannot leave the key behind (ADR-0916).
pub(crate) const WASMTIME_VERSION: &str = "48.0.10";

/// The configuration of [`engine`], for the one engine and for a test that has to vary it.
pub(crate) fn config() -> Result<Config, String> {
    let mut config = Config::new();
    config.wasm_component_model(true).epoch_interruption(true);
    // Named explicitly, the host's triple makes the compiler infer none of this machine's
    // CPU features: an artifact is compiled for the architecture, so an image or a
    // system store built on one machine loads on every other of its kind (ADR-0914).
    config
        .target(&target_lexicon::Triple::host().to_string())
        .map_err(|error| error.to_string())?;
    // wasmtime's default stamps an artifact with its major version alone, and would map what
    // another patch release's compiler wrote — before or after a fix to it. The key is the
    // exact release (ADR-0916).
    config
        .module_version(wasmtime::ModuleVersionStrategy::Custom(format!(
            "wasmtime-{WASMTIME_VERSION}"
        )))
        .map_err(|error| error.to_string())?;
    Ok(config)
}

/// How a component ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    /// `run` returned: the component's own status.
    Returned {
        /// Whether it reported success.
        success: bool,
    },
    /// The runtime stopped it: a trap, a refused growth the guest could not survive, or a
    /// failure to instantiate.
    Trapped(String),
    /// The host ended it.
    Killed,
}

/// A running component: the task that drives it, the ticker that keeps it fair, and the gauge.
#[derive(Debug)]
pub struct WasmInstance {
    task: Option<tokio::task::JoinHandle<Result<Result<(), ()>, String>>>,
    ticker: tokio::task::JoinHandle<()>,
    gauge: Arc<Gauge>,
    exit: Option<Exit>,
}

impl WasmInstance {
    /// Loads the component at `entry` from its compiled artifact in the first of `stores` that
    /// holds one this engine maps (ADR-0870), and starts it, with its standard input and output
    /// as the protocol streams: the host writes into the returned writer and reads from the
    /// returned reader. Nothing else is given to it.
    ///
    /// # Errors
    ///
    /// [`LoadFailure::NotCompiled`] when no store holds an artifact this engine may map, and the
    /// engine's, the file's or the linker's own reason otherwise.
    pub fn spawn(
        entry: &Path,
        stores: &[PathBuf],
        memory_max: u64,
    ) -> Result<(Self, DuplexStream, DuplexStream), LoadFailure> {
        let engine = engine().map_err(LoadFailure::Unreadable)?;
        let component = crate::compiled::load(engine, entry, stores)?;
        let mut linker: Linker<State> = Linker::new(engine);
        wasmtime_wasi::p2::add_to_linker_async(&mut linker).map_err(|error| {
            LoadFailure::Unreadable(format!(
                "the WASI host functions could not be linked: {error}"
            ))
        })?;

        // Host → guest: the host writes `host_in`, the guest reads its stdin from `guest_in`.
        let (host_in, guest_in) = tokio::io::duplex(PIPE);
        // Guest → host: the guest writes its stdout into `guest_out`, the host reads `host_out`.
        let (guest_out, host_out) = tokio::io::duplex(PIPE);
        let wasi = WasiCtxBuilder::new()
            .stdin(AsyncStdinStream::new(guest_in))
            .stdout(AsyncStdoutStream::new(PIPE, guest_out))
            .build();
        let gauge = Arc::new(Gauge::default());
        let mut store = Store::new(
            engine,
            State {
                wasi,
                table: ResourceTable::new(),
                memory: MemoryBudget::new(memory_max),
                gauge: Arc::clone(&gauge),
            },
        );
        store.limiter(|state| state);
        store.epoch_deadline_async_yield_and_update(1);

        let ticker = {
            let engine = engine.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(EPOCH).await;
                    engine.increment_epoch();
                }
            })
        };
        let task = tokio::spawn(async move {
            let command = Command::instantiate_async(&mut store, &component, &linker)
                .await
                .map_err(|error| format!("the component could not be instantiated: {error}"))?;
            command
                .wasi_cli_run()
                .call_run(&mut store)
                .await
                .map_err(|error| error.to_string())
        });
        Ok((
            Self {
                task: Some(task),
                ticker,
                gauge,
                exit: None,
            },
            host_in,
            host_out,
        ))
    }

    /// What the runtime saw of the guest's memory.
    #[must_use]
    pub fn gauge(&self) -> &Arc<Gauge> {
        &self.gauge
    }

    /// Stops the component now. The task is aborted, which drops the store and everything in it.
    pub fn kill(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            self.exit = Some(Exit::Killed);
        }
        self.ticker.abort();
    }

    /// Waits for the component to end and says how.
    pub async fn wait(&mut self) -> Exit {
        if let Some(exit) = &self.exit {
            return exit.clone();
        }
        let exit = match self.task.take() {
            None => Exit::Killed,
            Some(task) => match task.await {
                Ok(Ok(Ok(()))) => Exit::Returned { success: true },
                Ok(Ok(Err(()))) => Exit::Returned { success: false },
                Ok(Err(trap)) => Exit::Trapped(trap),
                Err(_) => Exit::Killed,
            },
        };
        self.ticker.abort();
        self.exit = Some(exit.clone());
        exit
    }
}

impl Drop for WasmInstance {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.ticker.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::MemoryBudget;

    const MIB: usize = 1 << 20;

    #[test]
    fn should_refuse_growth_past_the_ceiling_counted_across_every_memory() {
        // #326: four memories, each asking for half the ceiling. Two fit; the third would take the
        // instance past it and is refused, however small it is on its own.
        let mut budget = MemoryBudget::new(64 * MIB as u64);
        assert!(budget.grow(0, 32 * MIB), "the first memory fits");
        assert!(budget.grow(0, 32 * MIB), "the second fills the ceiling");
        assert!(
            !budget.grow(0, 32 * MIB),
            "a third memory may not commit past the instance's ceiling"
        );
        assert!(!budget.grow(0, 1), "not even a page more, in any memory");
        assert_eq!(
            budget.committed(),
            64 * MIB as u64,
            "a refusal commits nothing"
        );
    }

    #[test]
    fn should_count_a_memory_s_growth_once_not_its_whole_size_again() {
        // A memory growing from 16 to 24 MiB adds 8 MiB to what the instance holds.
        let mut budget = MemoryBudget::new(40 * MIB as u64);
        assert!(budget.grow(0, 16 * MIB));
        assert!(budget.grow(0, 8 * MIB));
        assert!(budget.grow(16 * MIB, 24 * MIB), "24 + 8 is within 40");
        assert_eq!(budget.committed(), 32 * MIB as u64);
        assert!(!budget.grow(8 * MIB, 17 * MIB), "24 + 17 is past 40");
        assert_eq!(budget.committed(), 32 * MIB as u64);
    }
}
