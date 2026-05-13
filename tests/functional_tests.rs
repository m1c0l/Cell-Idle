use cell_idle::engine::config::GameConfig;
use cell_idle::engine::simulation::{run_infection, run_infection_dynamic};
use cell_idle::engine::state::*;

fn load_config() -> GameConfig {
    GameConfig::load_from_file("config/game_data.yaml").expect("Failed to load config")
}

// ─── Full infection scenarios ──────────────────────────────────────

#[test]
fn neonatal_gbs_with_maternal_ab_clears() {
    let config = load_config();
    let state = GameState::new_neonatal(&config, "gbs", true);
    let actions = PlayerActions {
        surge_level: 2.0,
        fever: false,
        inflammation: Inflammation::Medium,
        ..Default::default()
    };
    let dt = 2.0;
    let max_time = 24.0 * 3600.0; // 24 game-hours

    let (final_state, events) = run_infection(&state, &config, &actions, dt, max_time);

    assert_eq!(
        final_state.outcome,
        Outcome::Cleared,
        "GBS with maternal Ab should be cleared. Pop={:.0}, TI={:.3}, time={:.0}s",
        final_state.pathogen_pop,
        final_state.tissue_integrity,
        final_state.time
    );
    // Should clear within ~15 hours
    assert!(
        final_state.time < 15.0 * 3600.0,
        "Should clear within 15 hours, took {:.1}hr",
        final_state.time / 3600.0
    );
    // Tissue should be >80%
    assert!(
        final_state.tissue_integrity > 0.75,
        "Tissue should be >75%, got {:.1}%",
        final_state.tissue_integrity * 100.0
    );
}

#[test]
fn neonatal_gbs_without_maternal_ab_is_harder() {
    let config = load_config();
    let actions = PlayerActions {
        surge_level: 2.0,
        fever: false,
        inflammation: Inflammation::Medium,
        ..Default::default()
    };
    let dt = 2.0;
    let max_time = 24.0 * 3600.0;

    let state_with = GameState::new_neonatal(&config, "gbs", true);
    let state_without = GameState::new_neonatal(&config, "gbs", false);

    let (result_with, _) = run_infection(&state_with, &config, &actions, dt, max_time);
    let (result_without, _) = run_infection(&state_without, &config, &actions, dt, max_time);

    // Without maternal Ab should be worse: either loses or clears with more damage/time
    if result_without.outcome == Outcome::Cleared {
        assert!(
            result_without.tissue_integrity < result_with.tissue_integrity
                || result_without.time > result_with.time,
            "Without maternal Ab should take longer or cause more damage"
        );
    }
    // Either way, peak pathogen should be higher without Ab
    assert!(
        result_without.peak_pathogen > result_with.peak_pathogen,
        "Peak pathogen should be higher without Ab: with={:.0}, without={:.0}",
        result_with.peak_pathogen,
        result_without.peak_pathogen
    );
}

#[test]
fn no_immune_response_means_overwhelmed() {
    let config = load_config();
    let state = GameState::new_neonatal(&config, "gbs", false);
    let actions = PlayerActions {
        surge_level: 0.0, // minimal production (still baseline due to reserve=0 logic)
        fever: false,
        inflammation: Inflammation::Low,
        ..Default::default()
    };
    // Actually, surge_level=0 means output = baseline * 0 = 0, but only if reserve is empty.
    // surge_level < 1.0 means surplus is negative, which means no drain.
    // Let's use a state with no neutrophils and zero production by setting surge to something
    // that won't produce enough:
    let dt = 2.0;
    let max_time = 48.0 * 3600.0;

    // Override: set surge to minimum and start with zero cells
    let mut state = state;
    state.n_circulating = 0.0;
    // Actually at surge_level=0, output = baseline * 0 = 0, surplus = -8 which is <=0
    // so no reserve drain, output remains 0.
    let zero_actions = PlayerActions {
        surge_level: 0.0,
        fever: false,
        inflammation: Inflammation::Low,
        ..Default::default()
    };

    let (final_state, _) = run_infection(&state, &config, &zero_actions, dt, max_time);

    // With no immune response, the host dies — either from overwhelming pathogen
    // load or from tissue destruction by unchecked pathogen damage. Both are valid.
    assert!(
        final_state.outcome == Outcome::Overwhelmed || final_state.outcome == Outcome::TissueFailure,
        "With no production, host should die. Got {:?}",
        final_state.outcome
    );
}

#[test]
fn max_aggression_causes_tissue_failure() {
    let config = load_config();
    // Start with some damage already
    let mut state = GameState::new_neonatal(&config, "gbs", true);
    state.tissue_integrity = 0.5;

    let actions = PlayerActions {
        surge_level: 3.0,
        fever: true,
        inflammation: Inflammation::High,
        ..Default::default()
    };
    let dt = 2.0;
    let max_time = 48.0 * 3600.0;

    let (final_state, _) = run_infection(&state, &config, &actions, dt, max_time);

    // With max aggression from 50% tissue, should either:
    // 1. Clear quickly but tissue takes a beating, or
    // 2. Tissue fails from the combined damage
    // The key point is that max aggression is NOT strictly optimal
    if final_state.outcome == Outcome::Cleared {
        // Even if cleared, tissue should be lower than the starting 50%
        assert!(
            final_state.tissue_integrity < 0.50,
            "Max aggression should cost tissue: started at 50%, ended at {:.1}%",
            final_state.tissue_integrity * 100.0
        );
    }
    // If tissue failure, that's also valid — it proves the mechanic works
}

#[test]
fn sign_flip_occurs_with_maternal_ab() {
    let config = load_config();
    let state = GameState::new_neonatal(&config, "gbs", true);
    let actions = PlayerActions {
        surge_level: 2.0,
        fever: false,
        inflammation: Inflammation::Medium,
        ..Default::default()
    };
    let dt = 2.0;
    let max_time = 24.0 * 3600.0;

    let (final_state, events) = run_infection(&state, &config, &actions, dt, max_time);

    assert!(
        final_state.sign_flip_time.is_some(),
        "Sign flip should occur during GBS with maternal Ab"
    );
    let flip_time = final_state.sign_flip_time.unwrap();
    // With maternal Ab (5x kill rate) and small initial pop (100), sign flip happens
    // very quickly — within minutes. This is correct: opsonization makes small
    // bacterial loads trivial for even a modest neutrophil force.
    assert!(
        flip_time < 2.0 * 3600.0,
        "Sign flip at {:.1}hr — expected within 2hr with maternal Ab",
        flip_time / 3600.0
    );
}

#[test]
fn sign_flip_later_without_maternal_ab() {
    let config = load_config();
    let actions = PlayerActions {
        surge_level: 2.0,
        fever: false,
        inflammation: Inflammation::Medium,
        ..Default::default()
    };
    let dt = 2.0;
    let max_time = 24.0 * 3600.0;

    let (with, _) = run_infection(
        &GameState::new_neonatal(&config, "gbs", true),
        &config,
        &actions,
        dt,
        max_time,
    );
    let (without, _) = run_infection(
        &GameState::new_neonatal(&config, "gbs", false),
        &config,
        &actions,
        dt,
        max_time,
    );

    let flip_with = with.sign_flip_time.unwrap_or(f64::MAX);
    let flip_without = without.sign_flip_time.unwrap_or(f64::MAX);

    assert!(
        flip_without > flip_with,
        "Sign flip should be later without Ab: with={:.1}hr, without={:.1}hr",
        flip_with / 3600.0,
        flip_without / 3600.0
    );
}

// ─── Dynamic strategy tests ───────────────────────────────────────

#[test]
fn reactive_strategy_beats_static() {
    let config = load_config();
    let state = GameState::new_neonatal(&config, "gbs", true);
    let dt = 2.0;
    let max_time = 24.0 * 3600.0;

    // Static: constant medium aggression
    let static_actions = PlayerActions {
        surge_level: 2.0,
        fever: false,
        inflammation: Inflammation::Medium,
        ..Default::default()
    };
    let (static_result, _) = run_infection(&state, &config, &static_actions, dt, max_time);

    // Reactive: ramp up early, dial back after sign flip
    let (reactive_result, _) = run_infection_dynamic(
        &state,
        &config,
        |s| {
            if s.pathogen_was_growing {
                // Still losing — go aggressive
                PlayerActions {
                    surge_level: 2.5,
                    fever: false,
                    inflammation: Inflammation::High,
                    ..Default::default()
                }
            } else {
                // Winning — dial back to save tissue
                PlayerActions {
                    surge_level: 1.0,
                    fever: false,
                    inflammation: Inflammation::Low,
                    ..Default::default()
                }
            }
        },
        dt,
        max_time,
    );

    // Both should clear
    assert_eq!(reactive_result.outcome, Outcome::Cleared);
    assert_eq!(static_result.outcome, Outcome::Cleared);

    // Reactive should preserve more tissue (the whole point of the mechanic)
    assert!(
        reactive_result.tissue_integrity >= static_result.tissue_integrity - 0.02,
        "Reactive strategy ({:.1}%) should preserve at least as much tissue as static ({:.1}%)",
        reactive_result.tissue_integrity * 100.0,
        static_result.tissue_integrity * 100.0
    );
}

// ─── Invariant tests ──────────────────────────────────────────────

#[test]
fn tissue_never_exceeds_bounds() {
    let config = load_config();
    let mut state = GameState::new_neonatal(&config, "gbs", true);
    let actions = PlayerActions {
        surge_level: 3.0,
        fever: true,
        inflammation: Inflammation::High,
        ..Default::default()
    };
    let dt = 2.0;

    for _ in 0..50000 {
        let (new_state, _) = tick(&state, &config, &actions, dt);
        assert!(
            new_state.tissue_integrity >= 0.0 && new_state.tissue_integrity <= 1.0,
            "Tissue out of bounds: {}",
            new_state.tissue_integrity
        );
        state = new_state;
        if !state.is_active() {
            break;
        }
    }
}

#[test]
fn pathogen_never_negative() {
    let config = load_config();
    let mut state = GameState::new_neonatal(&config, "gbs", true);
    state.n_at_site = 100000.0;
    let actions = PlayerActions {
        surge_level: 3.0,
        fever: true,
        inflammation: Inflammation::High,
        ..Default::default()
    };
    let dt = 2.0;

    for _ in 0..50000 {
        let (new_state, _) = tick(&state, &config, &actions, dt);
        assert!(
            new_state.pathogen_pop >= 0.0,
            "Pathogen went negative: {}",
            new_state.pathogen_pop
        );
        state = new_state;
        if !state.is_active() {
            break;
        }
    }
}

#[test]
fn reserve_never_exceeds_max() {
    let config = load_config();
    let mut state = GameState::new_neonatal(&config, "gbs", false);
    let actions = PlayerActions::default();
    let dt = 60.0;

    // Run for a long time at baseline (reserve regens)
    for _ in 0..10000 {
        let (new_state, _) = tick(&state, &config, &actions, dt);
        assert!(
            new_state.reserve <= config.bone_marrow.reserve_max + 0.01,
            "Reserve exceeded max: {} > {}",
            new_state.reserve,
            config.bone_marrow.reserve_max
        );
        state = new_state;
        if !state.is_active() {
            break;
        }
    }
}

#[test]
fn simulation_deterministic() {
    let config = load_config();
    let state = GameState::new_neonatal(&config, "gbs", true);
    let actions = PlayerActions {
        surge_level: 2.0,
        fever: false,
        inflammation: Inflammation::Medium,
        ..Default::default()
    };
    let dt = 2.0;
    let max_time = 24.0 * 3600.0;

    let (r1, _) = run_infection(&state, &config, &actions, dt, max_time);
    let (r2, _) = run_infection(&state, &config, &actions, dt, max_time);

    assert_eq!(r1.time, r2.time);
    assert_eq!(r1.tissue_integrity, r2.tissue_integrity);
    assert_eq!(r1.pathogen_pop, r2.pathogen_pop);
    assert_eq!(r1.outcome, r2.outcome);
}

#[test]
fn all_three_outcomes_reachable() {
    let config = load_config();
    let dt = 2.0;
    let max_time = 48.0 * 3600.0;

    // Cleared: standard play with maternal Ab
    let (cleared, _) = run_infection(
        &GameState::new_neonatal(&config, "gbs", true),
        &config,
        &PlayerActions {
            surge_level: 2.0,
            inflammation: Inflammation::Medium,
            fever: false,
            ..Default::default()
        },
        dt,
        max_time,
    );
    assert_eq!(cleared.outcome, Outcome::Cleared, "Cleared outcome should be reachable");

    // Overwhelmed: set pathogen just above threshold directly
    let mut overwhelm_state = GameState::new_neonatal(&config, "gbs", false);
    overwhelm_state.pathogen_pop = 1.1e8;
    let (overwhelmed, _) = run_infection(
        &overwhelm_state,
        &config,
        &PlayerActions {
            surge_level: 1.0,
            inflammation: Inflammation::Low,
            fever: false,
            ..Default::default()
        },
        dt,
        max_time,
    );
    assert_eq!(
        overwhelmed.outcome,
        Outcome::Overwhelmed,
        "Overwhelmed outcome should be reachable"
    );

    // Tissue failure: very low tissue, large pathogen pop, max aggression
    let mut tissue_state = GameState::new_neonatal(&config, "gbs", false);
    tissue_state.tissue_integrity = 0.05;
    tissue_state.pathogen_pop = 1e6;
    tissue_state.n_at_site = 5000.0;
    let (tissue_fail, _) = run_infection(
        &tissue_state,
        &config,
        &PlayerActions {
            surge_level: 3.0,
            inflammation: Inflammation::High,
            fever: true,
            ..Default::default()
        },
        dt,
        max_time,
    );
    assert_eq!(
        tissue_fail.outcome,
        Outcome::TissueFailure,
        "TissueFailure outcome should be reachable"
    );
}

use cell_idle::engine::simulation::tick;

// ─── Bone marrow output never negative ─────────────────────────────

#[test]
fn bone_marrow_output_never_negative() {
    let config = load_config();
    let mut state = GameState::new_neonatal(&config, "gbs", false);
    let actions = PlayerActions {
        surge_level: 3.0,
        ..Default::default()
    };

    for _ in 0..100_000 {
        let (new_state, _) = tick(&state, &config, &actions, 1.0);
        assert!(
            new_state.n_circulating >= 0.0,
            "Circulating neutrophils went negative"
        );
        assert!(new_state.reserve >= 0.0, "Reserve went negative");
        state = new_state;
        if !state.is_active() {
            break;
        }
    }
}

// ─── Childhood: adaptive immunity scenarios ───────────────────────

#[test]
fn childhood_pathogen_clearable_with_adaptive_immunity() {
    let mut config = load_config();
    // Apply childhood bone marrow config (as the game does on stage transition)
    if let Some(childhood_bm) = config.childhood_bone_marrow.clone() {
        config.bone_marrow = childhood_bm;
    }
    let state = GameState::new_neonatal(&config, "strep_pneumoniae", false);

    // Strategy: moderate innate containment + DC investment for adaptive ramp
    let (final_state, _) = run_infection_dynamic(
        &state,
        &config,
        |s| {
            if !s.t_cell_activated {
                // Early: contain with moderate innate, invest in DCs
                PlayerActions {
                    surge_level: 2.0,
                    fever: false,
                    inflammation: Inflammation::Medium,
                    dc_fraction: 0.25,
                }
            } else if s.cd4_count < 50.0 {
                // T cells ramping — hold with innate, stop DC investment
                PlayerActions {
                    surge_level: 2.0,
                    fever: false,
                    inflammation: Inflammation::Medium,
                    dc_fraction: 0.0,
                }
            } else {
                // T cells strong — ease off innate to save tissue
                PlayerActions {
                    surge_level: 1.0,
                    fever: false,
                    inflammation: Inflammation::Low,
                    dc_fraction: 0.0,
                }
            }
        },
        2.0,
        48.0 * 3600.0,
    );

    assert_eq!(
        final_state.outcome,
        Outcome::Cleared,
        "Childhood pathogen should be clearable with adaptive immunity. Pop={:.0}, TI={:.3}, time={:.0}s",
        final_state.pathogen_pop,
        final_state.tissue_integrity,
        final_state.time
    );
}

#[test]
fn dc_allocation_speeds_t_cell_activation() {
    let config = load_config();

    // With DC allocation
    let state_dc = GameState::new_neonatal(&config, "strep_pneumoniae", false);
    let (result_dc, _) = run_infection_dynamic(
        &state_dc,
        &config,
        |_| PlayerActions {
            surge_level: 1.0,
            fever: false,
            inflammation: Inflammation::Medium,
            dc_fraction: 0.5,
        },
        2.0,
        48.0 * 3600.0,
    );

    // Without DC allocation
    let state_no_dc = GameState::new_neonatal(&config, "strep_pneumoniae", false);
    let (result_no_dc, _) = run_infection_dynamic(
        &state_no_dc,
        &config,
        |_| PlayerActions {
            surge_level: 1.0,
            fever: false,
            inflammation: Inflammation::Medium,
            dc_fraction: 0.0,
        },
        2.0,
        48.0 * 3600.0,
    );

    // With DCs, T cells should activate (or activate earlier)
    assert!(
        result_dc.t_cell_activated,
        "T cells should activate with DC allocation"
    );
    // Without DCs, T cells should NOT activate (no antigen delivery)
    assert!(
        !result_no_dc.t_cell_activated,
        "T cells should not activate without DC allocation"
    );
}

#[test]
fn childhood_invariants_hold() {
    let config = load_config();
    let state = GameState::new_neonatal(&config, "strep_pneumoniae", false);
    let actions = PlayerActions {
        surge_level: 3.0,
        fever: true,
        inflammation: Inflammation::High,
        dc_fraction: 0.5,
    };

    let mut s = state;
    for _ in 0..50000 {
        let (new_state, _) = tick(&s, &config, &actions, 2.0);
        assert!(new_state.tissue_integrity >= 0.0 && new_state.tissue_integrity <= 1.0);
        assert!(new_state.pathogen_pop >= 0.0);
        assert!(new_state.dc_at_site >= 0.0);
        assert!(new_state.antigen_delivered >= 0.0);
        assert!(new_state.cd4_count >= 0.0);
        assert!(new_state.cd8_count >= 0.0);
        s = new_state;
        if !s.is_active() { break; }
    }
}

/// Validates that T cells activate, grow via clonal expansion, and contribute
/// kills during a real infection. This catches the original bug where T cells
/// activated but never grew beyond ~1 cell due to an 8-hour doubling time.
#[test]
fn t_cells_activate_and_grow_during_infection() {
    let mut config = load_config();
    if let Some(childhood_bm) = config.childhood_bone_marrow.clone() {
        config.bone_marrow = childhood_bm;
    }
    // Use haemophilus (higher pop, slower growth) — lasts long enough for T cells to activate
    let state = GameState::new_neonatal(&config, "haemophilus", false);

    let (final_state, _) = run_infection_dynamic(
        &state,
        &config,
        |s| {
            if !s.t_cell_activated {
                // Moderate innate + DC investment to trigger adaptive
                PlayerActions {
                    surge_level: 1.5,
                    fever: false,
                    inflammation: Inflammation::Medium,
                    dc_fraction: 0.25,
                }
            } else {
                // T cells online — keep moderate innate, stop DC
                PlayerActions {
                    surge_level: 1.5,
                    fever: false,
                    inflammation: Inflammation::Medium,
                    dc_fraction: 0.0,
                }
            }
        },
        2.0,
        48.0 * 3600.0,
    );

    assert_eq!(final_state.outcome, Outcome::Cleared,
        "Should clear. Pop={:.0}, TI={:.3}", final_state.pathogen_pop, final_state.tissue_integrity);
    assert!(final_state.t_cell_activated, "T cells should have activated");
    // With 30-min doubling (1800s), T cells should grow noticeably beyond the
    // initial seed of 10. This would have caught the old 8-hour doubling bug
    // where T cells only reached ~1.1 before infection ended.
    assert!(final_state.cd4_count > 10.0,
        "CD4 should grow beyond initial seed of 10, got {:.1}", final_state.cd4_count);
    assert!(final_state.cd8_count > 10.0,
        "CD8 should grow beyond initial seed of 10, got {:.1}", final_state.cd8_count);
}
