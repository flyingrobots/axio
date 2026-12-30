---
title: Axio ADRs
summary: Architecture decision records that bind consumers and staged adoption.
type: reference
visibility: public
created: 2026-12-11T23:00:00-08:00
---

# Axio ADRs

Architecture decision records capture accepted choices that bind later work. They do not replace the [founding design](<../rfc/founding/Ratified Ridition™.md>) or invent a second constitution.

| ADR | Path | Status | Scope |
| --- | --- | --- | --- |
| 0001 — M0.3 minimum contract decisions | [0001-m0-3-minimum-contract.md](0001-m0-3-minimum-contract.md) | Proposed — awaiting owner sign-off | Eleven M0.3 minimum-contract decisions grounded in M0.2 evidence |
| Consume Axio eligibility through replaceable adapters | [axio-x-taskalisk/Axio-x-Taskalisk-ADR.md](axio-x-taskalisk/Axio-x-Taskalisk-ADR.md) | Accepted — architecture and staged adoption only | Taskalisk as consumer; shadow-first; number assigned at publication |
| Evaluate portable distributions offline | [Distribution eligibility](portable-distribution/eligibility.md) | Proposed | RFC III and AX01–AX06, with separate promotion and publication decisions |
| Reconstruct thread state at admission | [Historical protocol](historical-reconstruction.md) | Proposed | Independent policy authority, attempt boundaries and offline controls |
| Ratify the causal kernel boundary | [Causal kernel boundary](causal-evidence/boundary.md) | Accepted (2026-12-30) — kernel boundary and initial offline defaults | Internal causal kernel scope, adapter trust boundary, approved initial offline limit defaults (pending benchmark in #135) and baseline freeze for #134 |
| Ratify the interactive patch profile and disposition table | [Interactive patch profile](causal-evidence/patch-profile.md) | Accepted (2026-12-30) — offline profile semantics and disposition table | Six mandatory obligations, three-polarity disposition table, grant isolation, four-step aggregation ladders, Gate G3 reconciliation and baseline freeze for #136 |

_Table 1. Consumer decisions live here; contract semantics stay in Axio RFCs._

Assign the next available ADR number when a record is published into a numbered series. Until then, the folder name and title identify the decision. Cross-link the governing RFC and the [roadmap](../../ROADMAP.md).
