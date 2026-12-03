---
protocol: 1
feature: <feature>
---

# <Feature title>

## Goal

<One paragraph. What changes for the user of this code, and why now.>

## Today

<What the code does in this area right now. The relevant modules, data flow and seams, from scout's findings. Facts only.>

## Decision

<The architecture chosen, in a few paragraphs. Name the seams and the interfaces that are fixed.>

### Rejected

- **<Alternative>** — <why not>.

## Invariants

Feature-wide. Every spec in this feature inherits these. Breaking one is a Tier 2 escalation.

- <"Auth stays in middleware.">
- <"No new dependencies.">

## Specs

1. `01-<slug>` — <one line> (route: floor | upstairs)
