//! The sun and moon's mean positions, and the nodal corrections that follow from the moon's
//! orbit. All angles are in degrees unless a name says radians.
//!
//! The formulas are the published ones: the mean longitudes are the Astronomical Almanac's
//! polynomials (J2000), and the nodal factors `f` and angles `u` are Schureman's (*Manual of
//! Harmonic Analysis and Prediction of Tides*, 1958, a US government publication) as NOAA's
//! predictions use them. Nothing here is taken from XTide or other GPL code (hard rule 1, 2).

/// Unix seconds of the J2000.0 epoch's Julian date, 2451545.0 (2000-01-01 12:00 TT).
const J2000_UNIX: f64 = 946_728_000.0;

/// The arguments at one instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Astro {
    /// Hour angle of the mean sun at Greenwich, `T`: 180° at midnight UT, 15° more each hour.
    pub t: f64,
    /// Mean longitude of the moon.
    pub s: f64,
    /// Mean longitude of the sun.
    pub h: f64,
    /// Longitude of the moon's perigee.
    pub p: f64,
    /// Longitude of the moon's ascending node.
    pub n: f64,
    /// Longitude of the sun's perigee.
    pub p1: f64,
}

/// The middle of the UTC calendar year that contains `unix`, as unix seconds: where NOAA fixes
/// the nodal corrections for a year's predictions.
pub fn mid_year(unix: f64) -> f64 {
    use units::calendar::{civil_from_days, days_from_civil};
    // A time that isn't a number, or past a million years, gives the clamped year's middle,
    // worked out at once rather than year by year.
    let days = (unix / 86_400.0).floor() as i64;
    let (year, _, _) = civil_from_days(days);
    let (a, b) = (days_from_civil(year, 1, 1), days_from_civil(year + 1, 1, 1));
    ((a + b) as f64 / 2.0) * 86_400.0
}

fn wrap(deg: f64) -> f64 {
    deg.rem_euclid(360.0)
}

/// The arguments at `unix` seconds (UT; the difference from the dynamical time the polynomials
/// are in is about a minute, which moves the moon by well under 0.1°).
pub fn at(unix: f64) -> Astro {
    // Julian centuries from J2000.
    let c = (unix - J2000_UNIX) / (86_400.0 * 36_525.0);
    let hours = unix.rem_euclid(86_400.0) / 3600.0;
    Astro {
        t: wrap(180.0 + 15.0 * hours),
        s: wrap(218.316_447_7 + 481_267.881_234_21 * c - 0.001_578_6 * c * c),
        h: wrap(280.466_46 + 36_000.769_83 * c + 0.000_303_2 * c * c),
        p: wrap(83.353_246_5 + 4_069.013_728_7 * c - 0.010_32 * c * c),
        n: wrap(125.044_547_9 - 1_934.136_289_1 * c + 0.002_075_4 * c * c),
        p1: wrap(282.937_35 + 1.719_46 * c + 0.000_46 * c * c),
    }
}

/// Which nodal correction a constituent follows (Schureman's numbering in the comments).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Node {
    /// M2 and the constituents that follow it (formula 78).
    M2,
    /// O1 (formula 75).
    O1,
    /// K1 (formula 227).
    K1,
    /// K2 (formula 235).
    K2,
    /// J1 (formula 76).
    J1,
    /// OO1 (formula 77).
    Oo1,
    /// Mf (formula 74).
    Mf,
    /// Mm (formula 73).
    Mm,
    /// L2 (formula 215).
    L2,
    /// M1 (formula 206).
    M1,
}

/// A nodal factor and angle (degrees): the amplitude is multiplied by `f` and the phase moved
/// by `u`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Correction {
    pub f: f64,
    pub u: f64,
}

/// Schureman's I, ν, ξ, ν', 2ν'' and P for the node `n_deg` and the perigee `p_deg`, in radians.
struct Angles {
    i: f64,
    nu: f64,
    xi: f64,
    nu_p: f64,
    nu_pp2: f64,
    p: f64,
}

fn angles(n_deg: f64, p_deg: f64) -> Angles {
    let n = n_deg.to_radians();
    // Inclination of the moon's orbit to the equator (formula 191).
    let i = (0.913_694_9 - 0.035_692_6 * n.cos()).acos();
    // Longitude in the moon's orbit of the intersection, ν (formula 192).
    let nu = (0.089_705_6 * n.sin() / i.sin()).asin();
    // ξ (formula 194), written with the half-angle tangent.
    let xi = n - 2.0 * (0.644_12 * (n / 2.0).tan()).atan() - nu;
    // ν' (formula 224) and 2ν'' (formula 232).
    let nu_p = ((2.0 * i).sin() * nu.sin()).atan2((2.0 * i).sin() * nu.cos() + 0.334_7);
    let nu_pp2 =
        (i.sin().powi(2) * (2.0 * nu).sin()).atan2(i.sin().powi(2) * (2.0 * nu).cos() + 0.072_7);
    Angles {
        i,
        nu,
        xi,
        nu_p,
        nu_pp2,
        p: p_deg.to_radians() - xi,
    }
}

/// Every node's correction for the moon's node and perigee at one time. The angles behind them
/// are worked out once here, not once for each constituent that uses them.
pub struct Nodes([Correction; 10]);

impl Nodes {
    pub fn at(a: &Astro) -> Nodes {
        let an = angles(a.n, a.p);
        Nodes(
            [
                Node::M2,
                Node::O1,
                Node::K1,
                Node::K2,
                Node::J1,
                Node::Oo1,
                Node::Mf,
                Node::Mm,
                Node::L2,
                Node::M1,
            ]
            .map(|n| correction(n, &an)),
        )
    }

    pub fn get(&self, node: Node) -> Correction {
        // `node as usize` is the variant's place in the enum, the order above, so it's always
        // there; no correction otherwise.
        self.0
            .get(node as usize)
            .copied()
            .unwrap_or(Correction { f: 1.0, u: 0.0 })
    }
}

/// The correction for `node`, from the moon's angles `a`.
fn correction(node: Node, a: &Angles) -> Correction {
    let (i, nu, xi) = (a.i, a.nu, a.xi);
    let half = (i / 2.0).cos();
    let (f, u) = match node {
        Node::M2 => (half.powi(4) / 0.915_4, 2.0 * xi - 2.0 * nu),
        Node::O1 => (i.sin() * half.powi(2) / 0.380_0, 2.0 * xi - nu),
        Node::K1 => (
            (0.896_5 * (2.0 * i).sin().powi(2) + 0.600_1 * (2.0 * i).sin() * nu.cos() + 0.100_6)
                .sqrt(),
            -a.nu_p,
        ),
        Node::K2 => (
            (19.044_4 * i.sin().powi(4) + 2.770_2 * i.sin().powi(2) * (2.0 * nu).cos() + 0.098_1)
                .sqrt(),
            -a.nu_pp2,
        ),
        Node::J1 => ((2.0 * i).sin() / 0.721_4, -nu),
        Node::Oo1 => (i.sin() * (i / 2.0).sin().powi(2) / 0.016_4, -2.0 * xi - nu),
        Node::Mf => (i.sin().powi(2) / 0.157_8, -2.0 * xi),
        Node::Mm => ((2.0 / 3.0 - i.sin().powi(2)) / 0.502_1, 0.0),
        Node::L2 => {
            let t2 = (i / 2.0).tan().powi(2);
            let p2 = 2.0 * a.p;
            // 1/Ra and R (formulas 213, 214).
            let inv_ra = (1.0 - 12.0 * t2 * p2.cos() + 36.0 * t2 * t2).sqrt();
            let r = p2.sin().atan2(1.0 / (6.0 * t2) - p2.cos());
            (half.powi(4) / 0.915_4 * inv_ra, 2.0 * xi - 2.0 * nu - r)
        }
        Node::M1 => {
            let p = a.p;
            // 1/Qa and Q (formulas 197, 198).
            let inv_qa = (2.310 + 1.435 * (2.0 * p).cos()).sqrt();
            let q = (((5.0 * i.cos() - 1.0) / (7.0 * i.cos() + 1.0)) * p.tan()).atan();
            // The sign of the arctangent needs the quadrant of P.
            let q = if p.cos() < 0.0 {
                q + std::f64::consts::PI
            } else {
                q
            };
            (i.sin() * half.powi(2) / 0.380_0 * inv_qa, xi - nu + q)
        }
    };
    Correction {
        f,
        u: u.to_degrees(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The nodal factors at the node's two extremes, against Schureman's Table 14 (Manual of
    /// Harmonic Analysis and Prediction of Tides, 1958): with the moon's node at the vernal
    /// equinox (N = 0°) M2 is at its smallest and O1 and K1 at their largest, half a nodal
    /// cycle later the other way round; the phase corrections are then 0.
    #[test]
    fn nodal_factors_at_the_extremes_are_schuremans() {
        let f = |n_deg: f64, node| correction(node, &angles(n_deg, 0.0));
        for (node, at_0, at_180) in [
            (Node::M2, 0.963, 1.038),
            (Node::O1, 1.183, 0.806),
            (Node::K1, 1.113, 0.882),
        ] {
            assert!(
                (f(0.0, node).f - at_0).abs() < 0.002,
                "{node:?} {:?}",
                f(0.0, node)
            );
            assert!(
                (f(180.0, node).f - at_180).abs() < 0.002,
                "{node:?} {:?}",
                f(180.0, node)
            );
            for n in [0.0, 180.0] {
                let u = f(n, node).u;
                assert!(
                    u.abs() < 1e-9 || (u.abs() - 360.0).abs() < 1e-9,
                    "{node:?} u {u}"
                );
            }
        }
    }

    /// The middle of the year: July 2 at noon in a common year, at midnight going into July 2
    /// in a leap year, whatever moment of the year is given.
    #[test]
    fn the_middle_of_the_year() {
        // 2026-07-02 12:00 UTC.
        let mid_2026 = 1_782_993_600.0;
        for t in [1_767_225_600.0, 1_782_000_000.0, 1_798_761_599.0] {
            assert_eq!(mid_year(t), mid_2026, "{t}");
        }
        // 2024 (leap): 2024-07-02 00:00 UTC.
        assert_eq!(mid_year(1_704_067_200.0), 1_719_878_400.0);
        // Before 1970.
        assert_eq!(mid_year(-1.0), mid_year(-86_400.0 * 100.0));
        assert!(mid_year(f64::NAN).is_finite());
        assert!(mid_year(1e20).is_finite());
    }

    #[test]
    fn each_node_finds_its_own_correction() {
        let a = at(1.78e9);
        let an = angles(a.n, a.p);
        let nodes = Nodes::at(&a);
        for n in [
            Node::M2,
            Node::O1,
            Node::K1,
            Node::K2,
            Node::J1,
            Node::Oo1,
            Node::Mf,
            Node::Mm,
            Node::L2,
            Node::M1,
        ] {
            assert_eq!(nodes.get(n), correction(n, &an), "{n:?}");
        }
    }
}
