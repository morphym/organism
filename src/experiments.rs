use organism_math::*;

// ---------------------------------------------------------------------------
// Sim-only wrapper: bundles BrainState + Params for experiment convenience
// ---------------------------------------------------------------------------

pub struct Sim {
    pub brain: BrainState,
    pub params: Params,
}

impl Sim {
    fn new() -> Self {
        Self { brain: BrainState::new(), params: Params::default() }
    }

    fn tick(&mut self, price: u64, direction: i8, slot: u64) -> Directive {
        evaluate(&mut self.brain, price, direction, slot, &self.params)
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn price(dollars: f64) -> u64 {
    (dollars * PRICE_SCALE as f64) as u64
}

fn fmt_price(p: u64) -> f64 {
    p as f64 / PRICE_SCALE as f64
}

fn fmt_unit(u: u64) -> f64 {
    u as f64 / UNIT as f64
}

fn separator(label: &str) {
    println!("\n{}", "=".repeat(60));
    println!("  EXPERIMENT: {}", label);
    println!("{}", "=".repeat(60));
}

// ---------------------------------------------------------------------------
// Experiment 1: Severity curve
// ---------------------------------------------------------------------------

pub fn exp_severity_curve() {
    separator("Severity Curve (Hill Function)");
    let params = Params::default();

    println!("{:>10}  {:>10}  {:>10}", "price", "error", "severity");
    println!("{}", "-".repeat(36));

    let prices = [
        1.000, 0.999, 0.998, 0.995, 0.990, 0.980, 0.970, 0.950, 0.900, 0.800, 0.500,
        1.001, 1.002, 1.005, 1.010, 1.020, 1.050, 1.100,
    ];

    for &p in &prices {
        let px = price(p);
        let s = compute_severity(px, &params);
        let err = (p - 1.0).abs();
        println!("{:>10.4}  {:>10.4}  {:>10.4}", p, err, fmt_unit(s));
    }

    let delta_price = PEG - params.delta;
    let s_at_delta = compute_severity(delta_price, &params);
    println!("\n  Half-activation check: at error=δ ({:.4}), severity={:.4} (expected 0.5000)",
        fmt_unit(params.delta),
        fmt_unit(s_at_delta)
    );
}

// ---------------------------------------------------------------------------
// Experiment 2: Ladder climb under sustained pressure
// ---------------------------------------------------------------------------

pub fn exp_ladder_climb() {
    separator("Ladder Climb Under Sustained Pressure");
    let mut sim = Sim::new();

    println!("{:>6}  {:>8}  {:>8}  {:>8}  {:>6}  {:>8}",
        "slot", "price", "severity", "delta_s", "rung", "mode");
    println!("{}", "-".repeat(58));

    for slot in 0u64..120 {
        let t = slot as f64 / 100.0;
        let p = price(1.000 - 0.100 * t.min(1.0));
        let dir = compute_direction(p, -1000);
        let d = sim.tick(p, dir, slot);

        if slot % 5 == 0 || sim.brain.rung > 0 {
            println!("{:>6}  {:>8.4}  {:>8.4}  {:>+8.4}  {:>6}  {:?}",
                slot, fmt_price(p), fmt_unit(sim.brain.severity),
                sim.brain.delta_s() as f64 / UNIT as f64,
                sim.brain.rung, d.mode,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Experiment 3: Ladder descent after recovery
// ---------------------------------------------------------------------------

pub fn exp_ladder_descent() {
    separator("Ladder Descent After Recovery");
    let mut sim = Sim::new();

    for slot in 0u64..60 {
        let p = price(1.000 - 0.050 * (slot as f64 / 60.0));
        sim.tick(p, 1, slot);
    }

    println!("  After stress phase: rung={}, severity={:.4}",
        sim.brain.rung, fmt_unit(sim.brain.severity));

    println!("\n{:>6}  {:>8}  {:>8}  {:>6}  {:>8}",
        "slot", "price", "severity", "rung", "mode");
    println!("{}", "-".repeat(46));

    for slot in 60u64..180 {
        let recovery_t = (slot - 60) as f64 / 80.0;
        let p = price(0.950 + 0.050 * recovery_t.min(1.0));
        let d = sim.tick(p, -1, slot);

        if slot % 5 == 0 {
            println!("{:>6}  {:>8.4}  {:>8.4}  {:>6}  {:?}",
                slot, fmt_price(p), fmt_unit(sim.brain.severity),
                sim.brain.rung, d.mode,
            );
        }
    }

    println!("\n  Final state: rung={}, severity={:.4}", sim.brain.rung, fmt_unit(sim.brain.severity));
}

// ---------------------------------------------------------------------------
// Experiment 4: Hysteresis
// ---------------------------------------------------------------------------

pub fn exp_hysteresis() {
    separator("Hysteresis — Oscillation Attack Resistance");
    let mut sim = Sim::new();

    let theta1_price = PEG - (UNIT / 20) as u64;
    for slot in 0u64..50 {
        sim.tick(theta1_price, 1, slot);
    }

    println!("  Rung after initial stress: {}", sim.brain.rung);
    println!("  Now oscillating price around threshold...\n");

    println!("{:>6}  {:>8}  {:>8}  {:>6}  {:>10}", "slot", "price", "severity", "rung", "climbs+desc");
    println!("{}", "-".repeat(52));

    let mut climb_count = 0u32;
    let mut desc_count = 0u32;
    let mut prev_rung = sim.brain.rung;

    for slot in 50u64..150 {
        let oscillation = if slot % 2 == 0 { 0.995 } else { 1.005 };
        let p = price(oscillation);
        sim.tick(p, 0, slot);

        if sim.brain.rung > prev_rung { climb_count += 1; }
        if sim.brain.rung < prev_rung { desc_count += 1; }
        prev_rung = sim.brain.rung;

        if slot % 10 == 0 {
            println!("{:>6}  {:>8.4}  {:>8.4}  {:>6}  {:>5}↑ {:>4}↓",
                slot, fmt_price(p), fmt_unit(sim.brain.severity),
                sim.brain.rung, climb_count, desc_count);
        }
    }

    println!("\n  Total ladder climbs: {}  Total descents: {}", climb_count, desc_count);
    println!("  (hysteresis works if total transitions are low despite 100 oscillations)");
}

// ---------------------------------------------------------------------------
// Experiment 5: Dynamic fee response
// ---------------------------------------------------------------------------

pub fn exp_dynamic_fee() {
    separator("Dynamic Fee Response");
    let params = Params::default();

    println!("{:>8}  {:>10}  {:>12}  {:>12}",
        "price", "severity", "fee(destab)", "fee(stab)");
    println!("{}", "-".repeat(50));

    let prices = [1.000, 0.999, 0.998, 0.995, 0.990, 0.980, 0.970, 0.950, 0.900];
    for &p in &prices {
        let px = price(p);
        let s = compute_severity(px, &params);
        let fee_destab = compute_fee(s, 1, &params);
        let fee_stab = compute_fee(s, -1, &params);
        println!("{:>8.4}  {:>10.4}  {:>11.4}%  {:>11.4}%",
            p, fmt_unit(s),
            fee_destab as f64 / UNIT as f64 * 100.0,
            fee_stab as f64 / UNIT as f64 * 100.0,
        );
    }
}

// ---------------------------------------------------------------------------
// Experiment 6: Intensity dynamics
// ---------------------------------------------------------------------------

pub fn exp_intensity_dynamics() {
    separator("Intensity Dynamics");
    let mut sim = Sim::new();

    println!("{:>6}  {:>8}  {:>8}  {:>6}  {:>10}  {:>10}",
        "slot", "price", "severity", "rung", "I[rung]", "phase");
    println!("{}", "-".repeat(64));

    for slot in 0u64..200 {
        let p = price(0.880);
        let d = sim.tick(p, 1, slot);

        if slot % 10 == 0 {
            let r = sim.brain.rung as usize;
            let i = if r > 0 { sim.brain.intensity[r - 1] } else { 0 };
            println!("{:>6}  {:>8.4}  {:>8.4}  {:>6}  {:>10.4}  {:>10}",
                slot, fmt_price(p), fmt_unit(sim.brain.severity),
                sim.brain.rung, fmt_unit(i), "escalate");
            let _ = d;
        }
    }

    println!("  --- RECOVERY ---");

    for slot in 200u64..350 {
        let recovery = ((slot - 200) as f64 / 100.0).min(1.0);
        let p = price(0.880 + 0.120 * recovery);
        let d = sim.tick(p, -1, slot);

        if slot % 10 == 0 {
            let r = sim.brain.rung.max(1) as usize;
            let i = sim.brain.intensity[r - 1];
            println!("{:>6}  {:>8.4}  {:>8.4}  {:>6}  {:>10.4}  {:>10}",
                slot, fmt_price(p), fmt_unit(sim.brain.severity),
                sim.brain.rung, fmt_unit(i), "recover");
            let _ = d;
        }
    }
}

// ---------------------------------------------------------------------------
// Experiment 7: Terminal condition
// ---------------------------------------------------------------------------

pub fn exp_terminal_condition() {
    separator("Terminal Condition (Full Halt)");
    let mut sim = Sim::new();

    let mut halted_at = None;
    let mut resumed_at = None;

    println!("{:>6}  {:>8}  {:>8}  {:>6}  {:>10}  {:>8}",
        "slot", "price", "severity", "rung", "I[8]", "mode");
    println!("{}", "-".repeat(58));

    for slot in 0u64..800 {
        let p = if slot < 400 {
            price(0.700)
        } else {
            let r = ((slot - 400) as f64 / 200.0).min(1.0);
            price(0.700 + 0.300 * r)
        };

        let dir: i8 = if slot < 400 { 1 } else { -1 };
        let d = sim.tick(p, dir, slot);

        if d.mode == ExecutionMode::Halt && halted_at.is_none() {
            halted_at = Some(slot);
        }
        if halted_at.is_some() && resumed_at.is_none() && d.mode != ExecutionMode::Halt {
            resumed_at = Some(slot);
        }

        if slot % 20 == 0 || (d.mode == ExecutionMode::Halt && slot % 5 == 0) {
            println!("{:>6}  {:>8.4}  {:>8.4}  {:>6}  {:>10.4}  {:?}",
                slot, fmt_price(p), fmt_unit(sim.brain.severity),
                sim.brain.rung, fmt_unit(sim.brain.intensity[NUM_RUNGS - 1]), d.mode);
        }
    }

    match halted_at {
        Some(s) => println!("\n  HALT triggered at slot {}", s),
        None    => println!("\n  HALT never triggered (attack insufficient)"),
    }
    match resumed_at {
        Some(s) => println!("  RESUME triggered at slot {}", s),
        None    => println!("  System did not resume within simulation window"),
    }
}

// ---------------------------------------------------------------------------
// Experiment 8: §2.9 — Reordering at medium severity
// ---------------------------------------------------------------------------

pub fn exp_permutation() {
    separator("§2.9 Permutation at Medium Severity");
    let mut sim = Sim::new();

    // Drive to medium severity band: severity in [θ_low=0.2, θ_high=0.6).
    // From the Hill curve: severity 0.2 ≈ at error ≈ 0.0035; severity 0.5 at error=δ=0.005.
    // So a price around 0.996 keeps us in the medium band.
    println!("  Phase 1: warm-up — climb the ladder a bit so we have ≥2 active rungs\n");
    println!("{:>6}  {:>8}  {:>8}  {:>6}  {:>8}  {:>20}  {:>6}",
        "slot", "price", "severity", "rung", "I[r-1]", "active_set", "perms");
    println!("{}", "-".repeat(80));

    // Push severity high to climb to rung 2-3
    for slot in 0u64..40 {
        sim.tick(price(0.992), 1, slot);
    }
    println!("{:>6}  {:>8.4}  {:>8.4}  {:>6}  {:>8.4}  {:>20}  {:>6}",
        40, 0.992, fmt_unit(sim.brain.severity), sim.brain.rung,
        if sim.brain.rung > 0 { fmt_unit(sim.brain.intensity[(sim.brain.rung - 1) as usize]) } else { 0.0 },
        format!("{:?}", sim.brain.active_set),
        sim.brain.permutations_tried);

    // Now slowly bring price into medium band (severity ~0.3-0.5)
    // Need price where Hill function gives severity in [0.2, 0.6)
    // s = e^3 / (e^3 + δ^3) where δ = 0.005
    // For s = 0.3: e^3/(e^3 + δ^3) = 0.3 → e^3 = 0.3*(e^3 + δ^3) → 0.7*e^3 = 0.3*δ^3
    //   → e = δ * (0.3/0.7)^(1/3) ≈ 0.005 * 0.754 ≈ 0.00377
    // Use price ≈ 0.9965 (error 0.0035) → s ≈ 0.25
    println!("\n  Phase 2: drift into medium band (price ~0.997, severity ~0.3-0.5)\n");
    let mut prev_active = sim.brain.active_set;
    let mut perms_observed = 0u32;
    let mut intensity_max_during_perm: u64 = 0;
    for slot in 40u64..120 {
        sim.tick(price(0.9965), 1, slot);
        let in_medium = sim.brain.severity >= 200_000 && sim.brain.severity < 600_000;
        if in_medium {
            intensity_max_during_perm = intensity_max_during_perm
                .max(sim.brain.intensity.iter().copied().max().unwrap_or(0));
            if sim.brain.active_set != prev_active {
                perms_observed += 1;
                if perms_observed <= 6 {
                    println!("{:>6}  {:>8.4}  {:>8.4}  {:>6}  {:>8.4}  {:>20}  {:>6}",
                        slot, 0.9965, fmt_unit(sim.brain.severity), sim.brain.rung,
                        if sim.brain.rung > 0 { fmt_unit(sim.brain.intensity[(sim.brain.rung - 1) as usize]) } else { 0.0 },
                        format!("{:?}", &sim.brain.active_set[..sim.brain.rung as usize]),
                        sim.brain.permutations_tried);
                }
                prev_active = sim.brain.active_set;
            }
        }
    }

    println!("\n  Permutations observed during medium band: {}", perms_observed);
    println!("  Max intensity reached during medium band: {:.4}  (should NOT saturate — only grows at high severity)",
        fmt_unit(intensity_max_during_perm));

    // Phase 3: leave medium band, verify count resets
    println!("\n  Phase 3: drop severity below θ_low — count must reset\n");
    for slot in 120u64..160 {
        sim.tick(price(1.000), -1, slot);
    }
    println!("  permutations_tried after exit: {} (expected 0)", sim.brain.permutations_tried);
}

// ---------------------------------------------------------------------------
// Experiment 9: §2.6 ℓ7 — Collateral ratio target emerges at high rungs
// ---------------------------------------------------------------------------

pub fn exp_collateral_target() {
    separator("ℓ7 Collateral Ratio Target Across Rungs");
    let mut sim = Sim::new();

    println!("  Sustained pressure → observe target_ratio in directive\n");
    println!("{:>6}  {:>8}  {:>4}  {:>10}  {:>10}", "slot", "price", "rung", "intensity", "target_R");
    println!("{}", "-".repeat(48));

    let mut last_rung = 0u8;
    for slot in 0u64..200 {
        let p = price(0.95);
        let d = sim.tick(p, 1, slot);

        if sim.brain.rung != last_rung {
            let i = if sim.brain.rung > 0 {
                sim.brain.intensity[(sim.brain.rung - 1) as usize]
            } else { 0 };
            let target_ratio_f = d.collateral_ratio_target as f64 / UNIT as f64;
            println!("{:>6}  {:>8.4}  {:>4}  {:>10.4}  {:>10.4}",
                slot, 0.95, sim.brain.rung,
                fmt_unit(i),
                target_ratio_f);
            last_rung = sim.brain.rung;
        }
    }

    // Final state
    let r = sim.brain.rung;
    let i = if r > 0 { sim.brain.intensity[(r - 1) as usize] } else { 0 };
    let final_directive = sim.tick(price(0.95), 1, 200);
    println!("\n  Final: rung={}  intensity={:.4}  target_ratio={:.4}",
        r, fmt_unit(i),
        final_directive.collateral_ratio_target as f64 / UNIT as f64);
    println!("  Expected: target = 1.0 + intensity (at rung >= 5)");
    println!("            target = 0 (at rung < 5)");
}

// ---------------------------------------------------------------------------
// Experiment 10: Compute cost estimate
// ---------------------------------------------------------------------------

pub fn exp_compute_profile() {
    separator("Compute Profile (O(1) Verification)");

    println!("  Operations per evaluate() call:");
    println!("  - compute_severity(): {} muls (Hill: e^α, δ^α, ratio)", 2 * 3 + 2);
    println!("  - compute_fee():      2 muls");
    println!("  - step_ladder():      {} comparisons", 6);
    println!("  - step_intensity():   {} iterations (fixed N=8)", NUM_RUNGS);
    println!("  - directive build:    O(1) conditionals");
    println!();
    println!("  Total: O(1) per transaction. No loops over history.");
    println!("  Memory: {} intensity values + 3 severity values + 1 rung + timers", NUM_RUNGS);
    println!("  All ops: integer arithmetic. No floats. No heap.");
}
