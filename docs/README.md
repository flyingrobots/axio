# Documentation

Start with the experiment charter, standalone quickstart, and decision records to understand what Axio implements today and what remains unauthorized. Every page in this tree distinguishes **Implemented capabilities**, **Demonstrated guarantees**, **Outstanding evidence**, and **Authorized deployment**: today only offline evaluation and read-only shadow pilot use are authorized, with **no production enforcement** and **no live publication** authorized.

## Documentation index

Table 1 routes to the living guides, profiles, integration handoffs, and decision records in this repository.

| Page | Job |
| --- | --- |
| [M0 comparison charter](m0/README.md) | Offline fixtures, expected decisions, and the comparison rubric |
| [Standalone quickstart](quickstart.md) | Four offline commands for evaluate, verify, explain, and counterfactual policy diff |
| [Taskalisk shadow integration](integration/taskalisk-shadow.md) | Read-only Taskalisk `gate`/`admit` inventory and M2a shadow adapter mapping |
| [Wesley CLI upstream handoff](integration/wesley-cli-handoff.md) | Six upstream `wesley-cli-rust` parity requirements before retiring handwritten CLI dispatch |
| [GitHub merge profile (`github-merge-v1`)](profiles/github-merge-v1.md) | M2b provider operations, non-atomic TOCTOU disclosures, fail-closed guard, and promotion gate |
| [Post-merge finding feedback loop](workflow/post-merge-findings.md) | Outside-`axio-core` process and remediation ledger for material post-merge review findings |
| [ADR 0001 — M0.3 minimum contract](adr/0001-m0-3-minimum-contract.md) | Proposed M0.3 contract decisions (awaiting owner sign-off) |
| [RFC index](rfc/README.md) | Index of RFCs: founding design and integration proposals |
| [ADR index](adr/README.md) | Index of architecture decision records |
| [Delivery roadmap](../ROADMAP.md) | Staged delivery gates and four-state status separation from foundation through M3 |

_Table 1. Repository documentation index. Use the RFC index for founding designs, the ADR index for consumer decisions, and the roadmap for delivery gates and status separation._

## Status boundaries

When a conflict appears, the ratified founding design in `rfc/founding/` governs. Implementation claims belong only under **Implemented capabilities** until retained empirical evidence moves them to **Demonstrated guarantees**, and no capability enters enforced or published production use without closing **Outstanding evidence** and receiving explicit owner authorization under **Authorized deployment**.
