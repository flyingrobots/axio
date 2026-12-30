---
title: Causal evidence evaluation
summary: Pure Rust causal kernel boundary for finite histories of statements, scoped maxima, typed keys, adapter trust boundaries, approved initial offline limit defaults, and offline ratification controls.
type: explanation
visibility: public
created: 2026-12-30T16:15:00Z
updated: 2026-12-30T18:40:00Z
related: [flyingrobots/axio#134, flyingrobots/axio#135, flyingrobots/axio#136, ../../adr/causal-evidence/boundary.md, ../../README.md]
---

# Causal evidence evaluation

**Accepted (2026-12-30) for `flyingrobots/axio#134` — kernel boundary and initial offline limit defaults ratified.** This RFC defines a pure Rust causal kernel boundary for evaluating finite histories of statements over partial orders without changing existing merge or release decisions. Empirical benchmarking of the approved initial limit defaults remains an implementation gate in `flyingrobots/axio#135` (`A03`), and production enforcement and live publication remain unauthorized. Review this specification alongside the [causal kernel boundary ADR](../../adr/causal-evidence/boundary.md) and the sibling [interactive patch profile proposal](https://github.com/flyingrobots/axio/issues/136).

## Decision

Introduce a pure Rust module for finite histories of statements whose first caller is the [interactive patch profile](https://github.com/flyingrobots/axio/issues/136). Only that profile receives a new public evaluator; keep the kernel internal until a second profile demonstrates which operations actually generalize. Reserve `axio.evidence.causal/1` for the embedded graph format and `axio.evidence.eval/1` for the semantics revision recorded by callers.

A reviewer approves on one laptop and withdraws offline on another. Receiving both events proves neither device saw the other. A later approval referencing both tips provides information a timestamp cannot supply. Axio must explain exactly which statement survives, on whose authority, and which objections remain visible.

The [existing merge evaluator](../../../crates/axio-core/src/eval.rs) remains the authority for its own profile, with no migration of its attempt numbers, observation vocabulary, frozen contracts, CLI defaults, or stored decisions. Keep the [existing release evaluator](../../../crates/axio-core/src/release.rs) and the [M0 comparison charter](../../m0/README.md) frozen corpus unchanged as well.

## Boundary and guarantees

Responsibility splits across four explicit boundaries so no component claims authority over facts it cannot independently observe.

| Component | Owns | Cannot establish alone |
| --- | --- | --- |
| History adapter | Authenticated writer-to-principal mapping, selected tips, closure, basis, projection, source evidence | Policy verdict |
| Axio kernel | Structural validation, reachability, scoped maxima, witness extraction | Completeness of an unseen source history |
| Axio profile | Applicable producers, grants, scopes, conflicts, obligations, aggregation, and receipt | Live target freshness |
| Consumer | Select trusted policy and anchors, verify receipt, display, and recheck before acting | Authority to reinterpret a decision |

_Table 1. Trust and responsibility boundaries across the adapter, kernel, profile, and consumer._

Evaluation is a total deterministic operation on bounded inputs with no network, Git, system clock, mutable registry, or callback into Desk. An untrusted policy embedded by a sender cannot authorize itself. Recipient configuration supplies the trusted policy identity, evaluation instant, admission authorities, and expected subject and snapshot; verification under different anchors is a different question.

## Graph contract

One input contains a set of graphs, where each graph has a unique typed key, a subject reference, an evaluated frontier reference, an admission reference, and a set of records.

| Field | Meaning |
| --- | --- |
| `event_id` | Immutable content identity of the original statement, including its original basis and source identity |
| `producer` | Authenticated principal, distinct from a device or writer |
| `reviewed_basis` | Original observation coordinate, opaque to the kernel |
| `kind`, `payload_ref`, `evidence_ref` | Profile-defined fact and immutable supporting material |
| `parents` | Set of immediate predecessors inside this key's induced order |

_Table 2. Required fields on each projected record inside a causal evidence graph._

Use nonempty canonical strings for references with type and encoding pinned by the caller schema. Bind the original `event_id` to the authenticated source envelope and never recompute it per projection. Projected parents, evaluation time, and selected frontier belong to the input commitment rather than to `event_id`. Within `axio.evidence.causal/1`, policy and graph schema MUST map each admitted source statement to one prescribed typed graph key inside a single evaluation input, so each immutable `event_id` occurs at most once across that input's graph set (avoiding duplicate-ID rejection at Stage 3). When the same underlying source statement is projected across separate evaluation inputs, frontiers, or profiles, each projection binds a distinct typed projection reference (`graph_key`, `frontier_ref`, `admission_ref`) to that same immutable `event_id`.

For a source history `H` at frontier `F` and a key `K`, retain every admitted relevant event in `V(K)`. Define `x < y` exactly when `x` is a strict ancestor of `y` in `H`, and emit `x` as a parent of `y` if and only if `x < y` and no `z` in `V(K)` lies strictly between. An intervening comment or a statement on another key must not sever ancestry. A newly visible branch must not gain invented edges to existing events. Never compare opaque coordinates lexically.

For example, when Alice objects (`e0`), Bob comments (`e1` with parent `e0`), and Alice approves (`e2` with parent `e1`), the projected review graph for Alice contains the direct parent edge `e0 -> e2` even though Bob's intervening comment `e1` has been removed. An offline Alice objection (`e3`) outside that path remains incomparable. Projecting only direct source edges loses `e0 < e2` and falsely leaves `e0` unresolved, while ordering all three Alice events by arrival invents an edge to `e3` and erases the concurrency conflict.

## Admission and validation

Admission runs in five deterministic stages so invalid or incomplete inputs fail before evaluation rather than producing misleading negative decisions.

1. Bound raw bytes before decoding, reject duplicate object members, invalid UTF-8, unsupported versions, unknown fields, and malformed values, and apply the pinned input limits before building indexes. The approved initial offline input limits (ratified `2026-12-30`) are `8 MiB` raw input bytes (UTF-8), `32` JSON nesting levels, `1,024` graphs, `4,096` events total, and `16,384` edges total, rejecting overages without truncation. Separately, the approved initial `16 MiB` canonical output-byte limit (UTF-8) is enforced during serialization after evaluation—not before building indexes, because output size is unknown until evaluation produces a result: if canonical serialization exceeds `16 MiB`, deterministic output overflow refusal takes precedence over emitting the evaluation receipt, while Stage 1–4 admission and validation failures still take precedence because evaluation does not run on rejected inputs. Empirical benchmarking of all six defaults across deep chains, broad antichains, and dense joins remains a required implementation gate in `flyingrobots/axio#135` (`A03`).
2. Check recipient anchors and the complete admission manifest binding the source law, schema, subject, selected tips, scope inventory, coverage status, projection digest, and adapter identity. Require a trusted independently checked adapter result; any omitted recipient-selected tip or `Partial` coverage status blocks complete evaluation of the affected scope and fails admission as a complete evaluation with a typed error rather than yielding a positive decision receipt, and an invalid, mismatched-subject, or substituted manifest is an error.
3. Index typed keys and IDs before traversing, and reject duplicates, repeated parent entries, self references, dangling or cross-key edges, cycles, and redundant transitive edges. An iterative topological walk MUST consume every vertex, reject any parent that is already an ancestor of another parent, and never repair input.
4. Validate profile membership and evidence bindings before computing results. A structurally valid graph can still omit an entire writer lane; only source reconciliation against recipient-selected tips can rule that out, and unknown coverage cannot yield a positive decision.
5. For multiple errors use the stage order above, then stable code, typed key, and ID in unsigned UTF-8 byte order. Never expose parser offsets or input array positions in canonical diagnostics, and emit typed errors rather than negative decision receipts for invalid inputs.

These five stages separate structural graph validity from source-history completeness so callers never mistake a well-formed partial projection for an authorized decision.

## Kernel operations

For distinct vertices `x` and `y`, `concurrent(x, y)` means neither reaches the other, and an event never conflicts with itself. A scoped maximum has no strict descendant in the scope, even if the path leaves and returns to that scope; compute ancestry before filtering producers, and accept pure, versioned profile rules rather than executable policy from the input.

```text
active(S) = {p in S | no q in S satisfies p < q}
candidates(a) = {p | positive(p), active_in_scope(p), eligible(a, p), a < p}
clean(a) = {p in candidates(a) | no r satisfies contests(r, p)}
contested(a) = candidates(a) minus clean(a)
unseen(a) = {p | positive(p), active_in_scope(p), eligible(a, p), concurrent(a, p)}
```

_Listing 1. Core scoped-maxima and adverse-witness set definitions._

Return all relevant witness IDs, including superseders and disqualifying grant references, and preserve the distinction between no candidate, contested candidates, and at least one clean candidate. A concurrent eligible statement is never evidence of observation. The caller chooses whether that conflict blocks, whether an objection persists, and how principals contribute to a quorum; no universal adverse veto, last-writer rule, or global retraction flag belongs in the kernel.

An implementation may build ancestor bitsets in topological order and use reverse traversal for scoped descendants. For `n` vertices and `m` edges this uses `O(n^2)` bits for reachability and `O((n + m) ceil(n / word_size))` word operations for closure. Bound pairwise evidence and diagnostic generation separately, prefer interned witness sets, reject output overflow deterministically, and avoid recursion proportional to hostile graph depth.

## Determinism and verification

Validate sets before normalization, then sort graph keys, IDs, parents, scopes, grants, observation sets, and witness sets by schema-defined tuple order using unsigned UTF-8 bytes per string while preserving ordered sequences. Apply RFC 8785 JCS after set normalization because JCS alone never sorts arrays. Note the explicit ordering split: RFC 8785 JCS sorts JSON object keys by UTF-16 code units, whereas `axio.evidence.causal/1` normalized arrays, sets, and Stage 5 diagnostics intentionally use unsigned UTF-8 byte order. That array-sorting rule intentionally departs from Axio v1 merge/release array ordering (`cmp_utf16` in [normative v1 contracts](../../../contracts/v1/README.md), which differs when comparing supplementary-plane Unicode `U+10000..=U+10FFFF` against `U+E000..=U+FFFF`) and applies strictly to the new causal profile without changing `crates/axio-core/src/eval.rs` or `crates/axio-core/src/release.rs`. Use the existing Axio digest convention with distinct versioned domains for normalized input, policy, snapshot, and receipt payload, never hash an object containing its own digest, and pin algorithm, domain bytes, and golden preimages before freezing the wire schema.

Equivalent permutations yield identical normalized inputs, diagnostics, and receipt bytes under fixed anchors. A later frontier may restore an objection or clear it, so keep both decisions addressable. Replaying a receipt verifies its computation against supplied inputs; producer authentication and current applicability require separate checks.

## Ratification tests

Before any implementation profile relies on the kernel, ratification requires five independent verification families.

- Compare production traversal with an independent bounded path-enumeration oracle, exhausting labeled DAGs through four vertices with declared producer and polarity domains while recording exact coverage and excluded cases.
- Check source restriction through hidden intermediates, different valid topological orders, disconnected components, identical device timestamps, merged diamonds, and every structural refusal in [Admission and validation](#admission-and-validation).
- Test below, equal, and above every limit, and benchmark deep chains, broad antichains, and dense joins; invalid inputs MUST NOT panic or consume unbounded memory.
- Freeze existing merge and release fixture bytes before any change and replay them afterward in the same build, with no dispatch by guessed shape.
- Retain minimized counterexamples, generators, seeds, reviewed revisions, and test logs; random trials provide empirical evidence only.

These ratification checks keep the kernel boundary verifiable independently of any single consumer or storage backend.

## Offline boundary controls

Run these offline commands from the repository root to verify hidden-comment projection, the bounded `0..8` check and witnesses for the `(2+1)` scalar counterexample, Stage 2 omitted writer-lane, subject, and projection-digest refusals, Stage 3-before-Stage-4 deterministic error ordering, synthetic `InputMetrics` limit comparisons, baseline freeze (`eval.rs`, `release.rs`, and `docs/m0/`), documentation hygiene, and all 24 single-key illustrative profile cases across 946 serialization checks (`821` distinct event/parent orderings plus `125` no-op parent-list reversals on single-parent or root cases, asserting `Disposition`).

```sh
cargo test --locked --test causal_kernel_boundary
cargo test --locked --test doc_hygiene
cargo test --locked --test m0_manifest
cargo run --locked -- check --human
```

_Listing 2. Run the offline causal kernel boundary verification suite and frozen baseline checks._

The [synthetic boundary control](../../../experiments/causal-evidence/control.rs) separates Layer 1 kernel primitives from Layer 2, an explicitly non-normative illustrative single-key caller profile (`Review` vs `Challenge` scopes, `dismissal_grants`, and `Disposition`, where objection-free `Challenge` histories evaluate to `Met` and superseded-approval `Review` histories such as `aP aN0` evaluate to `Neutral`). Those illustrative rules exist solely so every case in [the boundary integration tests](../../../tests/causal_kernel_boundary.rs) is verifiable from checked-in repository documentation; they do not ratify `flyingrobots/axio#136` profile semantics, and these in-memory controls do not test wire encoding, RFC 8785 JCS serialization, multi-graph cross-key refusal, aggregate quorum, producer authentication, or a production evaluator.

## Alternatives and rollout

A scalar attempt number cannot represent the `(2+1)` partial order `a < b` with `c` concurrent to both `a` and `b` if concurrency demands equality, because `f(a) = f(c)` and `f(b) = f(c)` force `f(a) = f(b)`, contradicting `f(a) < f(b)`. A Desk-authored verdict summary also hides the independent evidence needed for replay, and embedding Git access in Axio would make the answer depend on a mutable checkout; reject all three alternatives.

Land the kernel behind the new explicit profile, keeping it offline and advisory. Disable that entry point if conformance breaks, retain original evidence and receipts, and mark unsupported versions unavailable without ever falling back to the merge evaluator. A new semantic rule requires a new pinned semantics revision and replay fixtures.
