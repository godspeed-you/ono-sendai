# ADR-1245: Every rendered instant is read in a zone, by one formatter

- Status: accepted
- Date: 2026-12-01
- Spec refs: spec §13.4; v0.5 §25.2, §25.3, §39.2; v0.7 §14.7, §48.1
- Issues: #235 (routed leftover of the review remediation of #230, #236 and #237)
- Decided by: agent (autonomous)
- Builds on: ADR-1127 part f ("timestamp formatting", two formatters), ADR-1239, ADR-1243 (which
  left the row open)

## Context

ADR-1127's inventory found two timestamp formatters: `ono_render::Renderer::timestamp`, which reads
an instant in a `jiff` time zone, and `ono-temporal-render`, which shifted every instant by one UTC
offset the sink computed once, at "now" (`sink.rs::temporal_options`). A fixed offset is a zone
only until the zone changes its offset: a temporal window, a timeline or a causal explanation
across a daylight saving change printed one of its ends an hour wrong, and a window viewed in
winter printed summer events in winter time. ADR-1243 left the row open.

## Decision

1. `ono_render::wall_clock(instant, &zone, Clock)` is the one formatter of a rendered instant.
   `Clock` names the forms the renderers print: `Minute` (`12:17`), `Second` (`12:17:51`),
   `Milli` (`12:17:51.203`, cut), `DayMinute` (`Aug 31 12:17`), `Date` (`2026-08-31`),
   `DateSecond` (`2026-08-31 12:17:00`) and `Full` (`2026-08-31 12:17:00 +02:00`). Each instant
   is read in the offset the zone has *at that instant*.
2. `Renderer::timestamp` (spec §13.4's relative forms) and `ono-temporal-render`'s clocks both go
   through it. `ono_temporal_render::RenderOptions` carries `zone: jiff::tz::TimeZone` (default
   UTC) in place of `utc_offset`; the sink hands it the system zone, as `Renderer::new` uses.
3. An instant outside what `jiff` can hold — none that a `Value::Timestamp` carries — is printed
   as its nanoseconds rather than as a plausible wrong clock (spec §35.3's "never fabricated").

## Consequences

- A window, timeline or explanation across a daylight saving change reads each end in its own
  offset. Proof: `crates/ono-temporal-render/tests/presentation.rs::should_read_each_end_of_a_window_in_the_offset_it_falls_in_across_a_daylight_saving_change`
  (a POSIX zone whose summer time starts inside the window, so it needs no time zone database),
  and the doc example of `wall_clock`.
- ADR-1127 part f's "timestamp formatting" row: **one**. The STATE entry staged by #234/#235 is
  removed.
- `ono-temporal-render` depends on `jiff`, already a workspace dependency of `ono-render`.

## Alternatives considered

- **Compute the offset per instant in the sink.** Rejected: the renderer would still do offset
  arithmetic of its own — the second formatter stays, only fed better.
- **Keep the arithmetic and pass a list of transitions.** Rejected: that is a time zone, written
  again.
