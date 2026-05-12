use std::io::{self, stdout};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::prelude::*;
use ratatui::widgets::*;

use cell_idle::engine::config::GameConfig;
use cell_idle::engine::log::{self, InfectionLogger};
use cell_idle::engine::simulation::tick;
use cell_idle::engine::state::*;

const SPEED_OPTIONS: &[f64] = &[0.0, 60.0, 120.0, 300.0];
const SPEED_LABELS: &[&str] = &["Paused", "1x", "2x", "5x"];

/// Neonatal infection progression: each entry is (pathogen_id, has_maternal_ab)
const NEONATAL_SEQUENCE: &[(&str, bool)] = &[
    ("gbs", true),              // 1: tutorial — GBS with maternal Ab
    ("gbs", false),             // 2: GBS without maternal Ab — much harder
    ("e_coli_neonatal", false), // 3: fast doubling, no Ab, high starting pop — final boss
];

pub fn run(config: GameConfig, initial_state: GameState, has_maternal_ab: bool) -> io::Result<()> {
    enable_raw_mode()?;
    stdout().execute(EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;

    let result = game_loop(&mut terminal, config, initial_state, has_maternal_ab);

    disable_raw_mode()?;
    stdout().execute(LeaveAlternateScreen)?;
    result
}

struct App {
    config: GameConfig,
    state: GameState,
    actions: PlayerActions,
    speed_index: usize,
    has_maternal_ab: bool,
    infection_index: usize,
    tissue_at_start: f64,
    quit: bool,
    message: Option<(String, Color)>,
    logger: InfectionLogger,
    log_saved: bool,
}

fn game_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    config: GameConfig,
    state: GameState,
    has_maternal_ab: bool,
) -> io::Result<()> {
    let pathogen_name = config.pathogens[&state.pathogen_id].display_name.clone();
    let logger = InfectionLogger::new(&state, &pathogen_name, has_maternal_ab);
    let state_tissue = state.tissue_integrity;

    let mut app = App {
        config,
        state,
        actions: PlayerActions {
            surge_level: 0.0,
            fever: false,
            inflammation: Inflammation::Low,
        },
        speed_index: 1,
        has_maternal_ab,
        infection_index: 0,
        tissue_at_start: state_tissue,
        quit: false,
        message: Some((
            format!(
                "GBS infection detected! Maternal antibodies: {}",
                if has_maternal_ab { "PRESENT" } else { "ABSENT" }
            ),
            Color::Yellow,
        )),
        logger,
        log_saved: false,
    };

    let tick_interval = Duration::from_millis(33);
    let mut last_tick = Instant::now();

    while !app.quit {
        terminal.draw(|f| draw(f, &app))?;

        let timeout = tick_interval.saturating_sub(last_tick.elapsed());
        if event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    handle_input(&mut app, key.code);
                }
            }
        }

        if last_tick.elapsed() >= tick_interval {
            if app.state.is_active() {
                let compression = SPEED_OPTIONS[app.speed_index];
                if compression > 0.0 {
                    let dt = compression / 30.0;
                    let (new_state, events) = tick(&app.state, &app.config, &app.actions, dt);

                    // Record to logger
                    app.logger.record_tick(&new_state, &app.actions, &events);

                    for event in &events {
                        match event {
                            GameEvent::SignFlip { .. } => {
                                app.message = Some((
                                    "SIGN FLIP -- kill rate exceeds growth!".into(),
                                    Color::Green,
                                ));
                            }
                            GameEvent::InfectionCleared {
                                tissue_integrity, ..
                            } => {
                                let next_hint = if app.infection_index + 1 < NEONATAL_SEQUENCE.len() {
                                    "  [N] next infection"
                                } else {
                                    ""
                                };
                                app.message = Some((
                                    format!(
                                        "INFECTION CLEARED! Tissue: {:.1}%{}  [R] restart  [Q] quit",
                                        tissue_integrity * 100.0,
                                        next_hint,
                                    ),
                                    Color::Green,
                                ));
                            }
                            GameEvent::Overwhelmed { .. } => {
                                app.message = Some((
                                    "OVERWHELMED -- pathogen population too large  [Q] quit  [R] restart".into(),
                                    Color::Red,
                                ));
                            }
                            GameEvent::TissueFailure { .. } => {
                                app.message = Some((
                                    "TISSUE FAILURE -- organ damage fatal  [Q] quit  [R] restart"
                                        .into(),
                                    Color::Red,
                                ));
                            }
                            GameEvent::ReserveDepleted { .. } => {
                                app.message =
                                    Some(("Bone marrow reserves depleted!".into(), Color::Yellow));
                            }
                        }
                    }

                    app.state = new_state;

                    // Save log when infection ends
                    if !app.state.is_active() && !app.log_saved {
                        let infection_log = app.logger.finish(&app.state);
                        match log::save_log(&infection_log) {
                            Ok(path) => {
                                // Append log path to message
                                if let Some((msg, color)) = &app.message {
                                    app.message = Some((
                                        format!("{msg}  Log: {path}"),
                                        *color,
                                    ));
                                }
                            }
                            Err(e) => {
                                eprintln!("Failed to save log: {e}");
                            }
                        }
                        app.log_saved = true;
                    }
                }
            }
            last_tick = Instant::now();
        }
    }

    Ok(())
}

fn start_infection_with_tissue(app: &mut App, index: usize, tissue: f64) {
    let (pathogen_id, has_mab) = NEONATAL_SEQUENCE[index];
    app.state = GameState::new_neonatal_with_tissue(&app.config, pathogen_id, has_mab, tissue);
    app.has_maternal_ab = has_mab;
    app.tissue_at_start = tissue;
    app.actions = PlayerActions {
        surge_level: 0.0,
        fever: false,
        inflammation: Inflammation::Low,
    };
    app.speed_index = 1;
    let pathogen_name = app.config.pathogens[pathogen_id].display_name.clone();
    app.logger = InfectionLogger::new(&app.state, &pathogen_name, has_mab);
    app.log_saved = false;
    let tissue_note = if tissue < 1.0 {
        format!("  Tissue: {:.0}%", tissue * 100.0)
    } else {
        String::new()
    };
    app.message = Some((
        format!(
            "{} infection! Maternal antibodies: {}  [{}/{}]{}",
            pathogen_name,
            if has_mab { "PRESENT" } else { "ABSENT" },
            index + 1,
            NEONATAL_SEQUENCE.len(),
            tissue_note,
        ),
        Color::Yellow,
    ));
}

fn handle_input(app: &mut App, key: KeyCode) {
    match key {
        KeyCode::Char('q') | KeyCode::Esc => app.quit = true,
        KeyCode::Char('r') if !app.state.is_active() => {
            // Restart current infection with original tissue
            start_infection_with_tissue(app, app.infection_index, app.tissue_at_start);
        }
        KeyCode::Char('n') if !app.state.is_active() && app.state.outcome == Outcome::Cleared => {
            if app.infection_index + 1 < NEONATAL_SEQUENCE.len() {
                app.infection_index += 1;
                // Carry tissue forward with between-infection healing
                let healed = app.state.tissue_integrity + app.config.tissue.healing_between_infections;
                let tissue = healed.min(1.0);
                start_infection_with_tissue(app, app.infection_index, tissue);
            }
        }
        KeyCode::Char(' ') => {
            if app.speed_index == 0 {
                app.speed_index = 1;
            } else {
                app.speed_index = 0;
            }
        }
        KeyCode::Char('+') | KeyCode::Char('=') => {
            if app.speed_index < SPEED_OPTIONS.len() - 1 {
                app.speed_index += 1;
            }
        }
        KeyCode::Char('-') => {
            if app.speed_index > 0 {
                app.speed_index -= 1;
            }
        }
        KeyCode::Up => {
            app.actions.surge_level =
                (app.actions.surge_level + 0.25).min(app.config.bone_marrow.max_surge_multiplier);
        }
        KeyCode::Down => {
            app.actions.surge_level = (app.actions.surge_level - 0.25).max(0.0);
        }
        KeyCode::Char('f') => {
            app.actions.fever = !app.actions.fever;
        }
        KeyCode::Char('i') => {
            app.actions.inflammation = match app.actions.inflammation {
                Inflammation::Low => Inflammation::Medium,
                Inflammation::Medium => Inflammation::High,
                Inflammation::High => Inflammation::Low,
            };
        }
        _ => {}
    }
}

fn make_bar<'a>(fraction: f64, width: usize, color: Color) -> Vec<Span<'a>> {
    let f = fraction.clamp(0.0, 1.0);
    let filled = (f * width as f64) as usize;
    let empty = width - filled;
    vec![
        Span::styled(
            "\u{2588}".repeat(filled),
            Style::default().fg(color),
        ),
        Span::styled(
            "\u{2591}".repeat(empty),
            Style::default().fg(Color::DarkGray),
        ),
    ]
}

fn draw(f: &mut Frame, app: &App) {
    let s = &app.state;
    let c = &app.config;

    let area = f.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(0)
        .constraints([
            Constraint::Length(3), // header
            Constraint::Length(4), // pathogen
            Constraint::Length(3), // tissue
            Constraint::Length(3), // maternal ab
            Constraint::Length(3), // bone marrow
            Constraint::Length(3), // neutrophils
            Constraint::Length(3), // macrophages
            Constraint::Length(3), // abilities
            Constraint::Length(3), // net rates
            Constraint::Length(2), // message
            Constraint::Min(0),   // spacer
        ])
        .split(area);

    // Header
    let hours = s.time / 3600.0;
    let h = hours as u32;
    let m = ((hours - h as f64) * 60.0) as u32;
    let header = Paragraph::new(Line::from(vec![
        Span::styled(
            " CELL IDLE ",
            Style::default().fg(Color::Yellow).bold(),
        ),
        Span::raw(format!("  Neonatal  {:02}:{:02}  ", h, m)),
        Span::styled(
            format!(" {} ", SPEED_LABELS[app.speed_index]),
            Style::default().fg(Color::Cyan),
        ),
    ]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    f.render_widget(header, chunks[0]);

    // Pathogen
    let pcfg = &c.pathogens[&s.pathogen_id];
    let pct_overwhelm = s.pathogen_pop / pcfg.overwhelm_threshold;
    let doubling_min = (f64::ln(2.0) / pcfg.replication_rate) / 60.0;

    let mut pathogen_spans: Vec<Span> = vec![
        Span::styled(" PATHOGEN ", Style::default().fg(Color::Red).bold()),
        Span::raw(format!(
            " {}  Pop: {}  ~{:.0}min doubling  ",
            pcfg.display_name,
            format_number(s.pathogen_pop),
            doubling_min
        )),
    ];
    pathogen_spans.extend(make_bar(pct_overwhelm, 20, Color::Red));
    pathogen_spans.push(Span::raw(format!(" {:.1}%", pct_overwhelm * 100.0)));

    let pathogen_widget = Paragraph::new(vec![
        Line::from(pathogen_spans),
    ])
    .block(Block::default().borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM).border_style(Style::default().fg(Color::DarkGray)));
    f.render_widget(pathogen_widget, chunks[1]);

    // Tissue integrity
    let ti = s.tissue_integrity;
    let ti_color = if ti > 0.6 {
        Color::Green
    } else if ti > 0.3 {
        Color::Yellow
    } else {
        Color::Red
    };
    let mut tissue_spans: Vec<Span> = vec![Span::raw(" Tissue Integrity  ")];
    tissue_spans.extend(make_bar(ti, 30, ti_color));
    tissue_spans.push(Span::styled(
        format!("  {:.1}%", ti * 100.0),
        Style::default().fg(ti_color),
    ));
    let tissue_widget = Paragraph::new(Line::from(tissue_spans))
        .block(Block::default().borders(Borders::LEFT | Borders::RIGHT).border_style(Style::default().fg(Color::DarkGray)));
    f.render_widget(tissue_widget, chunks[2]);

    // Maternal Ab
    let ab_pct = if c.maternal_antibodies.initial_count > 0.0 && app.has_maternal_ab {
        s.maternal_ab / c.maternal_antibodies.initial_count
    } else {
        0.0
    };
    let opsonized = s.maternal_ab > c.maternal_antibodies.opsonization_threshold;
    let mut ab_spans: Vec<Span> = vec![Span::raw(" Maternal Ab       ")];
    ab_spans.extend(make_bar(ab_pct, 30, Color::Cyan));
    ab_spans.push(Span::raw(format!("  {:.0}%  ", ab_pct * 100.0)));
    ab_spans.push(if opsonized {
        Span::styled("Opsonization: ACTIVE", Style::default().fg(Color::Cyan).bold())
    } else {
        Span::styled("Opsonization: inactive", Style::default().fg(Color::DarkGray))
    });
    let ab_widget = Paragraph::new(Line::from(ab_spans))
        .block(Block::default().borders(Borders::LEFT | Borders::RIGHT).border_style(Style::default().fg(Color::DarkGray)));
    f.render_widget(ab_widget, chunks[3]);

    // Bone marrow
    let reserve_pct = s.reserve / c.bone_marrow.reserve_max;
    let output = c.bone_marrow.baseline_output * app.actions.surge_level;
    let surge_pct = app.actions.surge_level / c.bone_marrow.max_surge_multiplier;

    let mut bm_spans: Vec<Span> = vec![
        Span::styled(" BONE MARROW ", Style::default().fg(Color::Magenta).bold()),
        Span::raw(format!(" {:.0}/sec  surge:", output)),
    ];
    bm_spans.extend(make_bar(surge_pct, 8, Color::Magenta));
    bm_spans.push(Span::raw(format!(" {:.1}x  reserve:", app.actions.surge_level)));
    bm_spans.extend(make_bar(reserve_pct, 8, Color::Magenta));
    bm_spans.push(Span::raw(format!(" {:.0}%", reserve_pct * 100.0)));
    let bm_widget = Paragraph::new(Line::from(bm_spans))
        .block(Block::default().borders(Borders::LEFT | Borders::RIGHT).border_style(Style::default().fg(Color::DarkGray)));
    f.render_widget(bm_widget, chunks[4]);

    // Neutrophils
    let arrival_mult = match app.actions.inflammation {
        Inflammation::Low => c.transit.inflammation_multiplier.low,
        Inflammation::Medium => c.transit.inflammation_multiplier.medium,
        Inflammation::High => c.transit.inflammation_multiplier.high,
    };
    let arrival_per_hr = s.n_circulating * c.transit.base_arrival_rate * arrival_mult;

    let neutrophil_widget = Paragraph::new(Line::from(vec![
        Span::styled(" NEUTROPHILS ", Style::default().fg(Color::Blue).bold()),
        Span::raw(format!(
            " Circulating: {}  At site: {}  Arriving: ~{}/hr",
            format_number(s.n_circulating),
            format_number(s.n_at_site),
            format_number(arrival_per_hr)
        )),
    ]))
    .block(Block::default().borders(Borders::LEFT | Borders::RIGHT).border_style(Style::default().fg(Color::DarkGray)));
    f.render_widget(neutrophil_widget, chunks[5]);

    // Macrophages
    let mac_pct = s.macrophages / c.macrophage.resident_count;
    let mac_kill_hr = if opsonized {
        c.macrophage.kill_rate_opsonized * s.macrophages
    } else {
        c.macrophage.kill_rate_base * s.macrophages
    };
    let mut mac_spans: Vec<Span> = vec![
        Span::styled(" MACROPHAGES ", Style::default().fg(Color::LightGreen).bold()),
        Span::raw(format!(" {:.0}  ", s.macrophages)),
    ];
    mac_spans.extend(make_bar(mac_pct, 10, Color::LightGreen));
    mac_spans.push(Span::raw(format!(
        "  Kill: {}/hr  Efferocytosis: {:.0}%",
        format_number(mac_kill_hr),
        (c.macrophage.efferocytosis_factor * mac_pct).min(1.0) * 100.0,
    )));
    let mac_widget = Paragraph::new(Line::from(mac_spans))
        .block(Block::default().borders(Borders::LEFT | Borders::RIGHT).border_style(Style::default().fg(Color::DarkGray)));
    f.render_widget(mac_widget, chunks[6]);

    // Abilities
    let fever_style = if app.actions.fever {
        Style::default().fg(Color::Red).bold()
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let infl_label = match app.actions.inflammation {
        Inflammation::Low => "LOW",
        Inflammation::Medium => "MEDIUM",
        Inflammation::High => "HIGH",
    };
    let infl_style = match app.actions.inflammation {
        Inflammation::Low => Style::default().fg(Color::DarkGray),
        Inflammation::Medium => Style::default().fg(Color::Yellow).bold(),
        Inflammation::High => Style::default().fg(Color::Red).bold(),
    };

    let abilities_widget = Paragraph::new(Line::from(vec![
        Span::raw(" [F]ever: "),
        Span::styled(if app.actions.fever { "ON " } else { "OFF" }, fever_style),
        Span::raw("  [I]nflammation: "),
        Span::styled(infl_label, infl_style),
        Span::raw("  [Up/Down] Surge  [+/-] Speed  [Space] Pause  [Q] Quit"),
    ]))
    .block(Block::default().borders(Borders::LEFT | Borders::RIGHT).border_style(Style::default().fg(Color::DarkGray)));
    f.render_widget(abilities_widget, chunks[7]);

    // Net rates
    let net = s.net_pathogen_rate;
    let (net_arrow, net_color) = if net > 0.0 {
        ("▲", Color::Red)
    } else {
        ("▼", Color::Green)
    };

    let rates_widget = Paragraph::new(Line::from(vec![
        Span::raw(format!(
            " Kill: {}/hr   Growth: {}/hr   NET: ",
            format_number(s.kill_rate_per_hour),
            format_number(s.growth_rate_per_hour),
        )),
        Span::styled(
            format!("{} {}/hr", net_arrow, format_number(net.abs())),
            Style::default().fg(net_color).bold(),
        ),
    ]))
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    f.render_widget(rates_widget, chunks[8]);

    // Message
    if let Some((msg, color)) = &app.message {
        let msg_widget = Paragraph::new(Span::styled(
            format!(" {msg}"),
            Style::default().fg(*color).bold(),
        ));
        f.render_widget(msg_widget, chunks[9]);
    }
}

fn format_number(n: f64) -> String {
    let n_abs = n.abs();
    if n_abs < 1.0 {
        format!("{:.2}", n)
    } else if n_abs < 1_000.0 {
        format!("{:.0}", n)
    } else if n_abs < 1_000_000.0 {
        format!("{:.1}K", n / 1_000.0)
    } else if n_abs < 1_000_000_000.0 {
        format!("{:.2}M", n / 1_000_000.0)
    } else {
        format!("{:.2e}", n)
    }
}