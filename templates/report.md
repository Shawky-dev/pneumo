---
protocol: 1
feature: <feature>
spec: 01-<slug>
round: 1
status: dispatched      # dispatched | implementing | escalated | integrating | reported
items:
  - id: 1
    status: pending     # pending | running | done | failed | blocked
    commit: null
  - id: 2
    status: pending
    commit: null
---

# Report: <spec title>

## Built

- **1** — <one line>
- **2** — <one line>

## Deviations

- <What differs from the spec, and why. "None" if none.>

## Invariant attestation

Every invariant from the brief and the spec, one line each.

- <invariant> — upheld | violated: <one line>

## Verification

`<verification command>` — <N passed, M failed>

<Failures only, trimmed.>

## Clarifications

Every inbox answer from the human, verbatim.

- **<inbox id>** Q: <question> — A: <answer>

## Tier 0 log

- <item> — <one line>

## Open questions and gaps

- <...>
