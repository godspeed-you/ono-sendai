# syntax=docker/dockerfile:1.7
# Build and run the ono shell in a clean Linux environment.
#
# The acceptance suite runs against the binary produced here, not against a developer machine:
# a shell that only works where it was written is not a shell (docs/ACCEPTANCE.md).

FROM rust:1.95-slim-bookworm@sha256:d7482085ff5b415f84dba5647ae71606650bdef00db7aeb69f4b3d170c3e4082 AS builder
WORKDIR /build

# Registry and target caches survive between builds, so the acceptance suite stays cheap enough
# to run on every increment rather than only at the end (AUTONOMOUS_IMPLEMENTATION.md section 20).
ENV CARGO_TERM_COLOR=never CARGO_INCREMENTAL=0
COPY Cargo.toml Cargo.lock* rust-toolchain.toml clippy.toml rustfmt.toml ./
COPY crates ./crates
COPY xtask ./xtask
# The fuzz targets are a workspace member (ADR-0313). The image never builds them — it builds
# `ono-cli` and `ono-kuang-sdk` — but cargo loads every member's manifest before it builds
# anything, so the directory has to be here. Its corpus is a few hundred kilobytes.
COPY fuzz ./fuzz
# The machine-readable contracts are compile-time inputs, not documentation: `ono-value` and
# `ono-command` embed them with `include_str!`, so there is exactly one definition of a schema or
# a command in the process (spec section 27, section 36.4). Copying them here is what makes the
# container prove that the contracts ship with the binary rather than sitting beside it.
COPY docs/contracts ./docs/contracts
# `target/` survives in a cache mount, and cargo decides what to rebuild from *mtimes*. `COPY`
# preserves the host's mtimes, so a source file edited before the cached artifacts were written
# looks older than them and cargo declares the crate fresh — the image then ships the previous
# binary while carrying the new source, and the acceptance suite silently grades yesterday's
# code. Stamping the workspace sources with the build's own clock is what makes the referee
# grade what was copied. Only the workspace is stamped; the registry's sources keep their
# mtimes, so dependencies stay cached and only `crates/` and `xtask/` are recompiled.
#
# `ono` is built on its own, and installed before anything else is built. Cargo unifies features
# across the packages of one invocation, and `ono-kuang-sdk`'s `kuang-compile` enables wasmtime's
# compiler: built together, the shell would link the Cranelift it deliberately goes without
# (ADR-0870), and the image would prove nothing about the binary a release ships.
#
# The release tool (`xtask`) ships in no package and is graded by nothing, so it is built at the
# `release-tool` profile rather than the shipping one, in an invocation of its own: its fat-LTO
# link had become the longest step of this stage (issue #218, ADR-0865). What ships — `ono`,
# `kuang-compile` — keeps the shipping profile.
#
# The installed `ono` is held to its size budget as soon as the release tool that measures it is
# built (issue #125). Every CI run builds the shipping profile here, so the measurement is
# required: a binary over `build.ono_stripped_bytes` in docs/contracts/hardening/limits.yaml
# fails the image build, and so does a missing measurement (ADR-0864).
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/build/target,sharing=locked \
    find crates xtask fuzz docs/contracts Cargo.toml Cargo.lock -type f -exec touch {} + && \
    cargo build --release --package ono-cli --locked \
    && install -m 0755 target/release/ono /usr/local/bin/ono \
    && cargo build --release --package ono-kuang-sdk --locked \
    && cargo build --profile release-tool --package xtask --locked \
    && target/release-tool/xtask binary-size --require --binary /usr/local/bin/ono \
    && rustup target add wasm32-wasip2 \
    && cargo build --release --target wasm32-wasip2 --package ono-kuang-sdk --bin kuang-example-plugin --locked \
    && install -m 0644 target/wasm32-wasip2/release/kuang-example-plugin.wasm /usr/local/lib/kuang-example-plugin.wasm \
    && install -m 0755 target/release/kuang-example-plugin /usr/local/bin/kuang-example-plugin \
    && install -m 0755 target/release/kuang-sign /usr/local/bin/kuang-sign \
    && install -m 0755 target/release/kuang-compile /usr/local/bin/kuang-compile \
    && install -m 0755 target/release-tool/xtask /usr/local/bin/ono-release-tool

# v0.6 §63.8 and §63.9 (ADR-0846): the cases that build a disposable Btrfs filesystem or ZFS pool
# on a loop file (Appendix G.3) run in this stage. Each recovery provider validates the userland it
# drives (Appendix G.4) — btrfs-progs 6.16 or 6.17, OpenZFS 2.4.1 — and that userland has to match
# the host's kernel module. Debian bookworm carries neither; Ubuntu 26.04 carries both. Only a case
# declaring `image: filesystems` runs here, and the main image below stays the file's last stage.
#
# The packages are a stage of their own because they need nothing from the builder: on a CI
# runner they are a download of three minutes or more from the Ubuntu archive, and
# `scripts/acceptance.sh` fetches them while the builder compiles rather than after it.
FROM ubuntu:26.04@sha256:513c074113a871b51a8d16ab445c88779d6452d937a164fb5cc479f32668a41d AS filesystems-base
# The install below is not pinned by version, so a cached layer of it keeps one day's archive. The
# ISO week scripts/acceptance.sh passes is part of this layer's cache key, and ages it out weekly
# (issue #139, ADR-0918). Unset, the key is the empty week, as before.
ARG ONO_ARCHIVE_WEEK=
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install --yes --no-install-recommends \
        ca-certificates bash coreutils util-linux mount findutils grep sed gawk procps diffutils \
        btrfs-progs zfsutils-linux \
    && rm -rf /var/lib/apt/lists/*

FROM filesystems-base AS runtime-filesystems
COPY --from=builder /usr/local/bin/ono /usr/local/bin/ono
RUN useradd --create-home --shell /usr/local/bin/ono case
USER case
WORKDIR /home/case
ENV ONO_IN_CONTAINER=1
CMD ["ono"]

FROM debian:bookworm-slim@sha256:88200866dfff7ea7f5cbcb6ec7c8a701889efe6fe859fe64d6990e4b07ea4171 AS runtime

# Fixtures the provider phases need: real processes, real services, real sockets, real users,
# and the ordinary programs a shell must be able to run.
# v0.7 §46.3 asks for tmux, GNU screen and SSH scenarios (ADR-1277): case 557 runs the shell inside
# the two multiplexers and behind an `sshd` the unprivileged case user starts on a loopback port
# with keys it makes itself — the container's network stays disabled. `ncurses-term` carries the
# terminfo entries (`xterm-256color`, `tmux-256color`) a multiplexer and a pager look up.
# The cases that build a real Btrfs filesystem or ZFS pool run in the `runtime-filesystems` stage
# above, whose userland the providers validate (ADR-0846); `zfsutils-linux` is absent here, and
# Debian's `btrfs-progs` is a version the Btrfs provider degrades at.
RUN apt-get update && apt-get install --yes --no-install-recommends \
        ca-certificates bash coreutils procps iproute2 util-linux \
        findutils grep sed gawk diffutils less file psmisc \
        git curl lsof \
        btrfs-progs \
        ncurses-base ncurses-bin \
        tmux screen openssh-client openssh-server ncurses-term \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /usr/local/bin/ono /usr/local/bin/ono
COPY --from=builder /usr/local/bin/kuang-example-plugin /usr/local/bin/kuang-example-plugin
COPY --from=builder /usr/local/lib/kuang-example-plugin.wasm /usr/local/lib/kuang-example-plugin.wasm
# The signing tool the SDK ships, so a case can be a package author (spec §31.36, ADR-0311).
COPY --from=builder /usr/local/bin/kuang-sign /usr/local/bin/kuang-sign
# The compiler the shell does without (ADR-0870): `install plugin` runs it beside `ono`, and the
# example component is compiled once, here, into the system's artifact store — as a distribution
# would — so a case that places the component by hand finds it compiled, and a user's own store
# stays empty until a case writes to it.
COPY --from=builder /usr/local/bin/kuang-compile /usr/local/bin/kuang-compile
RUN kuang-compile --store /usr/lib/ono-sendai/kuang-compiled /usr/local/lib/kuang-example-plugin.wasm
# The release tooling of §47, and the verification script a reader runs. Case 199 makes a release
# out of the binary this image built and checks it the way a reader would — with no network, as
# an unprivileged user, against real bytes (ADR-0530).
COPY --from=builder /usr/local/bin/ono-release-tool /usr/local/bin/ono-release-tool
COPY scripts/verify-release.sh /usr/local/bin/ono-verify-release

# A non-root user, so privilege boundaries are exercised the way real users meet them.
RUN useradd --create-home --shell /usr/local/bin/ono case
COPY docker/acceptance/fixtures /opt/ono-fixtures
# The user documentation a reader copies examples from: case 559 runs every v0.7 example of the
# output guide and of the migration's v0.7 section against this image's `ono` (docs/ACCEPTANCE.md
# §4.13.17, spec §36.5).
COPY docs/guides /opt/ono-docs/guides
COPY docs/MIGRATION.md /opt/ono-docs/MIGRATION.md
COPY crates/ono-kuang-sdk/examples /opt/ono-examples
RUN chown -R case:case /opt/ono-fixtures

USER case
WORKDIR /home/case

ENV ONO_IN_CONTAINER=1
CMD ["ono"]
