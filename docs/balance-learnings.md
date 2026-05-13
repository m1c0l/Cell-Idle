# Balance & Development Learnings

Notes from iterating on childhood stage balance — the nonlinearities, testing gaps, and emergent dynamics that were hard to reason about upfront.

## 1. T cells were completely useless (the 8-hour doubling bug)

**What happened:** T cells activated correctly via DC/antigen/lymph node pipeline, but with a doubling time of 28800s (8 game-hours), clonal expansion was invisible. An infection lasting ~2 hours produced CD4/CD8 counts of ~1.14 — essentially decorative.

**Why tests missed it:** Every T cell unit test injected unrealistic counts (100-1000 cells) to verify mechanics in isolation. The functional test `childhood_pathogen_clearable` won via brute-force innate (3x surge, fever, high inflammation) — T cells happened to exist but contributed nothing. No test validated that T cells could grow to useful counts organically during a real infection timeline.

**Fix:** Initial activation count 1→10, doubling time 28800→1800s (30 min). Added `t_cells_activate_and_grow_during_infection` functional test that validates organic growth.

**Lesson:** Integration tests that *happen to pass* while a subsystem does nothing are worse than no test — they create false confidence. Test the subsystem's actual contribution, not just that the system as a whole works.

## 2. Neutrophil accumulation is irreversible

**The nonlinearity:** Neutrophils arrive at the infection site and stay for 24 game-hours (lifespan). There's no mechanic to withdraw them. Once 1000+ neutrophils accumulate at site, they deal ~0.5/hr passive tissue damage (after efferocytosis). This is the dominant damage source in most infections.

**Why it's hard to reason about:** The accumulation is an integral, not a rate. Even after sign flip (kill rate > growth rate), neutrophils keep arriving from the circulating pool for hours. The player sees "I'm winning!" but tissue keeps dropping because of the neutrophil stockpile already at site.

**Implication for balance:** Starting pathogen population directly controls how many neutrophils are needed, which controls tissue damage. The relationship is nonlinear — 500 initial pop doesn't just need 2x the neutrophils of 250, it needs them *earlier*, meaning they accumulate for longer.

## 3. CD8 tissue damage dominates in the pure-adaptive strategy

**Surprise finding:** When a player goes 100% DC (zero neutrophils), you'd expect tissue damage to be minimal. But CD8 kills cause 0.0002 tissue damage per kill. In a run without fever, the pathogen grew to 1526 before T cells caught up, requiring 3121 total CD8 kills = 0.624 tissue damage. That's 96% of all damage in the run.

**The fever paradox:** Fever costs 0.00003/s in tissue damage, which seems bad. But fever also cuts pathogen growth to 0.7x and boosts macrophage kills by 1.5x. In the pure-adaptive strategy, this means sign flip comes at 3528s vs 7942s, the pathogen peaks at 561 vs 1526, and total kills needed drop from 3121 to 1067. The fever cost (0.137 tissue) is far less than the CD8 damage saved (0.411 tissue).

**Lesson:** In a system with multiplicative effects on exponential growth, small rate changes early compound enormously. The 0.7x pathogen multiplier from fever doesn't just reduce growth by 30% — it shifts the sign-flip crossover point by thousands of seconds, which changes total pathogen exposure by 3x.

## 4. Inflammation is a dead lever in the pure-adaptive strategy

With 100% DC allocation, there are zero circulating neutrophils to transit to the site. Inflammation's transit multiplier (1x/3x/8x) acts on nothing. Its only effect is direct tissue damage (0.001-0.003/hr), which is negligible over a 2-3 hour infection (~0.003-0.009 tissue total). The player has a control that does essentially nothing.

This is fine as emergent gameplay — discovering that a lever is contextually irrelevant is interesting. But it means the pure-adaptive strategy has fewer meaningful decisions than the mixed strategy.

## 5. Starting population is the hardest parameter to tune

**Failed attempts at higher starting pops:**
- strep at 1000 (original proposal): tissue failure in every strategy tested
- strep at 750: still tissue failure
- strep at 500 + 25min doubling: clearable but barely — skin-of-teeth tissue survival

The problem is that starting population affects multiple systems simultaneously:
1. Immediate growth rate (exponential, so higher base = much faster absolute growth)
2. Neutrophils needed to contain = tissue damage rate
3. Antigen generation rate for DC pipeline (helps T cells activate faster, via ln(pop))
4. Time pressure before tissue death

Effects 1-2 are bad (harder), effect 3 is good (faster adaptive ramp), and they don't scale linearly with each other. A 2x increase in starting pop might need 3x the neutrophils (because you need them earlier) which causes 4x the tissue damage (because they accumulate for longer).

**Final numbers:** strep 150, haemophilus 400 (down from original 500/1000). These are low enough that macrophages + modest innate can hold while T cells ramp, but high enough that ignoring adaptive immunity leads to tissue erosion.

## 6. Test strategies that "work" can mask fundamental balance issues

The functional test `childhood_pathogen_clearable_with_adaptive_immunity` passed with aggressive innate (3x surge, fever, high inflammation) + 25% DC. But this strategy won *despite* T cells, not *because of* them. The test proved "an infection can be cleared" but not "adaptive immunity contributes meaningfully."

After the T cell rebalance, this test needed multiple strategy rewrites:
1. First try (aggressive innate): tissue failure — stronger T cells didn't help because the aggressive innate strategy already killed tissue
2. Second try (moderate innate + DC): tissue failure — still too many neutrophils
3. Third try (gentle hold + DC phases): passed — required genuinely using T cells as part of the strategy

Each failure revealed that the previous "passing" strategy was papering over a broken subsystem.

## 7. The action log gap

DC fraction changes weren't being logged in action_changes, even though surge, fever, and inflammation were. This made it impossible to analyze player DC allocation decisions from log files. Easy to miss when adding a new control — the logging code had explicit checks for each action type rather than a generic "diff all fields" approach.

## 8. Exponential crossover timing

The sign flip (when kill rate exceeds growth rate) is the single most important moment in an infection. Everything before it is losing; everything after is winning. But the *damage* done before sign flip determines whether you survive to benefit from winning.

In the pure-adaptive strategy, sign flip timing depends on CD8 count reaching a threshold. With exponential growth (doubling every 30 min), the difference between "sign flip at 3500s" and "sign flip at 8000s" isn't 2.3x more time — it's the difference between the pathogen peaking at 561 vs 1526, because the pathogen is *also* growing exponentially in the gap.

Two exponentials racing each other create sharp phase transitions: small parameter changes (fever on/off, 10% more DC allocation) can shift the outcome from comfortable clear to tissue failure.
