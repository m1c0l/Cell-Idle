use super::config::GameConfig;
use super::state::{GameEvent, GameState, Inflammation, Outcome, PlayerActions};

/// Advance the simulation by dt game-seconds. Returns updated state and any events.
pub fn tick(
    state: &GameState,
    config: &GameConfig,
    actions: &PlayerActions,
    dt: f64,
) -> (GameState, Vec<GameEvent>) {
    if !state.is_active() {
        return (state.clone(), vec![]);
    }

    let mut s = state.clone();
    let mut events = Vec::new();

    // --- Bone marrow production ---
    let mut current_output = config.bone_marrow.baseline_output * actions.surge_level;
    let surplus = current_output - config.bone_marrow.baseline_output;
    let reserve_drain = surplus * dt;

    if surplus > 0.0 {
        if s.reserve > 0.0 {
            s.reserve -= reserve_drain;
            if s.reserve <= 0.0 {
                s.reserve = 0.0;
                events.push(GameEvent::ReserveDepleted { time: s.time });
            }
        } else {
            // Can't surge without reserve
            current_output = config.bone_marrow.baseline_output;
        }
    }

    s.n_circulating += current_output * dt;

    // --- Transit to site ---
    let inflammation_mult = match actions.inflammation {
        Inflammation::Low => config.transit.inflammation_multiplier.low,
        Inflammation::Medium => config.transit.inflammation_multiplier.medium,
        Inflammation::High => config.transit.inflammation_multiplier.high,
    };
    let arrival = s.n_circulating * (config.transit.base_arrival_rate / 3600.0) * inflammation_mult * dt;
    let arrival = arrival.min(s.n_circulating); // can't move more than exist
    s.n_circulating -= arrival;
    s.n_at_site += arrival;

    // --- Killing ---
    let opsonized = s.maternal_ab > config.maternal_antibodies.opsonization_threshold;

    // Macrophage killing (clean phagocytosis, minimal collateral)
    let mut mac_kill_rate = if opsonized {
        config.macrophage.kill_rate_opsonized
    } else {
        config.macrophage.kill_rate_base
    };
    if actions.fever {
        mac_kill_rate *= config.fever.immune_multiplier;
    }
    let mac_kills = (mac_kill_rate * s.macrophages * dt / 3600.0).min(s.pathogen_pop);
    s.pathogen_pop -= mac_kills;
    s.total_kills += mac_kills;

    // Neutrophil killing (effective but causes collateral damage)
    let mut kill_rate = if opsonized {
        config.neutrophil.kill_rate_opsonized
    } else {
        config.neutrophil.kill_rate_base
    };
    if actions.fever {
        kill_rate *= config.fever.immune_multiplier;
    }
    let kills = (kill_rate * s.n_at_site * dt / 3600.0).min(s.pathogen_pop);
    s.pathogen_pop -= kills;
    s.total_kills += kills;

    // --- Pathogen growth ---
    let mut growth_rate = config.pathogens[&s.pathogen_id].replication_rate;
    if actions.fever {
        growth_rate *= config.fever.pathogen_multiplier;
    }
    let growth = growth_rate * s.pathogen_pop * dt;
    s.pathogen_pop += growth;
    s.pathogen_pop = s.pathogen_pop.max(0.0);

    // Track peak
    if s.pathogen_pop > s.peak_pathogen {
        s.peak_pathogen = s.pathogen_pop;
    }

    // Rate tracking for display (per hour)
    let total_kills_this_tick = kills + mac_kills;
    s.kill_rate_per_hour = kill_rate * s.n_at_site + mac_kill_rate * s.macrophages;
    s.growth_rate_per_hour = growth_rate * s.pathogen_pop * 3600.0;
    s.net_pathogen_rate = s.growth_rate_per_hour - s.kill_rate_per_hour;

    // Sign flip detection
    let pathogen_growing = growth > total_kills_this_tick;
    if s.pathogen_was_growing && !pathogen_growing && s.sign_flip_time.is_none() {
        s.sign_flip_time = Some(s.time);
        events.push(GameEvent::SignFlip { time: s.time });
    }
    s.pathogen_was_growing = pathogen_growing;

    // --- Neutrophil death (lifespan) ---
    let death_fraction = dt / config.neutrophil.lifespan_seconds;
    s.n_at_site -= s.n_at_site * death_fraction;
    s.n_at_site = s.n_at_site.max(0.0);

    // --- Maternal antibody decay ---
    if s.maternal_ab > 0.0 {
        let halflife_seconds = config.maternal_antibodies.halflife_days * 86400.0;
        let decay = (-f64::ln(2.0) / halflife_seconds * dt).exp();
        s.maternal_ab *= decay;
    }

    // --- Macrophage replenishment (slow return toward resident count) ---
    let mac_deficit = config.macrophage.resident_count - s.macrophages;
    if mac_deficit > 0.0 {
        s.macrophages += config.macrophage.replenish_rate * mac_deficit * dt / 3600.0;
        s.macrophages = s.macrophages.min(config.macrophage.resident_count);
    }

    // --- Tissue integrity ---
    let pathogen_dmg = config.tissue.pathogen_damage_rate * s.pathogen_pop * dt / 3600.0;
    // Efferocytosis: macrophages clean up necrotic neutrophils, reducing passive damage
    let efferocytosis = (config.macrophage.efferocytosis_factor * s.macrophages / config.macrophage.resident_count).min(1.0);
    let neutrophil_passive_dmg =
        config.tissue.neutrophil_site_damage_rate * s.n_at_site * (1.0 - efferocytosis) * dt / 3600.0;
    let neutrophil_kill_dmg = config.tissue.neutrophil_kill_damage * kills;
    let mac_kill_dmg = config.macrophage.kill_damage * mac_kills;
    let fever_dmg = if actions.fever {
        config.fever.damage_rate * dt
    } else {
        0.0
    };
    let inflammation_tissue_mult = match actions.inflammation {
        Inflammation::Low => config.inflammation.tissue_multiplier.low,
        Inflammation::Medium => config.inflammation.tissue_multiplier.medium,
        Inflammation::High => config.inflammation.tissue_multiplier.high,
    };
    let inflammation_dmg =
        inflammation_tissue_mult * config.inflammation.base_damage * dt / 3600.0;
    let healing = config.tissue.healing_rate * (1.0 - s.tissue_integrity) * dt / 3600.0;

    s.tissue_integrity -= pathogen_dmg + neutrophil_passive_dmg + neutrophil_kill_dmg + mac_kill_dmg + fever_dmg + inflammation_dmg;
    s.tissue_integrity += healing;
    s.tissue_integrity = s.tissue_integrity.clamp(0.0, 1.0);

    // --- Reserve regeneration ---
    s.reserve += config.bone_marrow.reserve_regen_rate / 3600.0 * dt;
    s.reserve = s.reserve.min(config.bone_marrow.reserve_max);

    // --- Time ---
    s.time += dt;

    // --- Win/lose checks ---
    if s.pathogen_pop < 1.0 {
        s.outcome = Outcome::Cleared;
        s.pathogen_pop = 0.0;
        events.push(GameEvent::InfectionCleared {
            time: s.time,
            tissue_integrity: s.tissue_integrity,
        });
    } else if s.pathogen_pop > config.pathogens[&s.pathogen_id].overwhelm_threshold {
        s.outcome = Outcome::Overwhelmed;
        events.push(GameEvent::Overwhelmed {
            time: s.time,
            pathogen_pop: s.pathogen_pop,
        });
    } else if s.tissue_integrity <= 0.0 {
        s.outcome = Outcome::TissueFailure;
        events.push(GameEvent::TissueFailure {
            time: s.time,
            pathogen_pop: s.pathogen_pop,
        });
    }

    (s, events)
}

/// Run an infection to completion (or max_time), returning final state and all events.
pub fn run_infection(
    initial_state: &GameState,
    config: &GameConfig,
    actions: &PlayerActions,
    dt: f64,
    max_time: f64,
) -> (GameState, Vec<GameEvent>) {
    let mut state = initial_state.clone();
    let mut all_events = Vec::new();

    while state.is_active() && state.time < max_time {
        let (new_state, events) = tick(&state, config, actions, dt);
        state = new_state;
        all_events.extend(events);
    }

    (state, all_events)
}

/// Run with dynamic actions that can change based on state.
/// action_fn is called each tick with current state to determine actions.
pub fn run_infection_dynamic<F>(
    initial_state: &GameState,
    config: &GameConfig,
    mut action_fn: F,
    dt: f64,
    max_time: f64,
) -> (GameState, Vec<GameEvent>)
where
    F: FnMut(&GameState) -> PlayerActions,
{
    let mut state = initial_state.clone();
    let mut all_events = Vec::new();

    while state.is_active() && state.time < max_time {
        let actions = action_fn(&state);
        let (new_state, events) = tick(&state, config, &actions, dt);
        state = new_state;
        all_events.extend(events);
    }

    (state, all_events)
}
