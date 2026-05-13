use serde::{Deserialize, Serialize};

use super::state::{GameEvent, GameState, Outcome, PlayerActions};

/// Snapshot of simulation state at a point in time.
/// Captured every ~60 game-seconds to keep log sizes reasonable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickSnapshot {
    pub time: f64,
    pub pathogen_pop: f64,
    pub n_circulating: f64,
    pub n_at_site: f64,
    pub macrophages: f64,
    pub dc_at_site: f64,
    pub antigen_delivered: f64,
    pub cd4_count: f64,
    pub cd8_count: f64,
    pub tissue_integrity: f64,
    pub maternal_ab: f64,
    pub reserve: f64,
    pub kill_rate_per_hour: f64,
    pub growth_rate_per_hour: f64,
    pub net_pathogen_rate: f64,
}

impl TickSnapshot {
    pub fn from_state(state: &GameState) -> Self {
        Self {
            time: state.time,
            pathogen_pop: state.pathogen_pop,
            n_circulating: state.n_circulating,
            n_at_site: state.n_at_site,
            macrophages: state.macrophages,
            dc_at_site: state.dc_at_site,
            antigen_delivered: state.antigen_delivered,
            cd4_count: state.cd4_count,
            cd8_count: state.cd8_count,
            tissue_integrity: state.tissue_integrity,
            maternal_ab: state.maternal_ab,
            reserve: state.reserve,
            kill_rate_per_hour: state.kill_rate_per_hour,
            growth_rate_per_hour: state.growth_rate_per_hour,
            net_pathogen_rate: state.net_pathogen_rate,
        }
    }
}

/// Records when the player changed their controls.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionChange {
    pub time: f64,
    pub action: String,
    pub value: String,
}

/// Complete log of one infection run, from start to resolution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InfectionLog {
    pub pathogen_id: String,
    pub pathogen_name: String,
    pub has_maternal_ab: bool,
    pub outcome: Outcome,
    pub duration_seconds: f64,
    pub duration_hours: f64,

    // Summary stats
    pub peak_pathogen: f64,
    pub peak_neutrophils_at_site: f64,
    pub peak_neutrophils_circulating: f64,
    pub min_tissue_integrity: f64,
    pub min_reserve: f64,
    pub total_kills: f64,
    pub sign_flip_time: Option<f64>,
    pub sign_flip_hours: Option<f64>,
    pub final_tissue_integrity: f64,

    // Time series (sampled every ~60 game-seconds)
    pub snapshots: Vec<TickSnapshot>,

    // Player action changes (only when something changed)
    pub action_changes: Vec<ActionChange>,

    // All events that fired
    pub events: Vec<GameEvent>,
}

/// Tracks state during an infection to build the log.
pub struct InfectionLogger {
    pathogen_id: String,
    pathogen_name: String,
    has_maternal_ab: bool,
    snapshots: Vec<TickSnapshot>,
    action_changes: Vec<ActionChange>,
    events: Vec<GameEvent>,

    // Running stats
    peak_neutrophils_at_site: f64,
    peak_neutrophils_circulating: f64,
    min_tissue_integrity: f64,
    min_reserve: f64,

    // Snapshot timing
    last_snapshot_time: f64,
    snapshot_interval: f64, // game-seconds between snapshots

    // Track previous actions to detect changes
    prev_actions: Option<PlayerActions>,
}

impl InfectionLogger {
    pub fn new(state: &GameState, pathogen_name: &str, has_maternal_ab: bool) -> Self {
        let mut logger = Self {
            pathogen_id: state.pathogen_id.clone(),
            pathogen_name: pathogen_name.to_string(),
            has_maternal_ab,
            snapshots: Vec::new(),
            action_changes: Vec::new(),
            events: Vec::new(),
            peak_neutrophils_at_site: state.n_at_site,
            peak_neutrophils_circulating: state.n_circulating,
            min_tissue_integrity: state.tissue_integrity,
            min_reserve: state.reserve,
            last_snapshot_time: -999.0, // force first snapshot
            snapshot_interval: 300.0,   // every 5 game-minutes
            prev_actions: None,
        };
        // Capture initial snapshot
        logger.snapshots.push(TickSnapshot::from_state(state));
        logger.last_snapshot_time = state.time;
        logger
    }

    /// Call after each tick with the new state, actions, and any events.
    pub fn record_tick(
        &mut self,
        state: &GameState,
        actions: &PlayerActions,
        tick_events: &[GameEvent],
    ) {
        // Update running stats
        if state.n_at_site > self.peak_neutrophils_at_site {
            self.peak_neutrophils_at_site = state.n_at_site;
        }
        if state.n_circulating > self.peak_neutrophils_circulating {
            self.peak_neutrophils_circulating = state.n_circulating;
        }
        if state.tissue_integrity < self.min_tissue_integrity {
            self.min_tissue_integrity = state.tissue_integrity;
        }
        if state.reserve < self.min_reserve {
            self.min_reserve = state.reserve;
        }

        // Record events
        self.events.extend_from_slice(tick_events);

        // Detect action changes
        if let Some(prev) = &self.prev_actions {
            if (prev.surge_level - actions.surge_level).abs() > 0.01 {
                self.action_changes.push(ActionChange {
                    time: state.time,
                    action: "surge".into(),
                    value: format!("{:.2}x", actions.surge_level),
                });
            }
            if prev.fever != actions.fever {
                self.action_changes.push(ActionChange {
                    time: state.time,
                    action: "fever".into(),
                    value: if actions.fever { "ON" } else { "OFF" }.into(),
                });
            }
            if prev.inflammation != actions.inflammation {
                self.action_changes.push(ActionChange {
                    time: state.time,
                    action: "inflammation".into(),
                    value: format!("{:?}", actions.inflammation),
                });
            }
            if (prev.dc_fraction - actions.dc_fraction).abs() > 0.01 {
                self.action_changes.push(ActionChange {
                    time: state.time,
                    action: "dc_fraction".into(),
                    value: format!("{}%", (actions.dc_fraction * 100.0) as u32),
                });
            }
        } else {
            // Record initial actions
            self.action_changes.push(ActionChange {
                time: state.time,
                action: "initial".into(),
                value: format!(
                    "surge={:.2}x fever={} inflammation={:?}",
                    actions.surge_level, actions.fever, actions.inflammation
                ),
            });
        }
        self.prev_actions = Some(actions.clone());

        // Periodic snapshot
        if state.time - self.last_snapshot_time >= self.snapshot_interval {
            self.snapshots.push(TickSnapshot::from_state(state));
            self.last_snapshot_time = state.time;
        }

        // Always snapshot on terminal events (outcome resolved)
        if !state.is_active() {
            self.snapshots.push(TickSnapshot::from_state(state));
        }
    }

    /// Finalize and produce the log.
    pub fn finish(&self, final_state: &GameState) -> InfectionLog {
        InfectionLog {
            pathogen_id: self.pathogen_id.clone(),
            pathogen_name: self.pathogen_name.clone(),
            has_maternal_ab: self.has_maternal_ab,
            outcome: final_state.outcome,
            duration_seconds: final_state.time,
            duration_hours: final_state.time / 3600.0,
            peak_pathogen: final_state.peak_pathogen,
            peak_neutrophils_at_site: self.peak_neutrophils_at_site,
            peak_neutrophils_circulating: self.peak_neutrophils_circulating,
            min_tissue_integrity: self.min_tissue_integrity,
            min_reserve: self.min_reserve,
            total_kills: final_state.total_kills,
            sign_flip_time: final_state.sign_flip_time,
            sign_flip_hours: final_state.sign_flip_time.map(|t| t / 3600.0),
            final_tissue_integrity: final_state.tissue_integrity,
            snapshots: self.snapshots.clone(),
            action_changes: self.action_changes.clone(),
            events: self.events.clone(),
        }
    }
}

/// Write an infection log to a JSON file in the logs directory.
pub fn save_log(log: &InfectionLog) -> Result<String, Box<dyn std::error::Error>> {
    std::fs::create_dir_all("logs")?;

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();

    let outcome_str = match log.outcome {
        Outcome::Cleared => "cleared",
        Outcome::Overwhelmed => "overwhelmed",
        Outcome::TissueFailure => "tissue_failure",
        Outcome::InProgress => "incomplete",
    };

    let filename = format!(
        "logs/{}_{}_{}_{}.json",
        timestamp, log.pathogen_id, outcome_str,
        if log.has_maternal_ab { "mab" } else { "no_mab" }
    );

    let json = serde_json::to_string_pretty(log)?;
    std::fs::write(&filename, json)?;

    Ok(filename)
}
