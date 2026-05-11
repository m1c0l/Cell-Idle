mod terminal;

use cell_idle::engine::config::GameConfig;
use cell_idle::engine::state::GameState;

fn main() {
    let config = GameConfig::load_from_file("config/game_data.yaml")
        .expect("Failed to load game_data.yaml");

    // First infection: GBS, 70% chance of maternal Ab
    let has_maternal_ab = rand_bool(config.encounters.first_infection.maternal_ab_chance);
    let state = GameState::new_neonatal(&config, "gbs", has_maternal_ab);

    if let Err(e) = terminal::run(config, state, has_maternal_ab) {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

/// Simple deterministic-ish coin flip based on system time
fn rand_bool(probability: f64) -> bool {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    (nanos as f64 / u32::MAX as f64) < probability
}
