mod experiments;

use experiments::*;

fn main() {
    exp_severity_curve();
    exp_ladder_climb();
    exp_ladder_descent();
    exp_hysteresis();
    exp_dynamic_fee();
    exp_intensity_dynamics();
    exp_terminal_condition();
    exp_permutation();
    exp_collateral_target();
    exp_compute_profile();
}
