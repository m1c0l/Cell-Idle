# Cell Idle — Issue Tracker

Issues from adversarial mechanics review. Status: OPEN, FIXED, DEFERRED, WONTFIX.

MVP scope: neonatal stage, bacteria only, innate immunity only (no adaptive, no lymph node, no memory/prestige). Issues tagged `mvp` block the first playable build.

---

## BROKEN

| # | Issue | MVP? | Status |
|---|---|---|---|
| 1 | Lymph node matchmaking math produces 83-day activation (should be 5-7 days). DC quality scaling function undefined. | no | OPEN |
| 2 | Affinity maturation 3^8 = 6,561x (real biology: 10-100x). Steamrolls re-encounters. | no | OPEN |
| 3 | Immune collateral damage negligible (~0.08%/hr) vs pathogen damage (~23%/hr). Core tension doesn't exist. | **mvp** | FIXED |
| 4 | Single pathogen variable P can't model viruses (need free-virus + infected-cell). | no | OPEN |
| 5 | Memory carryover contradicts: table says "Zero" at each stage start, prose says "carried from childhood." | no | OPEN |
| 6 | No NK cells = zero innate antiviral defense, every viral infection uncontestable for 5-7 days. | no | OPEN |

## UNCLEAR

| # | Issue | MVP? | Status |
|---|---|---|---|
| 7 | DC quality multiplier scaling function undefined. | no | OPEN |
| 8 | Time compression ratio (game-time to wall-clock) unspecified. | **mvp** | FIXED |
| 9 | Cell arrival rate at infection site unspecified. Base rate for inflammation multiplier unknown. | **mvp** | FIXED |
| 10 | Cytokine storm feedback loop described but not specified (threshold 0.8 of what?). | no | OPEN |
| 11 | Autoimmune risk in childhood: 0.05 per what? Vulnerability effect undefined. | no | OPEN |
| 12 | Multi-site / simultaneous infections: single P, no concurrency model. | no | OPEN |
| 13 | Bone marrow reserve regeneration rate missing from config. | **mvp** | FIXED |

## TENSION

| # | Issue | MVP? | Status |
|---|---|---|---|
| 14 | Fever tissue cost dominates immune collateral. Allocation decisions don't affect tissue integrity. | **mvp** | FIXED |
| 15 | Helper T cells described as "global multiplier" but absent from kill-rate ODE. | no | OPEN |
| 16 | Life stage prestige wipes memory, creating perverse incentive to stay in childhood. | no | OPEN |
| 17 | Vaccination unlocks in adulthood but most valuable/accurate in childhood. | no | OPEN |

## MISSING

| # | Issue | MVP? | Status |
|---|---|---|---|
| 18 | Macrophage stats absent from config (kill rate, lifespan, cost, antigen gen rate). | no | FIXED |
| 19 | No infection encounter generation system (frequency, selection, rest periods). | **mvp** | FIXED |
| 20 | NK cells absent from cell roster. | no | OPEN |
| 21 | No circulating cell pool or transit model. Cells appear at infection site by magic. | **mvp** | FIXED |
| 22 | Healing rate absent from config. Tissue integrity can only go down. | **mvp** | FIXED |
| 23 | CD4/CD8 differentiation ratio unspecified. | no | OPEN |
| 24 | Contraction trigger undefined. When is infection "cleared"? What P threshold? | no | OPEN |
| 25 | Antigenic drift mechanic has no numbers. | no | OPEN |
| 26 | Prestige currency undefined. | no | OPEN |
| 27 | "No memory" challenge mode redundant with elderly stage. | no | OPEN |
| 28 | Cell type slider visibility before unlock unclear. | no | OPEN |
