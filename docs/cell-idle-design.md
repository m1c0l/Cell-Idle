# Cell Idle — Game Design Document

## Purpose

An incremental/idle game that teaches real immunology through gameplay. The player controls the human immune system across a full lifespan — from a vulnerable neonate relying on maternal antibodies to an elderly host managing immunosenescence. Infections grow exponentially. The immune system has a startup delay. The player allocates limited bone marrow output, manages the tradeoff between pathogen clearance and collateral tissue damage, and builds immunological memory that makes re-encounters trivially easy.

Every mechanic maps to real biology. A player who finishes the game has genuine intuition for how the immune system works, why vaccines work, why immunodeficiency is dangerous, and why the immune system sometimes kills the host. They learn this not from text, but because the mechanics demanded it.

---

## Technical architecture

Built in Rust. The game engine is a pure-logic library with no I/O, compiled to both native and WASM:

```
cell-idle/
├── config/
│   └── game_data.yaml              # All rates, costs, thresholds, unlock conditions
├── src/
│   ├── lib.rs                       # Crate root (engine)
│   ├── main.rs                      # Binary entry point
│   ├── terminal.rs                  # ratatui-based TUI
│   └── engine/
│       ├── mod.rs
│       ├── config.rs                # Deserialize game_data.yaml
│       ├── state.rs                 # Game state, enums, events (serde-serializable)
│       ├── simulation.rs            # ODE system, tick update
│       └── log.rs                   # Infection logging (JSON per run)
├── tests/
│   ├── unit_tests.rs                # 35 fast, deterministic tests
│   └── functional_tests.rs          # 13 full infection scenarios
├── logs/                            # JSON infection logs (gitignored)
└── docs/
    ├── cell-idle-design.md
    ├── cell-idle-testing.md
    └── cell-idle-issues.md
```

The engine exposes `tick(state, dt, player_actions) -> (new_state, events)`. Both frontends call that. The engine never prints, never touches display, never does I/O.

`game_data.yaml` holds all tunable parameters. Both Rust (via serde) and JS (via js-yaml) read the same file.

Full testing plan in `cell-idle-testing.md`.
Issue tracker in `cell-idle-issues.md`.

---

## MVP: Neonatal Stage

The first playable build. Scope:
- Neonatal life stage only
- Bacteria only (GBS, E. coli, Staph. aureus)
- Neutrophils + tissue-resident macrophages (no dendritic cells, T/B cells)
- Maternal antibodies (opsonization boost, decaying)
- Bone marrow output with surge and reserve depletion
- Fever and inflammation abilities
- Tissue integrity with pathogen damage, immune collateral damage, and healing
- Tissue carries between infections with between-infection healing
- 4-infection progression sequence with increasing difficulty
- Two lose conditions (overwhelmed, tissue failure)
- Win condition (pathogen population < 1)
- No lymph node, no adaptive immunity, no memory, no prestige

### Time compression

1 wall-second = 60 game-seconds (1 real minute = 1 game hour). Adjustable by the player via speed controls (1x, 2x, 5x, pause). A 10-hour neonatal GBS infection plays out in ~10 minutes at default speed.

```yaml
time:
  default_compression: 60        # game-seconds per wall-second
  speed_options: [1, 60, 120, 300]  # pause, normal, 2x, 5x
  tick_rate: 30                  # engine ticks per wall-second
  dt_per_tick: 2.0               # game-seconds per tick at 1x speed (60/30)
```

### Cell transit model (2-pool)

Neutrophils exist in two pools:

```
Bone marrow → [Circulating pool] → [At-site pool] → death/consumption
                                 ↑
                        transfer rate scaled by inflammation
```

- **Circulating**: newly produced cells in the bloodstream. Don't kill, don't take damage.
- **At-site**: cells that have arrived at the infection. Kill pathogens, cause collateral damage, die after lifespan.

Transfer per tick:
```
cells_arriving = circulating * arrival_rate * inflammation_multiplier * dt
```

This creates the early-infection delay (no cells at site yet) and makes inflammation mechanically important as a "get cells there faster" lever, not just a damage knob.

```yaml
transit:
  base_arrival_rate: 0.2         # fraction of circulating pool arriving per game-hour
  inflammation_arrival_multiplier:
    low: 1.0
    medium: 3.0
    high: 8.0
```

At base rate with 500 circulating neutrophils: 100/hr arrive at site.
At HIGH inflammation: 800/hr arrive. The site fills up fast but tissue damage from inflammation also spikes.

### Tissue integrity (fixed)

The original design had negligible immune collateral damage (~0.08%/hr) vs dominant pathogen damage (~23%/hr at P=2.3e7). This broke the core tension — there was never a reason to restrain immune output.

Fixed model: neutrophils cause passive tissue damage just by being present at the infection site (reactive oxygen species, degranulation), not only per kill. This means over-supplying neutrophils is actively harmful even when there's nothing left to kill.

```
dH/dt = -pathogen_damage_rate * P                              (pathogen destroying tissue)
        - neutrophil_site_damage_rate * N_at_site              (neutrophil collateral, passive)
        - neutrophil_kill_damage * kills_this_tick             (additional per-kill damage)
        - fever_damage_rate * fever_active                     (fever stress)
        - inflammation_tissue_multiplier * base_inflammation   (inflammation damage)
        + healing_rate * (1.0 - H)                             (regeneration)
```

Damage rates tuned so that at the critical mid-infection point (P ~10,000-50,000, N_at_site ~2,000-4,000), pathogen and neutrophil damage are comparable:

```yaml
tissue:
  pathogen_damage_rate: 0.00001    # per pathogen per game-hour (%/hr = rate * P)
  neutrophil_site_damage_rate: 0.001   # per neutrophil at site per game-hour (ROS/NETosis)
  neutrophil_kill_damage: 0.0005   # per successful kill (degranulation bystander damage)
  healing_rate: 0.01               # per game-hour, proportional to (1 - H)
  healing_between_infections: 0.05 # 5% heal between infections
```

Macrophage efferocytosis reduces neutrophil passive damage by up to 50% (at full resident count), representing cleanup of necrotic neutrophil debris.

**Verification at key moments:**

P = 1,000 (early infection), N_at_site = 500, full macrophages (50% efferocytosis):
- Pathogen damage: 0.00001 * 1000 = 0.01%/hr
- Neutrophil passive: 0.001 * 500 * 0.5 (efferocytosis) = 0.25%/hr
- Neutrophil kills (~500/hr with opsonization): 0.0005 * 500 = 0.25%/hr
- Macrophage kills (~400/hr opsonized): 0.00005 * 400 = 0.02%/hr
- Healing (at 95% integrity): 0.01 * 0.05 = 0.05%/hr
- NET: ~0.48%/hr loss. Noticeable — the player sees neutrophil cost early.

P = 50,000 (mid infection), N_at_site = 3,000:
- Pathogen damage: 0.5%/hr
- Neutrophil passive: 0.001 * 3000 * 0.5 = 1.5%/hr
- Neutrophil kills (~3,000/hr): 0.0005 * 3000 = 1.5%/hr
- Healing (at 80%): 0.01 * 0.2 = 0.2%/hr
- NET: ~3.3%/hr loss. Aggressive. The tradeoff is very real at this scale.

Tissue carries between infections with 5% healing between rounds. Over a 4-infection sequence, cumulative tissue cost from aggressive play creates real pressure by infections 3-4.

### Bone marrow reserve (specified)

```yaml
bone_marrow:
  neonatal:
    baseline_output: 8             # cells per game-second
    max_surge_multiplier: 3        # can surge to 24/sec
    reserve_max: 460800            # 8 hours at max surge (surplus 16/sec * 3600 * 8)
    reserve_regen_rate: 19200      # per game-hour → full regen in 24 game-hours
    # During surge: reserve depletes at (current_output - baseline) units per game-second
    # At max surge (3x = 24/sec): surplus = 16/sec → reserve lasts 460800/16 = 28800 sec = 8 game-hours
```

The player sees a "Reserve: 72%" bar. When it hits 0%, output drops to baseline and cannot surge. The reserve regenerates slowly, so burning it early means no surge later.

Surge is controlled by the player: a slider from 1x to 3x (neonatal max). Higher surge = faster neutrophil production = faster reserve depletion.

### Infection progression (neonatal MVP)

Fixed 4-infection sequence with increasing difficulty:

| # | Pathogen | Maternal Ab | Starting pop | Notes |
|---|----------|------------|-------------|-------|
| 1 | GBS | Yes | 100 | Tutorial — opsonized macrophages + neutrophils clear easily |
| 2 | GBS | No | 100 | Same pathogen, no Ab — much harder without opsonization |
| 3 | E. coli | No | 500 | Faster doubling (15min), higher starting pop |
| 4 | Staph. aureus | No | 1000 | Highest starting pop, requires full toolkit |

Between infections:
- Tissue carries over with 5% between-infection healing
- Bone marrow reserve resets to full
- Neutrophil pools reset (new infection site)
- Player presses [N] to advance, [R] to retry current infection

### Neonatal MVP simulation engine

Stripped-down ODE system for the MVP. No adaptive immunity, no lymph node.

```
State variables:
  P                  pathogen population (f64)
  N_circulating      neutrophils in bloodstream (f64)
  N_at_site          neutrophils at infection site (f64)
  Mac                macrophages at site (f64, tissue-resident)
  H                  tissue integrity, 0.0 to 1.0 (f64)
  M_ab               maternal antibody count (f64)
  R                  bone marrow reserve (f64)

Player controls:
  surge_level        0.0 to max_surge_multiplier (f64, default 0)
  fever              bool
  inflammation       enum { Low, Medium, High }

Per tick (dt in game-seconds):

  # Bone marrow production
  current_output = baseline * surge_level
  reserve_drain = (current_output - baseline) * dt
  if R > 0:
    R -= reserve_drain
    R = max(R, 0)
  else:
    current_output = baseline   # can't surge without reserve

  N_circulating += current_output * dt

  # Transit to site
  arrival = N_circulating * (arrival_rate / 3600) * inflammation_arrival_mult * dt
  N_circulating -= arrival
  N_at_site += arrival

  # Opsonization check
  opsonized = M_ab > OPSONIZATION_THRESHOLD

  # Macrophage killing (clean phagocytosis, minimal collateral)
  mac_kill_rate = if opsonized { mac_kill_opsonized } else { mac_kill_base }
  if fever { mac_kill_rate *= fever_immune_multiplier }
  mac_kills = min(mac_kill_rate * Mac * dt / 3600, P)
  P -= mac_kills

  # Neutrophil killing (effective but causes collateral damage)
  kill_rate = if opsonized { kill_rate_opsonized } else { kill_rate_base }
  if fever { kill_rate *= fever_immune_multiplier }
  kills = min(kill_rate * N_at_site * dt / 3600, P)
  P -= kills

  # Pathogen growth
  growth_rate = replication_rate
  if fever { growth_rate *= fever_pathogen_multiplier }
  P += growth_rate * P * dt
  P = max(P, 0)

  # Neutrophil death (lifespan)
  N_at_site -= N_at_site * (dt / lifespan_seconds)

  # Macrophage replenishment (slow return toward resident count)
  mac_deficit = resident_count - Mac
  if mac_deficit > 0:
    Mac += replenish_rate * mac_deficit * dt / 3600

  # Maternal antibody decay
  M_ab *= exp(-ln(2) / (halflife_days * 86400) * dt)

  # Tissue integrity
  pathogen_dmg = pathogen_damage_rate * P * dt / 3600
  efferocytosis = min(efferocytosis_factor * Mac / resident_count, 1.0)
  neutrophil_passive_dmg = neutrophil_site_damage_rate * N_at_site * (1 - efferocytosis) * dt / 3600
  neutrophil_kill_dmg = neutrophil_kill_damage * kills
  mac_kill_dmg = mac_kill_damage * mac_kills
  fever_dmg = if fever { fever_damage_rate * dt } else { 0 }
  inflammation_dmg = inflammation_tissue_mult * base_inflammation_damage * dt / 3600
  healing = healing_rate * (1.0 - H) * dt / 3600
  H -= pathogen_dmg + neutrophil_passive_dmg + neutrophil_kill_dmg + mac_kill_dmg + fever_dmg + inflammation_dmg
  H += healing
  H = clamp(H, 0.0, 1.0)

  # Reserve regeneration
  R += reserve_regen_rate / 3600 * dt
  R = min(R, reserve_max)

  # Win/lose checks
  if P < 1.0 → Cleared
  if P > overwhelm_threshold → Overwhelmed
  if H <= 0.0 → TissueFailure
```

### Neonatal MVP display (ratatui)

Simplified from the full display — only shows what exists in the MVP:

```
╔══════════════════════════════════════════════════════════════════════╗
║  CELL IDLE                     Neonatal · Hour 4:30   Speed: 1x    ║
╠══════════════════════════════════════════════════════════════════════╣
║                                                                    ║
║  PATHOGEN: Group B Streptococcus                                   ║
║  Population: 2,340       ▲ doubling every 20min                    ║
║  ██░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░  2% to overwhelm             ║
║                                                                    ║
║  TISSUE INTEGRITY                                                  ║
║  ██████████████████████████████████░░  93%                         ║
║                                                                    ║
║  MATERNAL ANTIBODIES                                               ║
║  ████████████████████████████████████  98%  Opsonization: ACTIVE   ║
║                                                                    ║
║  ── BONE MARROW ───────────────────────────────────────────────── ║
║  Output: 12/sec  [surge: ██████░░░░ 1.5x]     Reserve: ████ 89%   ║
║                                                                    ║
║  ── NEUTROPHILS ───────────────────────────────────────────────── ║
║  Circulating:  1,800     At site:    620     Arriving: ~180/hr     ║
║                                                                    ║
║  ── MACROPHAGES ───────────────────────────────────────────────── ║
║  50  ██████████  Kill: 400/hr  Efferocytosis: 50%                  ║
║                                                                    ║
║  ── ABILITIES ─────────────────────────────────────────────────── ║
║  [F] Fever: OFF   [I] Inflammation: LOW   [Up/Down] Surge         ║
║                                                                    ║
║  Kill rate: 3,500/hr   Growth: 3,600/hr   NET: ▲ +100/hr          ║
╚══════════════════════════════════════════════════════════════════════╝
```

---

## Core concept

Pathogens invade and replicate exponentially. The immune system has a startup delay — innate immunity buys time, adaptive immunity takes days to activate but then produces massive numbers of targeted cells. The fundamental tension: survive the early phase, turn the tide, clear the infection before the host is overwhelmed or destroyed by collateral damage.

This tension isn't manufactured game design. It's how real infections work.

---

## Resources

### Bone marrow output (primary resource)

All immune cells originate from hematopoietic stem cells in the bone marrow. The player has a finite production rate (cells/sec) allocated across cell types via sliders.

```
Bone marrow output: 12 cells/sec
├── Neutrophils:       8/sec  [========----------]  (slider)
├── Dendritic cells:   2/sec  [==----------------]  (slider)
├── T cell precursors: 1/sec  [=-----------------]  (slider)
└── B cell precursors: 1/sec  [=-----------------]  (slider)
```

The core ongoing decision: what to produce with limited capacity. More neutrophils = survive early but slower adaptive ramp. More dendritic cells = faster adaptive activation but weaker immediate defense.

Upgrades increase total output. Allocation is always the player's choice.

**Bone marrow reserve**: the marrow can temporarily surge production above baseline (3-10x depending on life stage), but the reserve depletes over hours. Neonates have a shallow reserve (~8 hours at max surge). Adults can sustain a surge for days. This creates urgency in the neonatal stage and breathing room in adulthood.

**Biology**: bone marrow output is genuinely limited (~100 billion cells/day in a real human, but finite). During infection, the body shifts production toward white blood cells (which is why your WBC count rises when you're sick). The reserve depletion is real — neonates can genuinely exhaust their neutrophil reserves during severe sepsis, and this is a clinical cause of death.

### Tissue integrity (health bar)

Starts at 100%. Decreases from:
- Pathogen damage (direct — pathogens destroying host cells)
- Immune collateral damage (neutrophil toxicity, cytotoxic T cells killing infected host cells, inflammation)

Slowly regenerates when damage sources are removed.

If pathogen population hits threshold: overwhelmed (lose).
If tissue integrity hits 0%: organ failure (lose).

Two different ways to lose. The player must balance aggression against self-harm.

**Biology**: sepsis kills via pathogen overload. Cytokine storms, autoimmune flares, and transplant rejection kill via immune overreaction. The immune system is a weapon — it can misfire.

---

## The lymph node

The lymph node is a physical location in the game where adaptive immunity is activated. It is not abstracted away — it has throughput, matchmaking mechanics, and upgradeable sub-structures.

### Why it exists as a mechanic

Naive T and B cells don't patrol the body looking for pathogens. They circulate through lymph nodes. Dendritic cells migrate FROM the infection site TO the lymph node carrying antigen fragments. The matchmaking happens there. The delay in adaptive activation isn't arbitrary — it's because finding the right naive cell (1-in-a-million) takes time.

### Matchmaking

The lymph node screens naive T cells at a finite throughput rate. Each cell that passes through has a small probability of recognizing the current pathogen's antigen. More dendritic cells delivering antigen = higher match probability per cell screened.

```yaml
lymph_node:
  base_throughput: 500           # naive cells screened per game-hour
  base_match_probability: 1e-6  # per naive cell per antigen
  dc_quality_multiplier: 1.0    # scales with DC count
```

This makes the activation delay feel *mechanical* rather than arbitrary. The player understands it's slow because finding 1-in-a-million takes time, and they have specific levers to speed it up:
- More dendritic cells → better antigen quality → higher match probability
- Lymph node upgrades → higher throughput
- Larger naive repertoire (childhood) → more candidates

### Germinal centers

Once B cells are activated, germinal centers form inside the lymph node. This is where affinity maturation happens — visible as a sub-process the player can watch.

```
LYMPH NODE (Level 2)
├── T cell zone: throughput 800/hr, match prob 0.0003%
├── B cell zone: throughput 400/hr
└── Germinal center: affinity maturation
    └── Status: active (cycle 3/8, current affinity 12x)
```

Each germinal center cycle (a few in-game hours): B cells mutate their antibody genes randomly, the ones that bind better are selected, the rest die. Antibody affinity multiplier increases each cycle: 1x → 3x → 9x → 27x → ...

### Lymph node swelling

When dendritic cells flood a lymph node with antigen, it physically swells (more cells accumulating, rapid proliferation). The player sees throughput temporarily increase during active infection. This is why you get swollen glands when you're sick — and now the player understands the mechanism.

**Biology**: lymph nodes are the organized meeting points of the immune system. They're structured with distinct T cell zones and B cell zones. Germinal centers form transiently during immune responses and are where some of the fastest evolution on Earth occurs — somatic hypermutation produces antibody variants, and Darwinian selection retains the best binders, all within days.

---

## Cell types and unlock progression

Mechanics are drip-fed, not dumped on the player. Each unlock is motivated by hitting a wall that the new mechanic solves.

### Phase 1: Innate only

Available from the start.

**Neutrophils**
- Fast to produce, cheap, short-lived (die after ~24 in-game hours at infection site)
- Kill pathogens by engulfing them (phagocytosis)
- Good damage output but sloppy — contribute to tissue damage via reactive oxygen species
- Kill rate boosted ~5x when pathogens are opsonized (coated with antibodies)
- The starter unit

**Biology**: neutrophils are the most abundant white blood cell (~60% of WBCs). First responders — arrive at infection sites within minutes. Short-lived and destructive to surrounding tissue. Pus is mostly dead neutrophils.

**Wall**: stronger pathogens replicate faster than neutrophils alone can kill. The player needs something more powerful.

### Phase 2: Antigen presentation (the bridge)

Unlocked after surviving N infections with innate alone, or after first "barely survived" infection.

**Macrophages** (implemented in neonatal MVP as combat-only; antigen generation deferred to Phase 2)
- Tissue-resident: 50 present at birth, no transit delay
- Kill via clean phagocytosis — 10x less tissue damage per kill than neutrophils
- Kill rate boosted by opsonization (2→8/hr per cell)
- Efferocytosis: clear necrotic neutrophil debris, reducing neutrophil passive tissue damage by up to 50%
- Slowly replenish toward resident count (10% of deficit per hour)
- In Phase 2: also generate antigen signal when killing, becoming dual combat + resource generator

**Dendritic cells**
- Don't kill pathogens at all
- Collect antigen from the infection site and migrate to the lymph node
- Generate antigen signal at a much higher rate than macrophages
- Pure investment unit — spending bone marrow output on something that doesn't fight, in exchange for faster adaptive activation via improved lymph node matchmaking

**Biology**: dendritic cells are professional antigen-presenting cells. Their entire job is to sample the environment, pick up pathogen fragments, migrate to the nearest lymph node, and show those fragments to T cells. Without them, the adaptive immune system never "learns" what it's fighting.

**Player experience**: the first time you allocate production to dendritic cells and see lymph node match probability climbing, leading to T cell activation, you understand WHY dendritic cells exist — because you needed them.

### Phase 3: T cells and clonal expansion

Unlocked when the lymph node successfully matches a naive T cell to the current pathogen's antigen.

**Naive T cells**
- Produced slowly from bone marrow precursors via the thymus
- Circulate through lymph nodes. Activation depends on lymph node matchmaking (not a timer or threshold bar).

**Activated T cells → Clonal expansion**
- The matched T cell begins dividing: doubling every ~8 in-game hours.
- 1 → 2 → 4 → 8 → ... → ~10,000 over 5 in-game days.
- This is the first "big numbers" moment. A single cell explodes into an army.

**Effector T cell subtypes** (auto-differentiate from expanded clone):
- **CD8+ Cytotoxic T cells**: directly kill pathogen-infected host cells. High kill rate, but each kill costs tissue integrity (you're destroying your own cells to eliminate the pathogen inside).
- **CD4+ Helper T cells**: don't kill directly. Multiply the effectiveness of everything else — neutrophils kill faster, B cells activate sooner, macrophages are more aggressive. A global multiplier.

**Biology**: clonal expansion is one of the most remarkable processes in the body. A single T cell undergoes 13-14 rounds of cell division in ~5 days to produce ~10,000 genetically identical effector cells. At peak response, pathogen-specific T cells can go from 1-in-a-million to 10-50% of all circulating T cells.

### Phase 4: B cells and antibodies

Unlocked when CD4+ helper T cells are available (real dependency).

**B cells**
- Require CD4+ helper T cell signal to activate (this is why helpers must come first)
- Once activated: clonal expansion (same as T cells)
- Enter germinal centers in the lymph node for affinity maturation
- Differentiate into plasma cells

**Plasma cells**
- Antibody factories. Each produces ~2,000 antibodies per second (real number).
- With 10,000 plasma cells: 20 million antibodies/sec. Numbers go vertical.

**Antibodies** (the product, not a cell type):
- Neutralize: block pathogen from infecting new cells (reduce pathogen replication rate)
- Opsonize: coat pathogen, marking it for ~5x faster phagocytosis by neutrophils/macrophages
- Don't cause tissue damage (unlike cytotoxic T cells)
- Only work on extracellular pathogens — can't reach a virus hiding inside a cell

**Affinity maturation** (passive, runs in germinal centers):
- Antibody effectiveness improves automatically: 1x → 3x → 9x → ... over the course of germinal center cycles
- On re-infection (with memory), starts at the high-affinity level from last time
- Player sees the germinal center cycling in the lymph node display

**Biology**: affinity maturation is evolution in miniature, happening inside your body in real time. B cells with slightly better antibodies get more survival signals, divide more, and outcompete weaker variants. Antibody quality improves 10-100x over weeks.

---

## Active abilities

Discrete player decisions, not passive systems. Unlocked gradually.

### Fever

- Toggle on/off
- Effect: multiplies all immune cell activity (1.5x), slows pathogen replication (0.7x)
- Cost: steady tissue damage while active
- Decision: use early to buy time, but burns tissue integrity you may need later

**Biology**: fever is an active immune strategy, not a malfunction. Elevated temperature enhances phagocytosis, increases T cell proliferation, and impairs growth of many pathogens. But sustained high fever damages proteins and stresses organs.

### Inflammation

- Adjustable level: LOW / MEDIUM / HIGH
- Increases immune cell arrival rate at infection site (higher levels recruit more cells faster)
- Also increases tissue damage rate
- HIGH risks tipping into a cytokine storm (positive feedback loop where inflammation causes damage which causes more inflammation)

**Biology**: the cardinal signs — redness, heat, swelling, pain — are all functional. But runaway inflammation (cytokine storm) is what kills in severe COVID, sepsis, and some autoimmune diseases.

---

## Pathogen types

Each type introduces a new mechanic and requires a different strategy. Unlocked sequentially.

### Bacteria (starter)

- Extracellular: replicate freely in tissue/blood
- Killed by neutrophils (phagocytosis) and antibodies (opsonization + neutralization)
- Straightforward: produce enough immune cells, overwhelm the bacteria
- Teaches: basic resource allocation, bone marrow management
- First pathogen faced: Group B Streptococcus (GBS) in neonatal stage

### Viruses (second unlock)

- Intracellular: infect host cells and replicate inside them
- Free virus particles can be neutralized by antibodies, BUT infected cells are invisible to antibodies
- Must use CD8+ cytotoxic T cells to kill infected cells
- Each infected cell killed = tissue damage (you're destroying your own cells)
- Creates the core strategic dilemma: aggressive killing clears the virus fast but shreds the tissue
- Teaches: why the adaptive immune system has two arms (antibodies for extracellular, T cells for intracellular), why viral infections cause tissue damage

### Chronic/evasive pathogens (third unlock)

- Slow-growing but hard to clear
- Evasion mechanics: hide inside macrophages (TB), mutate surface proteins to escape antibodies (flu/HIV), suppress T cell function
- Require sustained, long-term immune responses
- Teach: immune evasion, why some infections persist, antigenic variation

### Cancer (endgame)

- Not an infection — your own cells with broken growth control
- Tumor grows exponentially but starts from a single mutant cell
- Immune system must distinguish "self that's broken" from "self that's normal"
- Tumor can evolve immune evasion: downregulate MHC (become invisible to T cells), express PD-L1 (checkpoint that tells T cells to stand down)
- Unlocks immunotherapy upgrades:
  - **Checkpoint inhibitors**: block PD-1/PD-L1, unleash T cells (but increases autoimmune tissue damage)
  - **CAR-T cells**: engineered T cells with synthetic receptors — expensive, powerful, specific
- Teaches: cancer immunology, why immunotherapy is revolutionary, why it has side effects

---

## Life stage progression (prestige 2)

The game follows one immune system across a full human lifespan. Each life stage has genuinely different mechanics, not just bigger numbers. The player progresses through stages by accumulating enough total pathogen clearances and memory diversity within the current stage.

Transitioning to the next stage:
- Resets all active cells and memory
- Carries over permanent upgrades purchased with prestige currency
- Carries over unlocked mechanics and pathogen types
- Applies the new stage's parameter set

### Neonatal (starting state)

The tutorial. The immune system is functional but untrained and fragile.

**Unique mechanics**:
- **Maternal antibodies**: if the mother had immunity to the incoming pathogen, the baby starts with a bank of ~1e10 pre-made IgG antibodies. High-affinity, already functional. They opsonize pathogens, boosting neutrophil kill rate ~5x. But they decay with a half-life of ~21 days and no new ones are produced. A temporary safety net on a timer.
- **Shallow bone marrow reserve**: can surge production only ~3x above baseline, and reserves deplete after ~8 hours of max surge. Adults can sustain 10x surges for days. This means the neonatal player can run out of neutrophils mid-infection.
- **Immature dendritic cells**: antigen presentation is weaker (~60% of adult quality). Lymph node matchmaking is slower.
- **Full naive repertoire**: actually has a high diversity of naive T cells (thymus is active), but no memory at all.

**First infection: Group B Streptococcus (GBS)**

A common real neonatal pathogen. The baby encounters it during birth.

Starting conditions:
```yaml
gbs:
  initial_population: 100
  replication_rate: 0.000578  # ln(2)/1200 — 20min doubling
  overwhelm_threshold: 1e8
```

With maternal antibodies (tutorial, infection 1):
```
t=0:     Bacteria: 1e2    Macrophages: 50 (opsonized, 400 kills/hr)
         Surge defaults to 0x — player must increase to produce neutrophils
t=4min:  SIGN FLIP        Macrophages + early neutrophils overtake growth
t=15min: Cleared.         Tissue integrity: ~98%
```

Without maternal antibodies (infection 2):
```
t=0:     Bacteria: 1e2    Macrophages: 50 (base rate, 100 kills/hr)
         20min doubling → growth outpaces macrophages alone at this pop
t=5-10m: Bacteria climbing. Player must surge + use fever/inflammation.
t=15-20m: SIGN FLIP if player responded promptly
t=30-45m: Cleared. Tissue integrity: ~85-90% depending on strategy.
```

The difference between these two scenarios teaches why maternal antibodies matter — not through text, but through the experience of needing them.

**Biology**: ~1 in 2,000 newborns gets invasive GBS disease. Maternal GBS antibody status determines severity. This is why pregnant women are screened for GBS colonization and given intrapartum antibiotics.

### Childhood (first transition)

The expansion phase. The immune system is at its most generative.

**Unique mechanics**:
- **Peak thymic output**: the thymus (where T cells mature) is largest relative to body size. More naive T cell diversity = better lymph node matchmaking probability. This is the highest it will ever be.
- **Rapid memory accumulation**: every infection is a first encounter. Memory bank grows fast.
- **Deeper bone marrow reserve**: can sustain surges much longer than neonatal.
- **Immune tolerance window**: the immune system is actively learning what is "self" vs "foreign." A new risk axis — if tolerance calibration goes wrong (random event or consequence of aggressive immune activation), the player acquires a permanent autoimmune vulnerability that persists into adulthood. Risk/reward: aggressive responses clear pathogens faster but increase autoimmune risk.
- **No maternal antibodies**: the safety net is gone. The player relies entirely on their own immune system.

**Gameplay feel**: faster, more capable, but every infection is novel. Building the memory repertoire IS the progression. By the end of childhood, the player has memory for many common pathogens and most re-encounters are quick.

**Biology**: childhood is when the immune system builds most of its repertoire. This is why children get sick frequently — not because their immune system is broken, but because every pathogen is a first encounter. It's also why the vaccination schedule is front-loaded in childhood — peak thymic output means strongest vaccine responses.

### Adult (peak function)

The longest phase. The immune system is at its most capable but is beginning to decline.

**Unique mechanics**:
- **Large memory repertoire** carried from childhood
- **Full bone marrow capacity**: deepest reserve, highest sustained output
- **Thymic involution begins**: the thymus shrinks throughout adulthood. Naive T cell output slowly declines. The player increasingly relies on memory rather than generating new naive diversity. The lymph node throughput stat subtly drops over time.
- **Cancer emergence**: occasional cancer events begin. Immune surveillance usually catches them, but as thymic output drops, the probability of a cancer escaping detection increases.
- **Vaccination becomes available**: the player can spend resources to deliberately expose the immune system to antigens and generate memory without a full infection. Strategic pre-investment.

**Gameplay feel**: powerful and comfortable for previously-encountered pathogens. Novel pathogens are still manageable but take longer to activate against than in childhood (lower naive diversity). Cancer is a background threat that becomes more prominent over time. The player notices the slow decline — infections that were trivial start taking slightly longer.

**Biology**: adult immune function peaks in early adulthood and gradually declines. The thymus is largely replaced by fat by age 40-50. This is why novel pandemics (like COVID) are more dangerous for older adults — their ability to mount a de novo adaptive response to a completely new pathogen is diminished.

### Elderly (endgame)

The challenge phase. The immune system is degrading, and the game becomes about managing decline.

**Unique mechanics**:
- **Immunosenescence**: across-the-board degradation.
  - Naive T cell output drops dramatically (thymus is mostly gone)
  - Memory cells accumulate mutations and become less responsive
  - Neutrophil function declines (slower chemotaxis, weaker killing)
  - Bone marrow reserve shrinks back toward neonatal levels
- **Inflammaging**: chronic low-grade baseline inflammation. Tissue integrity slowly ticks down even without infection. The player starts with a background cost they can't eliminate.
- **Shrinking repertoire**: can't effectively generate new naive T cells. If a novel pathogen appears that existing memory doesn't cover, activating a de novo response is extremely slow and may fail entirely. Memory from decades of infections is the primary defense.
- **Increased cancer frequency**: immune surveillance is weakest. Cancer events are more frequent and harder to clear.
- **Vaccination is less effective**: vaccine responses are weaker (less clonal expansion, poorer affinity maturation) because the thymic output and germinal center function are both degraded.

**Gameplay feel**: managing decline. Previously-trivial infections become threats again if memory has waned. Novel pathogens are genuinely dangerous. Cancer is a persistent challenge. The player feels the difference from their peak — the same strategies that worked in adulthood produce weaker results. The game asks: how long can you keep the host alive?

**Biology**: this is why elderly people are more vulnerable to flu, pneumonia, COVID, and cancer. It's not just general frailty — the immune system itself is degraded. Vaccines work less well in the elderly (weaker clonal expansion, poorer affinity maturation). This is an active area of research — how to restore immune function in aging.

### Life stage parameters

| Parameter | Neonatal | Childhood | Adult | Elderly |
|---|---|---|---|---|
| Bone marrow baseline output | Low | High | Medium | Declining |
| Bone marrow reserve depth | Shallow (8hr) | Deep | Deepest | Shrinking |
| Max surge multiplier | 3x | 8x | 10x | 4x |
| Thymic output (naive T cells) | Medium | Highest | Declining | Very low |
| Lymph node match probability | Reduced (immature DCs) | Highest | Declining | Low |
| Maternal antibodies | Yes (decaying, t½=21d) | No | No | No |
| Baseline inflammation | None | None | Low | Significant |
| Cancer emergence rate | None | Rare | Occasional | Frequent |
| Autoimmune risk | Low | Elevated (tolerance forming) | Fixed | Fixed |
| Germinal center efficiency | Moderate | High | Moderate | Low |
| Memory at stage start | Zero + maternal Ab | Zero | Zero | Zero |

---

## Memory (prestige 1, per-pathogen)

**Trigger**: clear an infection.

**What happens**:
- 90-95% of effector T and B cells die (contraction phase — biologically real)
- 5-10% become memory cells specific to that pathogen
- Memory cells persist until the next life stage transition

**What memory gives you on re-encounter**:
- Skip lymph node matchmaking entirely. Memory cells activate in 1-2 days vs 5-7 days for naive.
- Start with thousands of pathogen-specific cells instead of finding 1-in-a-million.
- Antibodies start at the high-affinity level from prior affinity maturation.
- Result: an infection that took 10 minutes of gameplay takes 30 seconds.

**The satisfaction loop**: first encounter with a pathogen is a fight for survival. Second encounter is a steamroll. Building a diverse memory repertoire IS the progression within each life stage.

**Biology**: this is exactly how immunological memory works and why you get chickenpox once. Memory B cells persist for decades. Memory T cells circulate on patrol. On re-exposure, they expand faster, respond stronger, and clear the pathogen before symptoms develop. This is also why vaccines work — they generate memory without the full infection.

---

## Pathogen mutation and antigenic drift

During long infections or across repeated encounters with a pathogen family, pathogens accumulate mutations:

- Surface protein changes reduce antibody binding effectiveness
- Memory cells become partially less effective against the mutated variant
- Forces the player to partially rebuild their adaptive response even for "known" pathogens

**Biology**: this is antigenic drift — why you need a new flu shot every year. Influenza mutates its surface proteins enough that last year's antibodies bind less well. Memory still helps (not starting from zero), but it's not the steamroll it would be against the exact same strain.

**Game mechanic**: pathogen variants are introduced over time. Memory from the original strain gives partial benefit (faster activation, moderate affinity) but not full immunity. Keeps each life stage interesting.

---

## Challenge modes (post-game / unlockable)

Play with parts of the immune system disabled. Each teaches what that component does by showing what breaks without it.

| Mode | What's missing | What breaks | Real condition |
|---|---|---|---|
| No T cells | CD4 + CD8 gone | Can't kill intracellular pathogens, B cells don't activate properly, everything falls apart | AIDS (HIV kills CD4 T cells) |
| No B cells | No antibodies | Extracellular bacteria run rampant, no opsonization | X-linked agammaglobulinemia |
| No neutrophils | No early innate killing | Bacteria overwhelm before adaptive can start | Neutropenia (chemo side effect) |
| No memory | Prestige 1 disabled | Every encounter is a first encounter. Brutal. | Immunosenescence |

---

## Simulation engine

The engine runs a system of coupled ODEs updated each tick:

```
Pathogen dynamics:
  dP/dt = r*P - kill_innate(P, neutrophils, opsonization) - kill_adaptive(P, Tcells, antibodies)

Immune cell dynamics:
  dN/dt = production_rate(allocation, reserve) - death_rate*N             (neutrophils)
  dT/dt = clonal_expansion_rate*T_activated - contraction_rate*T          (T cells, post-activation)
  dA/dt = plasma_cells * secretion_rate * affinity - decay_rate*A         (antibodies)
  dM_ab/dt = -decay_rate_maternal * M_ab                                  (maternal antibodies, neonatal only)

Lymph node:
  P(activation) = throughput * match_prob * dc_quality * dt               (per tick, stochastic)
  affinity += gain_per_cycle when germinal_center completes a cycle

Tissue integrity:
  dH/dt = -pathogen_damage(P) - immune_damage(N, T_cytotoxic, inflammation)
          + healing_rate * (1 - H/H_max) - inflammaging_rate

Bone marrow reserve:
  dR/dt = regeneration_rate - (current_output - baseline_output)          (depletes when surging)
```

Parameters are tuned to approximate real biological timescales (pathogen doubling time: 20min-24hrs depending on type; clonal expansion doubling: ~8hrs; antibody production: ~2000/sec/plasma cell; maternal Ab half-life: 21 days) but compressed for gameplay pacing.

The engine emits a structured `InfectionLog` (serializable to JSON) after each infection, saved to `logs/` as pretty-printed JSON. Each log captures:

- **Summary stats**: outcome, duration, peak pathogen, peak neutrophils, min tissue integrity, min reserve, total kills, sign flip time
- **Time series snapshots**: every 60 game-seconds — pathogen pop, neutrophil counts (circulating + at-site), tissue integrity, maternal Ab, reserve, kill/growth/net rates
- **Player action changes**: timestamped records of every surge adjustment, fever toggle, or inflammation change
- **Events**: sign flips, reserve depletion, infection outcome

Logs are consumed by the LLM evaluation harness and are useful for post-game debugging and balance tuning. File naming: `{unix_timestamp}_{pathogen}_{outcome}_{mab_status}.json`.

---

## Display (terminal, using ratatui)

```
╔══════════════════════════════════════════════════════════════════════╗
║  CELL IDLE                     Childhood · Day 4, 11:30     ║
╠══════════════════════════════════════════════════════════════════════╣
║                                                                    ║
║  PATHOGEN: Strep. pneumoniae [Bacteria]                            ║
║  Population: 2.34e7  ▲ doubling every 30min                       ║
║  ████████████████░░░░░░░░░░░░░░░░░░  42% to overwhelm             ║
║                                                                    ║
║  TISSUE INTEGRITY                                                  ║
║  ██████████████████████████░░░░░░░░  71%  (-0.3%/hr)              ║
║                                                                    ║
║  ── BONE MARROW ── (output: 14/sec · reserve: 68%) ────────────── ║
║  Neutrophils    [████████░░░░]  9/sec   │  Active:  4,200         ║
║  Macrophages    [██░░░░░░░░░░]  2/sec   │  Active:    830         ║
║  Dendritic      [██░░░░░░░░░░]  2/sec   │  Active:    210         ║
║  T precursors   [█░░░░░░░░░░░]  1/sec   │  Naive pool: 1.2e4     ║
║                                                                    ║
║  ── LYMPH NODE (swollen) ──────────────────────────────────────── ║
║  T zone: screening 1,200/hr · match prob: 0.0004%                 ║
║  B zone: 400/hr                                                    ║
║  Germinal center: cycle 3/8 · affinity 9x                         ║
║  T cell status:  Activated! Expanding (day 2 — 64 cells)          ║
║  B cell status:  Activated via helper T                             ║
║                                                                    ║
║  ── EFFECTORS ─────────────────────────────────────────────────── ║
║  CD4 Helper T:     32            Plasma cells:    0 (maturing)     ║
║  CD8 Cytotoxic T:  32            Antibodies:      0                ║
║                                                                    ║
║  ── ABILITIES ─────────────────────────────────────────────────── ║
║  [F] Fever: OFF        [I] Inflammation: LOW                       ║
║                                                                    ║
║  ── MEMORY ────────────────────────────────────────────────────── ║
║  GBS ★★★   E. coli ★★   Rhinovirus A12 ★                         ║
║                                                                    ║
║  Kill rate: 1.1e6/hr   Growth: 2.8e6/hr   NET: ▲ +1.7e6/hr       ║
╚══════════════════════════════════════════════════════════════════════╝
```

The bottom line — `Kill rate` vs `Growth` with a net direction — makes the inflection point visible. The player watches NET go from positive (losing) to negative (winning). That sign flip is the most satisfying moment in each infection.

---

## Idle behavior

When the player isn't interacting:

- Active infection continues progressing (pathogen grows, immune cells fight, ODE system ticks)
- If no active infection: bone marrow slowly stockpiles cells, immune surveillance patrols
- The player returns to either a won/lost infection or a stockpile ready for the next one
- Memory cells persist indefinitely within a life stage
- Life stage clock continues (aging progresses, thymic output declines)
- In elderly stage: inflammaging ticks down tissue integrity even while idle

---

## Number scaling

Real biological numbers work naturally for incremental game satisfaction:

| Stage | Typical numbers | Feels like |
|---|---|---|
| Initial inoculum | 1e2 | Small, countable |
| Early neutrophil response | 1e3 - 1e4 | Scrappy, every cell matters |
| Pathogen at peak (uncontrolled) | 1e7 - 1e9 | Scary, numbers climbing fast |
| Clonal expansion mid-run | 1e3 - 1e4 effector T cells | The tide turning |
| Antibody production at peak | 1e10 - 1e12 | Numbers going vertical |
| Memory re-encounter | Cleared before 1e4 | Steamroll — satisfying power |
| Full immune response resolved | Back to baseline, memory banked | Quiet, but stronger |

~10 orders of magnitude within a single infection. Late game (many pathogens, mature immune system) pushes higher.

---

## Achievements

| Achievement | Condition | What it teaches |
|---|---|---|
| First Response | Kill 100 pathogens with neutrophils | Innate immunity basics |
| Safety Net | Clear an infection using maternal antibodies | Passive immunity from mother |
| On Borrowed Time | Maternal antibodies drop below 1% of starting level | Passive immunity is temporary |
| Antigen Presented | First successful lymph node match → T cell activation | The bridge between innate and adaptive |
| Clonal Army | Expand a single T cell to 10,000+ | Clonal expansion magnitude |
| Antibody Flood | Produce 1e10 total antibodies | Plasma cell output scale |
| High Affinity | Reach 100x antibody affinity via germinal center maturation | Somatic hypermutation and selection |
| Sign Flip | Bring net pathogen growth from positive to negative | The turning point of an immune response |
| Steamroll | Clear a re-encountered pathogen in under 60 seconds | Memory immunity in action |
| Pyrrhic Victory | Clear an infection with tissue integrity below 10% | Immune-mediated damage |
| Cytokine Storm | Lose to tissue damage while pathogen count is decreasing | The immune system killing the host |
| Friendly Fire | Kill more host cells than pathogen cells in one infection | Cytotoxic T cell collateral damage |
| Broad Repertoire | Have memory for 15+ distinct pathogens | Diverse immune experience |
| Original Antigenic Sin | Encounter a mutant variant your memory partially recognizes | Antigenic drift |
| Immunodeficient | Clear an infection with one cell type disabled | Understanding component roles |
| Silent Clearance | Clear a re-infection before pathogen reaches 1e4 | Sterilizing immunity |
| The Tide Turns | Go from 90%+ overwhelm bar to full clearance | Adaptive response power |
| Swollen Glands | Lymph node throughput increases 3x during an infection | Why lymph nodes swell when you're sick |
| Reserve Depleted | Exhaust bone marrow reserves during a neonatal infection | Neonatal vulnerability |
| Growing Old | Reach the elderly life stage | Immunosenescence begins |
| Inflammaging | Lose 10% tissue integrity from baseline inflammation alone | Chronic immune activation in aging |
| Immunotherapy | Clear a cancer using checkpoint inhibitors or CAR-T | Modern cancer treatment |

---

## Configuration reference

All tunable values live in `game_data.yaml`:

```yaml
life_stages:
  neonatal:
    bone_marrow_baseline: 8
    bone_marrow_reserve_hours: 8
    max_surge_multiplier: 3
    thymic_output: 0.6              # relative to childhood peak
    dc_quality: 0.6
    maternal_ab_initial: 1e10
    maternal_ab_halflife_days: 21
    inflammaging_rate: 0.0
    cancer_rate: 0.0
  childhood:
    bone_marrow_baseline: 16
    bone_marrow_reserve_hours: 48
    max_surge_multiplier: 8
    thymic_output: 1.0              # peak
    dc_quality: 1.0
    inflammaging_rate: 0.0
    cancer_rate: 0.001
    autoimmune_risk_base: 0.05
  adult:
    bone_marrow_baseline: 14
    bone_marrow_reserve_hours: 72
    max_surge_multiplier: 10
    thymic_output_start: 0.8        # declines over stage
    thymic_output_end: 0.2
    dc_quality: 1.0
    inflammaging_rate: 0.001
    cancer_rate: 0.01
  elderly:
    bone_marrow_baseline: 10
    bone_marrow_reserve_hours: 16
    max_surge_multiplier: 4
    thymic_output: 0.05
    dc_quality: 0.7
    inflammaging_rate: 0.005
    cancer_rate: 0.05
    neutrophil_efficiency: 0.7
    memory_decay_rate: 0.001

pathogens:
  gbs:
    type: bacteria
    display_name: "Group B Streptococcus"
    replication_rate: 0.000578       # ln(2)/1200 — 20min doubling
    initial_population: 100
    overwhelm_threshold: 1e8
    available_life_stages: [neonatal]
  e_coli_neonatal:
    display_name: "E. coli (neonatal)"
    initial_population: 500
    replication_rate: 0.000770       # ln(2)/900 — 15min doubling
    overwhelm_threshold: 1e8
  staph_aureus_neonatal:
    display_name: "Staph. aureus (neonatal)"
    initial_population: 1000
    replication_rate: 0.000385       # ln(2)/1800 — 30min doubling
    overwhelm_threshold: 1e8
  # ... more pathogens (later stages)

cells:
  neutrophil:
    base_cost: 1                     # bone marrow units
    lifespan_seconds: 86400
    kill_rate_base: 1.0              # kills per hour per cell
    kill_rate_opsonized: 5.0
    tissue_damage_per_kill: 0.00002
    unlock_phase: 1
  # ... more cell types

lymph_node:
  base_throughput: 500
  base_match_probability: 1e-6
  germinal_center:
    cycles: 8
    cycle_duration_seconds: 7200
    affinity_gain_per_cycle: 3.0     # multiplicative

abilities:
  fever:
    immune_multiplier: 1.5
    pathogen_replication_multiplier: 0.7
    tissue_damage_per_second: 0.00003
  inflammation:
    levels: [low, medium, high]
    cell_arrival_multiplier: [1.0, 2.0, 4.0]
    tissue_damage_multiplier: [1.0, 1.5, 3.0]
    cytokine_storm_threshold: 0.8    # inflammation feedback at high level
```
