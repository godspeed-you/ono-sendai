# ADR-1168: JSON writes DEL, C1 and the format characters as escapes

- Status: accepted
- Date: 2026-11-30
- Spec refs: v0.7 §27.1, §27.2, §32.1, §32.2; v0.2 §12.3
- Issues: #229
- Amends: ADR-1150 (its S16 rationale that serialisers need no boundary because "JSON writes ESC
  as \u001b")
- Decided by: agent (autonomous)

## Context

ADR-1150 left the serialisers outside the sanitisation boundary because a serialiser writes the
original value, and JSON escapes ESC. The independent security review (F1-SEC S2) showed that
only covers C0: `printf '[{"n":"a\u009b31mb‮c\u007f"}]' | ono -c 'from json | to json'` wrote
the one-byte CSI U+009B, the right-to-left override U+202E and DEL raw — to a terminal too, where
a terminal honouring C1 reads U+009B as a CSI. `to yaml` already escapes C1 and DEL (`\x9B`,
`\x7F`) but writes U+202E as it is.

## Decision

1. **`to json`, `to json --pretty` and `to jsonl` write DEL, every C1 control (U+007F–U+009F) and
   every format character (the `Cf` table the sanitiser escapes, the line and paragraph
   separators among them) as `\uXXXX` escapes**, a surrogate pair above the Basic Multilingual
   Plane. RFC 8259 §7 lets any character be escaped: the JSON value is the same, so a reader —
   `from json`, `jq`, another program — reads exactly what was written. JSON's structure is ASCII,
   so every such character is inside a string and an escape is valid there.
2. **It holds for every sink.** The serialiser cannot know where its bytes go and does not ask
   (§27): a pipe, a file and a terminal receive the same bytes.
3. **The table is one table.** `ono_value::is_format_character` is the `Cf` table; the
   sanitiser of `ono-render` reads it instead of keeping its own copy.
4. **YAML is left as its serialiser writes it.** YAML's escapes exist only in double-quoted
   scalars, and the emitter chooses the scalar style; C1 and DEL are already escaped. A bidi or
   invisible format character in a YAML document stays the accepted residual it was, and
   `docs/STATE.md` records it.

## Consequences

- Proof: `crates/ono-cli/tests/presentation_security.rs::should_write_json_that_carries_no_raw_c1_del_or_format_character`
  (each serialiser, a hostile key and value, read back to the same value).
- The serializer contract tests are unchanged: none of them wrote these characters raw on purpose.

## Alternatives considered

- **Sanitise only at a terminal.** Serialisation would then depend on the sink, which §27 forbids.
- **Record the residual as an accepted risk.** The fix costs one pass over text that is ASCII in
  the common case, and the escape is the same value.
