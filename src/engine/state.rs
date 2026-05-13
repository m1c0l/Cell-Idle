use serde::{Deserialize, Serialize};

use super::config::GameConfig;

/// Inflammation level — player-controlled
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Inflammation {
    Low,
    Medium,
    High,
}

/// How an infection ended
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    InProgress,
    Cleared,
    Overwhelmed,
    TissueFailure,
}

/// Player actions submitted each tick
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerActions {
    pub surge_level: f64,
    pub fever: bool,
    pub inflammation: Inflammation,
    pub dc_fraction: f64,
}

impl Default for PlayerActions {
    fn default() -> Self {
        Self {
            surge_level: 1.0,
            fever: false,
            inflammation: Inflammation::Low,
            dc_fraction: 0.0,
        }
    }
}

/// Events emitted by a tick
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GameEvent {
    SignFlip { time: f64 },
    InfectionCleared { time: f64, tissue_integrity: f64 },
    Overwhelmed { time: f64, pathogen_pop: f64 },
    TissueFailure { time: f64, pathogen_pop: f64 },
    ReserveDepleted { time: f64 },
    TCellActivated { time: f64 },
}

/// Full game state — serializable for save/load
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameState {
    // Simulation clock (game-seconds)
    pub time: f64,

    // Pathogen
    pub pathogen_pop: f64,
    pub pathogen_id: String,

    // Neutrophils (2-pool model)
    pub n_circulating: f64,
    pub n_at_site: f64,

    // Macrophages (tissue-resident)
    pub macrophages: f64,

    // Dendritic cells and adaptive immunity
    pub dc_at_site: f64,
    pub antigen_delivered: f64,
    pub t_cell_activated: bool,
    pub cd4_count: f64,
    pub cd8_count: f64,

    // Tissue
    pub tissue_integrity: f64,

    // Maternal antibodies
    pub maternal_ab: f64,

    // Bone marrow
    pub reserve: f64,

    // Outcome tracking
    pub outcome: Outcome,

    // Stats for display / logging
    pub total_kills: f64,
    pub peak_pathogen: f64,
    pub sign_flip_time: Option<f64>,
    /// Was pathogen growing last tick? Used to detect sign flips.
    pub pathogen_was_growing: bool,
    /// Net pathogen rate from last tick (for display)
    pub net_pathogen_rate: f64,
    /// Current kill rate per hour (for display)
    pub kill_rate_per_hour: f64,
    /// Current growth rate per hour (for display)
    pub growth_rate_per_hour: f64,
}

impl GameState {
    pub fn new_neonatal(config: &GameConfig, pathogen_id: &str, has_maternal_ab: bool) -> Self {
        Self::new_neonatal_with_tissue(config, pathogen_id, has_maternal_ab, 1.0)
    }

    pub fn new_neonatal_with_tissue(
        config: &GameConfig,
        pathogen_id: &str,
        has_maternal_ab: bool,
        tissue_integrity: f64,
    ) -> Self {
        let pathogen_config = &config.pathogens[pathogen_id];
        Self {
            time: 0.0,
            pathogen_pop: pathogen_config.initial_population,
            pathogen_id: pathogen_id.to_string(),
            n_circulating: 0.0,
            n_at_site: 0.0,
            macrophages: config.macrophage.resident_count,
            dc_at_site: 0.0,
            antigen_delivered: 0.0,
            t_cell_activated: false,
            cd4_count: 0.0,
            cd8_count: 0.0,
            tissue_integrity,
            maternal_ab: if has_maternal_ab {
                config.maternal_antibodies.initial_count
            } else {
                0.0
            },
            reserve: config.bone_marrow.reserve_max,
            outcome: Outcome::InProgress,
            total_kills: 0.0,
            peak_pathogen: pathogen_config.initial_population,
            sign_flip_time: None,
            pathogen_was_growing: true,
            net_pathogen_rate: 0.0,
            kill_rate_per_hour: 0.0,
            growth_rate_per_hour: 0.0,
        }
    }

    pub fn is_active(&self) -> bool {
        self.outcome == Outcome::InProgress
    }
}
