mod terminal;

use cell_idle::engine::config::GameConfig;
use cell_idle::engine::state::GameState;

fn main() {
    let config = GameConfig::load_from_file("config/game_data.yaml")
        .expect("Failed to load game_data.yaml");

    // First infection: GBS with maternal Ab (tutorial)
    let state = GameState::new_neonatal(&config, "gbs", true);

    if let Err(e) = terminal::run(config, state, true) {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
