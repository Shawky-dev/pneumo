---
protocol: 1
feature: <feature-slug>
mode: normal              # normal | yolo
pressure: normal          # low | normal | high | max
verification: "<command that proves the whole feature works>"
verdict: pending          # pending | accepted | rework
---

## Problem Statement

The problem that the user is facing, from the user's perspective.

## Solution

The solution to the problem, from the user's perspective.

## User Stories

1. As an <actor>, I want a <feature>, so that <benefit>

## Implementation Decisions

- The modules that will be built/modified, and their interfaces
- Architectural decisions, schema changes, API contracts

No file paths or code snippets, except a prototype snippet that encodes a decision more precisely than prose.

## Invariants

The load-bearing constraints every ticket inherits. Breaking one is a Tier 2 escalation. Point at an ADR where one exists.

- <"Auth stays in middleware.">
- <"No new dependencies.">
- <See ADR-0003.>

## Free choices

Decided by workers on the spot.

- Naming, internal structure, helper selection.
- <anything else this feature leaves open>

## Testing Decisions

- What makes a good test here (external behaviour, not implementation details)
- The seams: which modules are tested, at the highest seam possible
- Prior art in the codebase

## Out of Scope

<What this feature deliberately leaves out.>

## Further Notes

<Anything else.>

## Amendments

Append-only. `### A<n> — <date>`: the decision, and the tickets it changed or added.
