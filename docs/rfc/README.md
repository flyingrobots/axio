---
title: Axio RFCs
summary: Design proposals and the ratified founding design for Axio.
type: reference
visibility: public
created: 2026-12-11T23:00:00-08:00
---

# Axio RFCs

RFCs describe proposed or accepted behavior and how it would be built and verified. The [documentation spine](../README.md) links here from the rest of the tree.

| RFC | Path | Status | Scope |
| --- | --- | --- | --- |
| Founding design, revision 0.2 (Ratified Ridition™) | [founding/Ratified Ridition™.md](<founding/Ratified Ridition™.md>) | Accepted — founding design; implementation decisions remain open | HEXAGON, acceptance semantics, milestones, kill criteria |
| Founding design, revision 0.2 (pre-ratification text) | [founding/Axio.md](founding/Axio.md) | Superseded for status by the ratified edition | Historical proposal copy |
| II. Axio × Taskalisk | [axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md](axio-x-taskalisk/Axio-x-Taskalisk-RFC-II.md) | Accepted — architecture and staged adoption only | Integration behind HEXAGON; no production admission change |
| III. Portable distribution eligibility | [RFC III](portable-distribution/eligibility.md) | Proposed | Offline mapping to release v1, independent replay and read-only comparison |
| Causal evidence evaluation | [Causal evidence evaluation](causal-evidence/README.md) | Accepted (2026-12-30) — kernel boundary only; profile and benchmarks remain open | Pure Rust causal kernel boundary, scoped maxima, typed keys, adapter trust boundary and offline controls |
| Interactive patch acceptance profile (`axio.patch.eval/1`) | [Interactive patch acceptance profile](causal-evidence/patch-acceptance.md) | Accepted (2026-12-30) — offline profile specification; wire schemas and evaluators remain downstream | Six mandatory patch obligations, three-polarity disposition table, grant authority, normative aggregation ladders, receipt semantics and Gate G3 reconciliation |

_Table 1. The ratified founding design governs; RFC II applies it to Taskalisk without replacing it._

New RFCs go in a topic folder under this directory. Keep design decisions and implementation detail distinct so reviewers can agree on behavior before mechanism.
