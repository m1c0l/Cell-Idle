use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameConfig {
    pub time: TimeConfig,
    pub bone_marrow: BoneMarrowConfig,
    pub transit: TransitConfig,
    pub neutrophil: NeutrophilConfig,
    pub macrophage: MacrophageConfig,
    pub tissue: TissueConfig,
    pub fever: FeverConfig,
    pub inflammation: InflammationConfig,
    pub maternal_antibodies: MaternalAbConfig,
    pub pathogens: HashMap<String, PathogenConfig>,
    pub encounters: EncounterConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeConfig {
    pub default_compression: f64,
    pub speed_options: Vec<f64>,
    pub tick_rate: u32,
    pub dt_per_tick: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoneMarrowConfig {
    pub baseline_output: f64,
    pub max_surge_multiplier: f64,
    pub reserve_max: f64,
    pub reserve_regen_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitConfig {
    pub base_arrival_rate: f64,
    pub inflammation_multiplier: InflammationMultipliers,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InflammationMultipliers {
    pub low: f64,
    pub medium: f64,
    pub high: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeutrophilConfig {
    pub lifespan_seconds: f64,
    pub kill_rate_base: f64,
    pub kill_rate_opsonized: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacrophageConfig {
    pub resident_count: f64,
    pub kill_rate_base: f64,
    pub kill_rate_opsonized: f64,
    pub kill_damage: f64,
    pub replenish_rate: f64,
    pub efferocytosis_factor: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TissueConfig {
    pub pathogen_damage_rate: f64,
    pub neutrophil_site_damage_rate: f64,
    pub neutrophil_kill_damage: f64,
    pub healing_rate: f64,
    pub healing_between_infections: f64,
    pub overwhelm_threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeverConfig {
    pub immune_multiplier: f64,
    pub pathogen_multiplier: f64,
    pub damage_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InflammationConfig {
    pub base_damage: f64,
    pub tissue_multiplier: InflammationMultipliers,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaternalAbConfig {
    pub initial_count: f64,
    pub halflife_days: f64,
    pub opsonization_threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathogenConfig {
    pub display_name: String,
    pub initial_population: f64,
    pub replication_rate: f64,
    pub overwhelm_threshold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncounterConfig {
    pub first_infection: FirstInfectionConfig,
    pub rest_period_hours: f64,
    pub max_concurrent: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirstInfectionConfig {
    pub pathogen: String,
    pub delay_hours: f64,
    pub maternal_ab_chance: f64,
}

impl GameConfig {
    pub fn load_from_str(yaml: &str) -> Result<Self, serde_yaml::Error> {
        serde_yaml::from_str(yaml)
    }

    pub fn load_from_file(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let contents = std::fs::read_to_string(path)?;
        Ok(Self::load_from_str(&contents)?)
    }
}
