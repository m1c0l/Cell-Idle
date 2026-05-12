# Cell Idle — Testing Plan

## Overview

Three tiers of testing:

1. **Unit tests** — individual functions and components behave correctly in isolation
2. **Functional tests** — multi-component scenarios produce biologically and mechanically correct outcomes
3. **LLM evaluation** — game outputs, pacing, educational content, and balance assessed by LLM-as-judge

Tests 1 and 2 run in CI with `cargo test`. Test 3 runs as a separate harness that captures game logs, sends them to an LLM, and asserts on structured evaluations.

---

## 1. Unit Tests

Standard Rust `#[test]` functions. These are fast, deterministic, and run on every commit.

### 1A. ODE / Simulation Core

The simulation engine is pure math with no I/O. Every function is independently testable.

**Pathogen growth (exponential model)**

```rust
#[test]
fn pathogen_doubles_at_correct_rate() {
    // GBS doubling time: 20 min = 1200 game-seconds
    let mut pop = 100.0;
    let rate = f64::ln(2.0) / 1200.0;
    let dt = 1200.0; // one doubling period
    pop = step_pathogen(pop, rate, 0.0, dt); // zero kill rate
    assert!((pop - 200.0).abs() < 1.0);
}

#[test]
fn pathogen_decays_when_kill_exceeds_growth() {
    let pop = 1e6;
    let growth_rate = 0.001;
    let kill_rate = 0.002; // 2x growth
    let new_pop = step_pathogen(pop, growth_rate, kill_rate, 100.0);
    assert!(new_pop < pop);
}

#[test]
fn pathogen_cannot_go_negative() {
    let pop = 5.0;
    let kill_rate = 1.0; // massive overkill
    let new_pop = step_pathogen(pop, 0.0, kill_rate, 1000.0);
    assert!(new_pop >= 0.0);
    assert!(new_pop < 1.0); // effectively cleared
}
```

**Neutrophil dynamics**

```rust
#[test]
fn neutrophils_die_after_lifespan() {
    // Neutrophils spawned at t=0 should be gone by t=lifespan
    let state = spawn_neutrophils(1000, time: 0);
    let state = tick_neutrophils(state, elapsed: NEUTROPHIL_LIFESPAN + 1.0);
    assert_eq!(state.active_neutrophils(), 0);
}

#[test]
fn neutrophil_production_respects_bone_marrow_allocation() {
    let config = BoneMarrow { total_output: 10.0 };
    let allocation = Allocation { neutrophil_fraction: 0.5 };
    let produced = config.produce(allocation, dt: 1.0);
    assert!((produced.neutrophils - 5.0).abs() < 0.01);
}

#[test]
fn bone_marrow_reserve_depletes_in_neonatal() {
    let mut state = new_neonatal_state();
    // Max surge for 8 hours should exhaust reserves
    for _ in 0..(8 * 3600) {
        state = tick(state, dt: 1.0, max_surge: true);
    }
    assert!(state.bone_marrow_reserve < state.bone_marrow_reserve_max * 0.1);
}
```

**Clonal expansion**

```rust
#[test]
fn clonal_expansion_reaches_expected_magnitude() {
    // 1 activated T cell, doubling every 8hr (28800s), for 5 days (432000s)
    // Expected: 2^(432000/28800) = 2^15 = 32768
    let count = simulate_clonal_expansion(
        initial: 1,
        doubling_time: 28800.0,
        duration: 432000.0,
    );
    assert!(count > 30_000 && count < 35_000);
}

#[test]
fn clonal_expansion_does_not_start_before_activation() {
    let state = GameState::new();
    // No antigen presented, no activation
    let state = tick_many(state, duration: 100_000.0);
    assert_eq!(state.effector_t_cells(), 0);
}
```

**Antibody production**

```rust
#[test]
fn plasma_cell_antibody_rate() {
    // Each plasma cell: ~2000 Ab/sec
    let plasma_cells = 1000;
    let ab_produced = antibody_production(plasma_cells, dt: 1.0);
    assert!((ab_produced - 2_000_000.0).abs() < 1000.0);
}

#[test]
fn antibody_decay_without_production() {
    let state = GameState { antibodies: 1e9, plasma_cells: 0, .. };
    let state = tick(state, dt: 86400.0); // 1 day
    assert!(state.antibodies < 1e9); // natural decay
}
```

**Affinity maturation**

```rust
#[test]
fn affinity_increases_each_germinal_center_cycle() {
    let mut gc = GerminalCenter::new();
    let initial = gc.affinity();
    gc.advance_cycle();
    assert!(gc.affinity() > initial);
}

#[test]
fn affinity_caps_at_max() {
    let mut gc = GerminalCenter::new();
    for _ in 0..100 { gc.advance_cycle(); }
    assert!(gc.affinity() <= MAX_AFFINITY);
}
```

**Tissue integrity**

```rust
#[test]
fn tissue_damage_from_pathogen_scales_with_population() {
    let dmg_low = pathogen_tissue_damage(pathogen_pop: 1e3, dt: 1.0);
    let dmg_high = pathogen_tissue_damage(pathogen_pop: 1e6, dt: 1.0);
    assert!(dmg_high > dmg_low);
}

#[test]
fn tissue_damage_from_neutrophils_scales_with_kills() {
    let dmg = neutrophil_tissue_damage(kills: 500, dt: 1.0);
    assert!(dmg > 0.0);
}

#[test]
fn tissue_heals_when_no_damage_source() {
    let mut state = GameState { tissue_integrity: 0.7, .. };
    // No pathogen, no active immune cells causing damage
    state = tick(state, dt: 3600.0);
    assert!(state.tissue_integrity > 0.7);
}

#[test]
fn tissue_integrity_clamps_to_0_1() {
    let mut state = GameState { tissue_integrity: 0.01, .. };
    state.apply_damage(0.5); // massive damage
    assert!(state.tissue_integrity >= 0.0);
}
```

### 1B. Lymph Node Mechanics

```rust
#[test]
fn lymph_node_matchmaking_probability() {
    // With 500 cells/hr throughput and 1e-6 match probability:
    // Expected activations per hour = 500 * 1e-6 = 0.0005
    // Over 10,000 hours, expect ~5 activations
    let mut activations = 0;
    let ln = LymphNode::default();
    for _ in 0..10_000 {
        if ln.attempt_match(throughput: 500, prob: 1e-6) {
            activations += 1;
        }
    }
    assert!(activations >= 1 && activations <= 15); // statistical bounds
}

#[test]
fn dendritic_cells_increase_match_probability() {
    let prob_low = match_probability(dc_count: 10, base_prob: 1e-6);
    let prob_high = match_probability(dc_count: 100, base_prob: 1e-6);
    assert!(prob_high > prob_low);
}

#[test]
fn lymph_node_swells_during_active_infection() {
    let mut ln = LymphNode::default();
    ln.receive_antigen(amount: 1000.0);
    assert!(ln.throughput() > LymphNode::default().throughput());
}
```

### 1C. Maternal Antibodies (Neonatal)

```rust
#[test]
fn maternal_antibodies_decay_with_halflife() {
    let initial = 1e10;
    let halflife = 21.0 * 86400.0; // 21 days in seconds
    let remaining = decay_maternal_ab(initial, elapsed: halflife);
    assert!((remaining - 5e9).abs() / 5e9 < 0.01); // within 1%
}

#[test]
fn maternal_antibodies_boost_opsonization() {
    let kill_rate_without = neutrophil_kill_rate(opsonized: false);
    let kill_rate_with = neutrophil_kill_rate(opsonized: true);
    assert!((kill_rate_with / kill_rate_without - 5.0).abs() < 0.5);
}

#[test]
fn no_maternal_antibodies_when_mother_negative() {
    let state = new_neonatal_state(maternal_gbs_positive: false);
    assert_eq!(state.maternal_antibodies, 0.0);
}
```

### 1D. Fever / Abilities

```rust
#[test]
fn fever_multiplies_immune_activity() {
    let kill_normal = total_kill_rate(&state, fever: false);
    let kill_fever = total_kill_rate(&state, fever: true);
    assert!((kill_fever / kill_normal - 1.5).abs() < 0.1);
}

#[test]
fn fever_slows_pathogen_replication() {
    let growth_normal = pathogen_growth_rate(&config, fever: false);
    let growth_fever = pathogen_growth_rate(&config, fever: true);
    assert!(growth_fever < growth_normal);
}

#[test]
fn fever_causes_tissue_damage() {
    let dmg = fever_tissue_damage(dt: 3600.0); // 1 hour
    assert!(dmg > 0.0);
}
```

### 1E. Game State Serialization

```rust
#[test]
fn state_roundtrips_through_serde() {
    let state = GameState::new_neonatal();
    let json = serde_json::to_string(&state).unwrap();
    let restored: GameState = serde_json::from_str(&json).unwrap();
    assert_eq!(state, restored);
}

#[test]
fn config_loads_from_yaml() {
    let config: GameConfig = load_config("config/game_data.yaml").unwrap();
    assert!(config.pathogens.contains_key("gbs"));
    assert!(config.cells.contains_key("neutrophil"));
}
```

### 1F. Bone Marrow Allocation

```rust
#[test]
fn allocation_fractions_sum_to_one() {
    let alloc = Allocation::new(neutrophil: 0.6, dc: 0.2, t_pre: 0.1, b_pre: 0.1);
    assert!((alloc.total() - 1.0).abs() < 1e-9);
}

#[test]
fn allocation_rejects_over_budget() {
    let result = Allocation::new(neutrophil: 0.8, dc: 0.5, t_pre: 0.1, b_pre: 0.1);
    assert!(result.is_err()); // sums to 1.5
}

#[test]
fn zero_allocation_produces_no_cells() {
    let alloc = Allocation::new(neutrophil: 0.0, dc: 1.0, t_pre: 0.0, b_pre: 0.0);
    let produced = BoneMarrow::default().produce(alloc, dt: 1.0);
    assert_eq!(produced.neutrophils, 0.0);
    assert!(produced.dendritic_cells > 0.0);
}
```

---

## 2. Functional Tests

These run full infection scenarios through the engine and assert on outcomes. Slower than unit tests but still deterministic (seed the RNG).

### 2A. Infection Outcome Tests

These validate that the game produces biologically plausible outcomes for known scenarios.

```rust
#[test]
fn neonatal_gbs_with_maternal_ab_clears() {
    // Scenario A from design doc: maternal Ab present, should clear in ~10hr
    let config = load_test_config("gbs");
    let mut state = GameState::new_neonatal(maternal_ab: true, seed: 42);
    state.allocation = default_neonatal_allocation();

    let result = run_infection_to_completion(state, config, max_time: 86400.0);

    assert!(result.outcome == Outcome::Cleared);
    assert!(result.time_to_clear < 15.0 * 3600.0); // under 15 hours
    assert!(result.tissue_integrity > 0.80); // mild damage
}

#[test]
fn neonatal_gbs_without_maternal_ab_is_harder() {
    let config = load_test_config("gbs");
    let state_with = GameState::new_neonatal(maternal_ab: true, seed: 42);
    let state_without = GameState::new_neonatal(maternal_ab: false, seed: 42);

    let result_with = run_infection(state_with, config, default_actions());
    let result_without = run_infection(state_without, config, default_actions());

    // Without maternal Ab: either loses or wins with much lower tissue integrity
    if result_without.outcome == Outcome::Cleared {
        assert!(result_without.tissue_integrity < result_with.tissue_integrity);
        assert!(result_without.time_to_clear > result_with.time_to_clear);
    }
}

#[test]
fn overwhelming_pathogen_kills_host() {
    // No immune allocation at all — pathogen should overwhelm
    let config = load_test_config("gbs");
    let mut state = GameState::new_neonatal(maternal_ab: false, seed: 42);
    state.allocation = Allocation::zero(); // produce nothing

    let result = run_infection_to_completion(state, config, max_time: 86400.0);

    assert!(result.outcome == Outcome::Overwhelmed);
}

#[test]
fn cytokine_storm_kills_host_while_winning() {
    // Max fever + max inflammation from the start — should cause tissue failure
    // even as pathogen is being cleared
    let config = load_test_config("gbs");
    let mut state = GameState::new_neonatal(maternal_ab: true, seed: 42);
    let actions = constant_actions(fever: true, inflammation: Inflammation::Max);

    let result = run_infection_to_completion(state, config, max_time: 86400.0);

    assert!(result.outcome == Outcome::TissueFailure);
    // Pathogen should be decreasing at time of death
    assert!(result.pathogen_trend_at_death == Trend::Decreasing);
}
```

### 2B. Inflection Point Tests

The "sign flip" — when kill rate exceeds pathogen growth — is the central game moment. Test that it occurs at the right time under different conditions.

```rust
#[test]
fn sign_flip_occurs_within_expected_window() {
    let config = load_test_config("gbs");
    let state = GameState::new_neonatal(maternal_ab: true, seed: 42);

    let history = run_infection_with_history(state, config, default_actions());
    let flip_time = history.first_sign_flip_time();

    // With maternal Ab, should flip within 2-6 hours
    assert!(flip_time.is_some());
    let t = flip_time.unwrap();
    assert!(t > 1.5 * 3600.0 && t < 8.0 * 3600.0);
}

#[test]
fn sign_flip_later_without_maternal_ab() {
    let config = load_test_config("gbs");
    let with = run_infection_with_history(
        GameState::new_neonatal(maternal_ab: true, seed: 42), config, default_actions()
    );
    let without = run_infection_with_history(
        GameState::new_neonatal(maternal_ab: false, seed: 42), config, default_actions()
    );

    let flip_with = with.first_sign_flip_time().unwrap();
    let flip_without = without.first_sign_flip_time().unwrap_or(f64::MAX);
    assert!(flip_without > flip_with);
}
```

### 2C. Unlock Progression Tests

```rust
#[test]
fn adaptive_immunity_unlocks_after_antigen_threshold() {
    let mut state = GameState::new();
    assert!(!state.unlocks.adaptive);

    // Simulate accumulating antigen signal
    state.antigen_signal = ANTIGEN_ACTIVATION_THRESHOLD - 1.0;
    state = tick(state, dt: 1.0);
    assert!(!state.unlocks.adaptive);

    state.antigen_signal = ANTIGEN_ACTIVATION_THRESHOLD;
    state = tick(state, dt: 1.0);
    assert!(state.unlocks.adaptive);
}

#[test]
fn b_cells_require_helper_t_cells() {
    let mut state = GameState::new();
    state.unlocks.adaptive = true;
    state.cd4_helper_t_cells = 0;

    // Try to activate B cells — should fail
    assert!(!state.can_activate_b_cells());

    state.cd4_helper_t_cells = 100;
    assert!(state.can_activate_b_cells());
}
```

### 2D. Memory / Prestige Tests

```rust
#[test]
fn memory_cells_generated_on_clearance() {
    let config = load_test_config("gbs");
    let state = GameState::with_active_effectors(
        t_cells: 10_000, b_cells: 5_000, pathogen: "gbs"
    );

    let state = trigger_contraction(state);

    // 5-10% should become memory
    assert!(state.memory_t_cells("gbs") > 500);
    assert!(state.memory_t_cells("gbs") < 1500);
    // Effectors mostly gone
    assert!(state.effector_t_cells < 1000);
}

#[test]
fn memory_makes_second_infection_faster() {
    let config = load_test_config("gbs");

    // First infection
    let state1 = GameState::new_childhood(seed: 42);
    let result1 = run_infection_to_completion(state1, config, max_time: 604800.0);
    assert!(result1.outcome == Outcome::Cleared);

    // Second infection, same pathogen, with memory from first
    let state2 = result1.state; // carries memory
    let result2 = run_infection_to_completion(state2, config.reinfect("gbs"), max_time: 604800.0);

    assert!(result2.outcome == Outcome::Cleared);
    assert!(result2.time_to_clear < result1.time_to_clear * 0.3); // at least 3x faster
}

#[test]
fn memory_does_not_help_against_different_pathogen() {
    let state = GameState::with_memory(pathogen: "gbs", memory_t: 1000, memory_b: 500);
    let config = load_test_config("ecoli"); // different pathogen

    let result = run_infection_to_completion(state, config, max_time: 604800.0);

    // Should behave like a first encounter — no speedup
    let naive_result = run_infection_to_completion(
        GameState::new_childhood(seed: 42), config, max_time: 604800.0
    );

    // Time to clear should be similar (within 20%)
    let ratio = result.time_to_clear / naive_result.time_to_clear;
    assert!(ratio > 0.8 && ratio < 1.2);
}
```

### 2E. Life Stage Transition Tests

```rust
#[test]
fn neonatal_maternal_ab_decays_to_zero() {
    let mut state = GameState::new_neonatal(maternal_ab: true, seed: 42);
    // Simulate 6 months with no infection
    state = tick_many(state, duration: 180.0 * 86400.0);
    assert!(state.maternal_antibodies < 1e6); // effectively gone
}

#[test]
fn childhood_has_highest_thymic_output() {
    let neo = GameState::new_neonatal(maternal_ab: true, seed: 42);
    let child = GameState::new_childhood(seed: 42);
    let adult = GameState::new_adult(seed: 42);
    let elderly = GameState::new_elderly(seed: 42);

    assert!(child.thymic_output() > neo.thymic_output());
    assert!(child.thymic_output() > adult.thymic_output());
    assert!(adult.thymic_output() > elderly.thymic_output());
}

#[test]
fn elderly_inflammaging_causes_baseline_tissue_damage() {
    let mut state = GameState::new_elderly(seed: 42);
    let initial_ti = state.tissue_integrity;
    // No infection, just idle for a while
    state = tick_many(state, duration: 86400.0);
    assert!(state.tissue_integrity < initial_ti); // inflammaging ticking
}
```

### 2F. Conservation / Invariant Tests

These check that the simulation doesn't violate physical or biological constraints regardless of player actions.

```rust
#[test]
fn bone_marrow_output_never_negative() {
    let mut state = GameState::new_neonatal(maternal_ab: false, seed: 42);
    // Exhaust bone marrow reserve completely
    for _ in 0..100_000 {
        state = tick(state, dt: 1.0, max_surge: true);
        assert!(state.bone_marrow_output() >= 0.0);
    }
}

#[test]
fn total_cell_counts_are_consistent() {
    // Total immune cells should equal sum of all subtypes
    let state = GameState::complex_scenario(seed: 42);
    let total = state.total_immune_cells();
    let sum = state.neutrophils + state.macrophages + state.dendritic_cells
            + state.naive_t + state.effector_cd4 + state.effector_cd8
            + state.naive_b + state.plasma_cells
            + state.memory_t_total() + state.memory_b_total();
    assert!((total - sum).abs() < 1.0);
}

#[test]
fn simulation_deterministic_with_same_seed() {
    let config = load_test_config("gbs");
    let result1 = run_infection_to_completion(
        GameState::new_neonatal(maternal_ab: true, seed: 42), config, max_time: 86400.0
    );
    let result2 = run_infection_to_completion(
        GameState::new_neonatal(maternal_ab: true, seed: 42), config, max_time: 86400.0
    );
    assert_eq!(result1.time_to_clear, result2.time_to_clear);
    assert_eq!(result1.tissue_integrity, result2.tissue_integrity);
}
```

---

## 3. LLM Evaluation

These tests can't be expressed as simple assertions. They require judgment about game feel, educational value, balance, and narrative coherence. An LLM evaluates structured game logs.

### 3A. Infrastructure

The game engine emits a structured log for each infection run (see `src/engine/log.rs`):

```rust
struct InfectionLog {
    pathogen_id: String,
    pathogen_name: String,
    has_maternal_ab: bool,
    outcome: Outcome,
    duration_seconds: f64,
    duration_hours: f64,

    // Summary stats
    peak_pathogen: f64,
    peak_neutrophils_at_site: f64,
    peak_neutrophils_circulating: f64,
    min_tissue_integrity: f64,
    min_reserve: f64,
    total_kills: f64,
    sign_flip_time: Option<f64>,
    sign_flip_hours: Option<f64>,
    final_tissue_integrity: f64,

    // Time series (sampled every 60 game-seconds)
    snapshots: Vec<TickSnapshot>,

    // Player action changes (only when something changed)
    action_changes: Vec<ActionChange>,

    // All events that fired
    events: Vec<GameEvent>,
}

struct TickSnapshot {
    time: f64,
    pathogen_pop: f64,
    n_circulating: f64,
    n_at_site: f64,
    macrophages: f64,
    tissue_integrity: f64,
    maternal_ab: f64,
    reserve: f64,
    kill_rate_per_hour: f64,
    growth_rate_per_hour: f64,
    net_pathogen_rate: f64,
}

struct ActionChange {
    time: f64,
    action: String,     // "surge", "fever", "inflammation", "initial"
    value: String,
}
```

Logs are saved as JSON to `logs/{timestamp}_{pathogen}_{outcome}_{mab}.json`.

The eval harness:

```
1. Run a scenario through the engine with scripted player actions
2. Serialize InfectionLog to JSON
3. Send to LLM with a rubric prompt
4. Parse structured response (scores + explanations)
5. Assert scores above thresholds
```

### 3B. Biological Accuracy Eval

**Prompt template:**

```
You are an immunologist reviewing a game simulation log for biological accuracy.

The game simulates the immune response to a {pathogen} infection in a {life_stage} host.
Below is a time series of the infection, including pathogen population, immune cell counts,
tissue integrity, and key events.

{infection_log_json}

Rate each of the following on a 1-5 scale, with a one-sentence justification:

1. TIMESCALE REALISM: Are the relative timescales plausible? (innate response speed vs
   adaptive delay, clonal expansion duration, pathogen doubling time)
2. MAGNITUDE REALISM: Are the cell counts and pathogen populations in a biologically
   plausible range, even if compressed for gameplay?
3. MECHANISTIC ACCURACY: Do the cause-effect relationships match real immunology?
   (e.g., does opsonization improve kill rate, do T cells require antigen presentation,
   does tissue damage come from the right sources)
4. OUTCOME PLAUSIBILITY: Given the scenario parameters, is the outcome (cleared/overwhelmed/
   tissue failure) the one a real immune system would likely produce?

Respond in JSON:
{
  "timescale": { "score": N, "reason": "..." },
  "magnitude": { "score": N, "reason": "..." },
  "mechanistic": { "score": N, "reason": "..." },
  "outcome": { "score": N, "reason": "..." },
  "overall_biological_plausibility": N,
  "inaccuracies_found": ["...", "..."]
}
```

**Threshold**: overall_biological_plausibility >= 4 for all standard scenarios. Any individual dimension < 3 is a test failure.

**When to run**: after any change to simulation parameters, ODE formulas, or game_data.yaml values.

### 3C. Educational Value Eval

Tests whether a player would actually learn the intended biology from the gameplay.

**Prompt template:**

```
You are an educational game designer reviewing a playthrough log.

The game is meant to teach immunology to a player with no biology background.
Below is a log of one infection, including what the player saw (cell counts, rates,
events, achievements) and what actions they took.

{infection_log_json}

The intended learning objectives for this scenario were:
{learning_objectives}

Rate each objective on a 1-5 scale:
1 = the gameplay actively teaches wrong intuition
2 = the mechanic is present but a player wouldn't notice or understand it
3 = a careful player might infer the concept
4 = the concept is clearly demonstrated through gameplay
5 = the player would have strong intuitive understanding after this scenario

Also flag any cases where the game might teach INCORRECT biology.

Respond in JSON:
{
  "objectives": [
    { "objective": "...", "score": N, "reason": "..." },
    ...
  ],
  "misconceptions_risked": ["...", "..."],
  "overall_educational_score": N
}
```

**Example learning objectives by scenario:**

| Scenario | Objectives |
|---|---|
| GBS neonatal with maternal Ab | 1. Maternal antibodies provide temporary passive protection 2. Opsonization dramatically improves phagocytic killing 3. Innate immunity handles acute bacterial infections before adaptive activates |
| GBS neonatal without maternal Ab | 1. Without antibodies, neutrophils are far less effective 2. Bone marrow reserves can be exhausted 3. Some infections are decided before adaptive immunity arrives |
| First viral infection | 1. Antibodies can't reach intracellular pathogens 2. Cytotoxic T cells are necessary for viruses 3. Killing infected cells causes tissue damage (collateral) |
| Second encounter (memory) | 1. Memory cells respond faster than naive 2. Pre-existing high-affinity antibodies clear pathogen before symptoms 3. Immunological memory is pathogen-specific |

**Threshold**: overall_educational_score >= 3.5 for all standard scenarios. Any objective scoring 1 (teaches wrong thing) is an immediate test failure.

### 3D. Game Balance / Pacing Eval

Tests whether the game FEELS good — pacing, difficulty curve, satisfaction of the inflection point.

**Prompt template:**

```
You are a game designer experienced with incremental/idle games (Cookie Clicker,
Antimatter Dimensions, Universal Paperclips, Kittens Game).

Below is a time series log from a biology-themed incremental game. The player manages
immune cell production to fight an exponentially growing pathogen.

{infection_log_json}

Evaluate the pacing and feel:

1. EARLY GAME TENSION (1-5): Is there a real sense of danger in the first few minutes?
   Does the pathogen feel threatening? Or is it obviously easy/impossible from the start?
2. INFLECTION SATISFACTION (1-5): When the kill rate overtakes the pathogen growth rate,
   is it a noticeable, satisfying moment? Or does it happen too gradually to feel?
3. CLEANUP TEDIUM (1-5, higher is better/less tedious): After the inflection point,
   does the pathogen clear out at a satisfying pace? Or is there a long boring tail
   of mopping up tiny numbers?
4. NUMBER READABILITY (1-5): Do the numbers stay in a range where the player can follow
   what's happening? Or do they go to 1e15 in a way that's meaningless?
5. DECISION FREQUENCY (1-5): How often does the player need to make a meaningful choice?
   Too rarely = boring idle. Too often = stressful, not idle-like.
6. REPLAY MOTIVATION (1-5): After finishing this infection, would the player want to
   try a different strategy, or does one approach obviously dominate?

{
  "early_tension": { "score": N, "reason": "..." },
  "inflection_satisfaction": { "score": N, "reason": "..." },
  "cleanup_tedium": { "score": N, "reason": "..." },
  "number_readability": { "score": N, "reason": "..." },
  "decision_frequency": { "score": N, "reason": "..." },
  "replay_motivation": { "score": N, "reason": "..." },
  "overall_game_feel": N,
  "balance_suggestions": ["...", "..."]
}
```

**Threshold**: overall_game_feel >= 3.5. cleanup_tedium >= 3 (this is the easiest one to get wrong — exponential decay has a long tail that can be boring).

**When to run**: after balance changes, new pathogen types, timeline adjustments.

### 3E. Achievement Narrative Eval

Tests whether achievements trigger at the right moments and tell a coherent story.

**Prompt template:**

```
Below is a list of achievements earned during a playthrough, with the game timestamp
and state at the moment each was earned.

{achievement_log_json}

Evaluate:
1. ORDER: Do achievements unlock in a logical progression that reinforces learning?
2. TIMING: Do they trigger at satisfying moments (peaks of action, sign flips, breakthroughs)
   or at random/anticlimactic moments?
3. NAMING: Do the achievement names teach biology? Would a player google the name and
   learn something real?
4. SPACING: Are they spread out enough to maintain engagement, or do they cluster?

{
  "order": { "score": N, "reason": "..." },
  "timing": { "score": N, "reason": "..." },
  "naming": { "score": N, "reason": "..." },
  "spacing": { "score": N, "reason": "..." },
  "suggested_improvements": ["..."]
}
```

### 3F. Comparative Balance Eval

Run the same infection with two different strategies and ask the LLM whether the outcome differences make biological sense.

**Prompt template:**

```
Two players fought the same infection ({pathogen}, {life_stage}) with different strategies.

Player A: {strategy_a_description}
Player A log: {log_a_json}

Player B: {strategy_b_description}
Player B log: {log_b_json}

1. Does the better-performing strategy make biological sense? Would a real immune system
   benefit from that resource allocation?
2. Is the margin of victory appropriate? (If one strategy is slightly different, the outcome
   difference should be small. If radically different, the outcome difference should be large.)
3. Are there degenerate strategies? (A strategy that makes no biological sense but wins anyway
   indicates a balance problem.)

{
  "winner_makes_biological_sense": { "score": N, "reason": "..." },
  "margin_appropriate": { "score": N, "reason": "..." },
  "degenerate_strategies_found": ["...", "..."],
  "balance_notes": "..."
}
```

**This is the most valuable LLM eval.** It catches balance problems that unit tests can't: cases where the game rewards strategies that would be immunologically wrong. If dumping 100% into dendritic cells and ignoring neutrophils wins, the game is teaching bad biology even if all the individual ODEs are correct.

---

## Test Matrix

| Test type | Count (approx) | Runtime | Trigger |
|---|---|---|---|
| Unit (simulation core) | 35 (implemented) | <1 sec | Every commit |
| Unit (game state, config, serde) | included above | <1 sec | Every commit |
| Functional (infection scenarios) | 13 (implemented) | <1 sec | Every commit |
| Functional (invariants, fuzzing) | included above | <1 sec | Every commit |
| LLM biological accuracy | ~5-8 scenarios | ~2 min (API calls) | Config/balance changes |
| LLM educational value | ~5-8 scenarios | ~2 min | Mechanic changes |
| LLM game balance | ~3-5 strategy pairs | ~2 min | Balance changes |
| LLM achievement narrative | ~2-3 playthroughs | ~1 min | Achievement changes |

### Running LLM evals

```bash
# All fast tests (CI, every commit)
cargo test

# LLM evals (manual or nightly, requires API key)
cargo test --features llm-eval -- --ignored

# Specific eval suite
cargo test --features llm-eval llm_biological_accuracy -- --ignored
```

LLM eval tests are `#[ignore]` by default so they don't run in normal CI. Gated behind a feature flag and require `ANTHROPIC_API_KEY` in the environment.
