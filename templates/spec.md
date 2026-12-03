---
protocol: 1
feature: <feature>
spec: 01-<slug>
status: drafting        # drafting | ready | accepted | rework. Only the human sets ready.
mode: normal            # normal | yolo
route: floor            # floor | upstairs
pressure: normal        # optional: low | normal | high | max. Omit to inherit.
verification: "<command that proves the whole spec works>"
amendments: 0
approved_amendments: 0  # only the human changes this
items:
  - id: 1
    title: <short title>
    files: [<path>, <path>]
    route: worker       # worker | worker-strong
    verify: "<narrow command for this item only>"
    # budget: { runs: 5 }   # optional; defaults come from the pressure plan
  - id: 2
    title: <short title>
    files: [<path>]
    route: worker
    verify: "<command>"
---

# <Spec title>

## Goal

<One paragraph.>

## Invariants

Spec-specific only; the brief's invariants apply too.

- <"`fn parse(&str) -> Result<Ast, ParseError>` signature is fixed.">

## Free choices

Workers decide these without asking.

- Naming, internal structure, helper selection.
- <anything else>

## Work items

### 1. <title>

<The contract: what exists when this is done, and the interfaces it must meet. Not the steps.>

### 2. <title>

<...>

## Risky

Files the planner will read diffs of during review. Not machine-read.

- <path>

## Amendments

Append-only. Each one: `### A<n> — <date>`, the decision, and which items it affects.
