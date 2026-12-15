//! The tidal constituents NOAA publishes constants for, and how each one's phase and nodal
//! correction follow from the sun and moon (Schureman, 1958; see `astro`).
//!
//! A constituent's equilibrium argument is `V = a·T + b·s + c·h + d·p + e·p1 + offset`, with the
//! small whole numbers below (its Doodson-style coefficients). Its nodal correction is made of
//! the base corrections in [`Node`], each raised to the power and multiplied by the angle's
//! coefficient (a compound such as MK3 = M2 + K1 takes both).

use crate::astro::{self, Astro, Node};

/// One constituent: its name as NOAA writes it, the coefficients of `T, s, h, p, p1`, a constant
/// angle (degrees) and the base corrections with their multipliers.
#[derive(Debug)]
pub struct Def {
    pub name: &'static str,
    coef: [f64; 5],
    offset: f64,
    nodes: &'static [(Node, f64)],
}

const fn def(
    name: &'static str,
    coef: [f64; 5],
    offset: f64,
    nodes: &'static [(Node, f64)],
) -> Def {
    Def {
        name,
        coef,
        offset,
        nodes,
    }
}

use Node::{J1, K1, K2, L2, M1, M2, Mf, Mm, O1, Oo1};

/// The 37 NOAA names. A name not here is skipped (and counted) when a station is read.
pub static ALL: &[Def] = &[
    def("M2", [2.0, -2.0, 2.0, 0.0, 0.0], 0.0, &[(M2, 1.0)]),
    def("S2", [2.0, 0.0, 0.0, 0.0, 0.0], 0.0, &[]),
    def("N2", [2.0, -3.0, 2.0, 1.0, 0.0], 0.0, &[(M2, 1.0)]),
    def("K1", [1.0, 0.0, 1.0, 0.0, 0.0], -90.0, &[(K1, 1.0)]),
    def("M4", [4.0, -4.0, 4.0, 0.0, 0.0], 0.0, &[(M2, 2.0)]),
    def("O1", [1.0, -2.0, 1.0, 0.0, 0.0], 90.0, &[(O1, 1.0)]),
    def("M6", [6.0, -6.0, 6.0, 0.0, 0.0], 0.0, &[(M2, 3.0)]),
    def(
        "MK3",
        [3.0, -2.0, 3.0, 0.0, 0.0],
        -90.0,
        &[(M2, 1.0), (K1, 1.0)],
    ),
    def("S4", [4.0, 0.0, 0.0, 0.0, 0.0], 0.0, &[]),
    def("MN4", [4.0, -5.0, 4.0, 1.0, 0.0], 0.0, &[(M2, 2.0)]),
    def("NU2", [2.0, -3.0, 4.0, -1.0, 0.0], 0.0, &[(M2, 1.0)]),
    def("S6", [6.0, 0.0, 0.0, 0.0, 0.0], 0.0, &[]),
    def("MU2", [2.0, -4.0, 4.0, 0.0, 0.0], 0.0, &[(M2, 1.0)]),
    def("2N2", [2.0, -4.0, 2.0, 2.0, 0.0], 0.0, &[(M2, 1.0)]),
    def("OO1", [1.0, 2.0, 1.0, 0.0, 0.0], -90.0, &[(Oo1, 1.0)]),
    def("LAM2", [2.0, -1.0, 0.0, 1.0, 0.0], 180.0, &[(M2, 1.0)]),
    def("S1", [1.0, 0.0, 0.0, 0.0, 0.0], 0.0, &[]),
    def("M1", [1.0, -1.0, 1.0, 0.0, 0.0], -90.0, &[(M1, 1.0)]),
    def("J1", [1.0, 1.0, 1.0, -1.0, 0.0], -90.0, &[(J1, 1.0)]),
    def("MM", [0.0, 1.0, 0.0, -1.0, 0.0], 0.0, &[(Mm, 1.0)]),
    def("SSA", [0.0, 0.0, 2.0, 0.0, 0.0], 0.0, &[]),
    def("SA", [0.0, 0.0, 1.0, 0.0, 0.0], 0.0, &[]),
    def("MSF", [0.0, 2.0, -2.0, 0.0, 0.0], 0.0, &[(M2, -1.0)]),
    def("MF", [0.0, 2.0, 0.0, 0.0, 0.0], 0.0, &[(Mf, 1.0)]),
    def("RHO", [1.0, -3.0, 3.0, -1.0, 0.0], 90.0, &[(O1, 1.0)]),
    def("Q1", [1.0, -3.0, 1.0, 1.0, 0.0], 90.0, &[(O1, 1.0)]),
    def("T2", [2.0, 0.0, -1.0, 0.0, 1.0], 0.0, &[]),
    def("R2", [2.0, 0.0, 1.0, 0.0, -1.0], 180.0, &[]),
    def("2Q1", [1.0, -4.0, 1.0, 2.0, 0.0], 90.0, &[(O1, 1.0)]),
    def("P1", [1.0, 0.0, -1.0, 0.0, 0.0], 90.0, &[]),
    def("2SM2", [2.0, 2.0, -2.0, 0.0, 0.0], 0.0, &[(M2, -1.0)]),
    def("M3", [3.0, -3.0, 3.0, 0.0, 0.0], 0.0, &[(M2, 1.5)]),
    def("L2", [2.0, -1.0, 2.0, -1.0, 0.0], 180.0, &[(L2, 1.0)]),
    def(
        "2MK3",
        [3.0, -4.0, 3.0, 0.0, 0.0],
        90.0,
        &[(M2, 2.0), (K1, -1.0)],
    ),
    def("K2", [2.0, 0.0, 2.0, 0.0, 0.0], 0.0, &[(K2, 1.0)]),
    def("M8", [8.0, -8.0, 8.0, 0.0, 0.0], 0.0, &[(M2, 4.0)]),
    def("MS4", [4.0, -2.0, 2.0, 0.0, 0.0], 0.0, &[(M2, 1.0)]),
];

/// The constituent called `name` (NOAA's spelling), if we know it.
pub fn find(name: &str) -> Option<&'static Def> {
    ALL.iter().find(|d| d.name == name)
}

impl Def {
    /// The equilibrium argument `V` in degrees at the arguments `a`.
    pub fn argument(&self, a: &Astro) -> f64 {
        let [t, s, h, p, p1] = self.coef;
        (t * a.t + s * a.s + h * a.h + p * a.p + p1 * a.p1 + self.offset).rem_euclid(360.0)
    }

    /// The nodal factor and angle, in degrees, from the nodes' corrections at one time.
    pub fn nodal(&self, nodes: &astro::Nodes) -> astro::Correction {
        let mut f = 1.0;
        let mut u = 0.0;
        for &(node, k) in self.nodes {
            let c = nodes.get(node);
            f *= c.f.powf(k.abs());
            u += k * c.u;
        }
        astro::Correction { f, u }
    }
}
