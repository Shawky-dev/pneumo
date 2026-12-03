---
protocol: 1
route: floor              # floor | upstairs
tier: worker              # worker | worker-strong  (floor only)
verify: "<narrow command that proves this ticket>"
touches:
  - <path or glob>
# budget: { runs: 5 }     # optional; the pressure plan sets the default
---

# <NN>: <Ticket title>

**What to build:** the end-to-end behaviour this ticket makes work, from the user's perspective, not a layer-by-layer implementation list.

**Blocked by:** <NN, NN> or "None (can start immediately)"

**Status:** needs-triage

- [ ] Acceptance criterion 1
- [ ] Acceptance criterion 2
