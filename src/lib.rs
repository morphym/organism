#![no_std]

pub const PRICE_SCALE: u64 = 1_000_000;
pub const UNIT: u64 = 1_000_000;
pub const PEG: u64 = PRICE_SCALE;
pub const NUM_RUNGS: usize = 8;

// ---------------------------------------------------------------------------
// Parameters (§2.12)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Params {
    pub delta: u64,
    pub alpha: u32,
    pub lambda: u64,
    pub f0: u64,
    pub tau_wait: u64,
    pub tau_cool: u64,
    pub tau_obs: u64,
    pub eta: u64,
    pub gamma: u64,
    pub i_min: u64,
    pub theta: [u64; NUM_RUNGS],
    pub theta_low: u64,
    pub theta_high: u64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            delta: 5_000,
            alpha: 3,
            lambda: 50_000,
            f0: 3_000,
            tau_wait: 10,
            tau_cool: 30,
            tau_obs: 20,
            eta: 100_000,
            gamma: 50_000,
            i_min: 100_000,
            theta: [
                50_000, 100_000, 200_000, 300_000,
                450_000, 600_000, 750_000, 900_000,
            ],
            theta_low: 200_000,
            theta_high: 600_000,
        }
    }
}

// ---------------------------------------------------------------------------
// Execution mode (§2.6, §4.2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ExecutionMode {
    Execute = 0,
    Throttle = 1,
    Route = 2,
    Halt = 3,
}

// ---------------------------------------------------------------------------
// Directive — brain output (§4.2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Directive {
    pub mode: ExecutionMode,
    pub fee_adjustment: i64,
    pub spread_adjustment: u64,
    pub throttle_factor: u16,
    pub mint_burn_delta: i64,
    pub collateral_ratio_target: u32,
}

impl Default for Directive {
    fn default() -> Self {
        Self {
            mode: ExecutionMode::Execute,
            fee_adjustment: 0,
            spread_adjustment: 0,
            throttle_factor: 10_000,
            mint_burn_delta: 0,
            collateral_ratio_target: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Brain state — the five values the on-chain accounts hold
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct BrainState {
    pub severity: u64,
    pub prev_severity: u64,
    pub s_obs_start: u64,
    pub s_obs_start_slot: u64,
    pub rung: u8,
    pub tau: u64,
    pub intensity: [u64; NUM_RUNGS],
    pub permutations_tried: u32,
    /// §2.9 — current ordering of active rungs (1..=8).
    /// Permuted at medium severity to break adversarial prediction.
    pub active_set: [u8; NUM_RUNGS],
}

impl BrainState {
    pub fn new() -> Self {
        Self {
            severity: 0,
            prev_severity: 0,
            s_obs_start: 0,
            s_obs_start_slot: 0,
            rung: 0,
            tau: 0,
            intensity: [0u64; NUM_RUNGS],
            permutations_tried: 0,
            active_set: [1, 2, 3, 4, 5, 6, 7, 8],
        }
    }

    pub fn delta_s(&self) -> i64 {
        self.severity as i64 - self.prev_severity as i64
    }

    pub fn delta_s_obs(&self) -> i64 {
        self.severity as i64 - self.s_obs_start as i64
    }
}

// ===================================================================
// PUBLIC API — the four pure functions the on-chain program calls
// ===================================================================

/// §2.3 — Hill severity function.
/// Returns s(t) in [0, UNIT].
pub fn compute_severity(price: u64, params: &Params) -> u64 {
    let error = abs_diff(price, PEG);
    let e = error as u128;
    let d = params.delta as u128;
    let e_pow = pow_u128(e, params.alpha);
    let d_pow = pow_u128(d, params.alpha);
    let denom = e_pow + d_pow;
    if denom == 0 { return 0; }
    ((e_pow * UNIT as u128) / denom) as u64
}

/// §2.7 — Ladder transition (climb / hold / descend).
/// Mutates rung and tau in place.
pub fn step_ladder(state: &mut BrainState, params: &Params) {
    let s = state.severity;
    let ds = state.delta_s();
    let r = state.rung as usize;

    let theta_r = if r == 0 { 0 } else { params.theta[r - 1] };
    let theta_next = if r < NUM_RUNGS { params.theta[r] } else { UNIT };

    if ds >= 0 && state.tau >= params.tau_wait && s >= theta_next && r < NUM_RUNGS {
        state.rung += 1;
        state.tau = 0;
        state.permutations_tried = 0;
    } else if ds <= 0 && s < theta_r && state.tau >= params.tau_cool && r > 0 {
        state.rung -= 1;
        state.tau = 0;
    }
}

/// §2.8 — Intensity dynamics for all 8 rungs.
pub fn step_intensity(state: &mut BrainState, params: &Params) {
    let ds_obs = state.delta_s_obs();
    let s = state.severity;

    for r in 0..NUM_RUNGS {
        if (r + 1) as u8 > state.rung {
            let i = state.intensity[r];
            let decay = mul_unit(i, params.gamma);
            state.intensity[r] = i.saturating_sub(decay);
            continue;
        }

        let i = state.intensity[r];
        if ds_obs >= 0 && s >= params.theta_high {
            let growth = mul_unit(UNIT - i, params.eta);
            state.intensity[r] = (i + growth).min(UNIT);
        } else if ds_obs < 0 && state.tau >= params.tau_cool {
            let decay = mul_unit(i, params.gamma);
            state.intensity[r] = i.saturating_sub(decay).max(params.i_min);
        }
    }
}

/// §2.9 — Reordering at medium severity.
/// At medium band with Δs_obs ≥ 0 and intensity not yet growing, the brain
/// permutes the order of the active rungs deterministically. This breaks
/// adversarial prediction of which organ will dominate next.
///
/// Permutation count resets when severity exits the medium band.
/// Once all r! orderings exhausted, no more permutations until the ladder
/// transitions or severity drops out of band — climb rule then takes over.
pub fn step_permutation(state: &mut BrainState, params: &Params, slot: u64) {
    let s = state.severity;
    let in_medium = s >= params.theta_low && s < params.theta_high;

    if !in_medium {
        // Reset count when severity leaves the medium band.
        state.permutations_tried = 0;
        return;
    }

    if state.delta_s_obs() < 0 {
        // Recovering — no need to permute.
        return;
    }

    let r = state.rung as usize;
    if r < 2 {
        // Need ≥ 2 active rungs for a non-trivial permutation.
        return;
    }

    let max_perms = factorial_u64(r as u32);
    if (state.permutations_tried as u64) >= max_perms.saturating_sub(1) {
        // History exhausted — let ladder advance via climb rule.
        return;
    }

    // Deterministic seed = mix(slot, severity, count)
    let seed = slot
        ^ state.severity.rotate_left(13)
        ^ ((state.permutations_tried as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    permute_in_place(&mut state.active_set, r, seed);
    state.permutations_tried = state.permutations_tried.saturating_add(1);
}

#[inline]
fn factorial_u64(n: u32) -> u64 {
    let mut f: u64 = 1;
    let mut i: u64 = 2;
    while i <= n as u64 {
        f = f.saturating_mul(i);
        i += 1;
    }
    f
}

/// Fisher-Yates shuffle over the first `len` elements, seeded by `seed`.
/// Uses a simple linear congruential PRNG — deterministic across all validators.
fn permute_in_place(arr: &mut [u8; NUM_RUNGS], len: usize, seed: u64) {
    let mut rng = seed;
    let mut i = len;
    while i > 1 {
        i -= 1;
        rng = rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let j = ((rng >> 33) as usize) % (i + 1);
        arr.swap(i, j);
    }
}

/// Full brain tick — computes severity, advances ladder and intensity,
/// returns the directive. This is the single entry point.
pub fn evaluate(
    state: &mut BrainState,
    price: u64,
    direction: i8,
    slot: u64,
    params: &Params,
) -> Directive {
    // Snapshot
    state.prev_severity = state.severity;

    // Observation window
    if slot >= state.s_obs_start_slot + params.tau_obs {
        state.s_obs_start = state.prev_severity;
        state.s_obs_start_slot = slot;
    }

    // Severity
    state.severity = compute_severity(price, params);

    // Ladder
    step_ladder(state, params);

    // Intensity
    step_intensity(state, params);

    // Permutation (§2.9) — only fires in medium severity band
    step_permutation(state, params, slot);

    // Advance tau
    state.tau += 1;

    // Terminal check (§2.11)
    if state.rung == NUM_RUNGS as u8
        && state.intensity[NUM_RUNGS - 1] >= 999_000
        && state.delta_s_obs() >= 0
    {
        return Directive { mode: ExecutionMode::Halt, ..Default::default() };
    }

    // Build directive
    let s = state.severity;
    let r = state.rung;

    let fee = {
        let adj = mul_unit(s, params.lambda) as i64;
        params.f0 as i64 + adj * direction as i64
    };

    let mode = match r {
        0..=3 => ExecutionMode::Execute,
        4     => ExecutionMode::Throttle,
        5..=6 => ExecutionMode::Route,
        _     => ExecutionMode::Halt,
    };

    let throttle = if r >= 4 {
        let reduction = (s as u128 * 5_000 / UNIT as u128) as u16;
        10_000u16.saturating_sub(reduction)
    } else {
        10_000
    };

    let spread = if r >= 2 {
        (s as u128 * 20_000 / UNIT as u128) as u64
    } else {
        0
    };

    let mint_burn = if r >= 6 {
        let e = price as i64 - PEG as i64;
        let ir = state.intensity[(r - 1) as usize] as i64;
        -e * ir / UNIT as i64
    } else {
        0
    };

    // §2.6 ℓ7 — Collateral Ratio Adjustment.
    // At rung ≥ 5, the brain demands a backing cushion that scales with the
    // intensity of the active rung. target = UNIT + intensity*BUFFER, where
    // BUFFER = UNIT (so at full intensity, target = 2.0 = 200% backed).
    // The body refuses dilutive swap_ins that would push the ratio below
    // this target, but allows swap_outs (which improve the ratio).
    let collateral_ratio_target: u32 = if r >= 5 {
        let ir = state.intensity[(r - 1) as usize];
        let target = UNIT.saturating_add(ir);
        target.min(u32::MAX as u64) as u32
    } else {
        0
    };

    Directive {
        mode,
        fee_adjustment: fee,
        spread_adjustment: spread,
        throttle_factor: throttle,
        mint_burn_delta: mint_burn,
        collateral_ratio_target,
    }
}

// ---------------------------------------------------------------------------
// Helpers (also public — the on-chain program may use these)
// ---------------------------------------------------------------------------

/// f(t) = f0 + s * λ * d
pub fn compute_fee(s: u64, direction: i8, params: &Params) -> i64 {
    let adj = mul_unit(s, params.lambda) as i64;
    params.f0 as i64 + adj * direction as i64
}

/// d ∈ {-1, +1} from price and effect
pub fn compute_direction(current_price: u64, tx_effect: i64) -> i8 {
    let err_before = abs_diff(PEG, current_price);
    let new_price = (current_price as i64 + tx_effect).max(0) as u64;
    let err_after = abs_diff(PEG, new_price);
    if err_after > err_before { 1 } else { -1 }
}

// ---------------------------------------------------------------------------
// Internal arithmetic
// ---------------------------------------------------------------------------

#[inline]
fn abs_diff(a: u64, b: u64) -> u64 {
    if a >= b { a - b } else { b - a }
}

#[inline]
fn pow_u128(base: u128, exp: u32) -> u128 {
    let mut r: u128 = 1;
    let mut i = 0;
    while i < exp {
        r = r.saturating_mul(base);
        i += 1;
    }
    r
}

/// (a * b) / UNIT, using u128 intermediate
#[inline]
fn mul_unit(a: u64, b: u64) -> u64 {
    (a as u128 * b as u128 / UNIT as u128) as u64
}
