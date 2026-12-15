//! The lookup codes in the PGNs we read, as enums. A code with no name here comes through
//! as `Other`, so nothing a device sends is lost. Names and numbers: canboat's PGN database
//! (Apache-2.0), read as a specification.

/// An enum of a PGN's codes, with `from_code` and `code` to go between them. `Other(n)` for
/// a named code's own number reads back as the named one.
macro_rules! codes {
    (
        $(#[$meta:meta])*
        $name:ident { $($(#[$vmeta:meta])* $variant:ident = $code:literal,)* }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {
            $($(#[$vmeta])* $variant,)*
            /// A code without a name here, as sent.
            Other(u8),
        }

        impl $name {
            pub(crate) fn from_code(code: u8) -> Self {
                match code {
                    $($code => Self::$variant,)*
                    other => Self::Other(other),
                }
            }

            pub(crate) fn code(self) -> u8 {
                match self {
                    $(Self::$variant => $code,)*
                    Self::Other(code) => code,
                }
            }
        }
    };
}

codes! {
    /// What a tank holds (PGN 127505).
    Fluid {
        Fuel = 0,
        FreshWater = 1,
        GrayWater = 2,
        LiveWell = 3,
        Oil = 4,
        BlackWater = 5,
        Gasoline = 6,
    }
}

codes! {
    /// What a DC source is (PGN 127506).
    DcType {
        Battery = 0,
        Alternator = 1,
        Converter = 2,
        SolarCell = 3,
        WindGenerator = 4,
    }
}

codes! {
    /// How a GNSS position was found (PGN 129029).
    GnssMethod {
        NoFix = 0,
        Gnss = 1,
        Dgnss = 2,
        Precise = 3,
        RtkFixed = 4,
        RtkFloat = 5,
        /// Dead reckoning.
        Estimated = 6,
        Manual = 7,
        Simulated = 8,
    }
}

codes! {
    /// Where a temperature was measured (PGNs 130311, 130312 and 130316).
    TemperatureSource {
        Sea = 0,
        Outside = 1,
        Inside = 2,
        EngineRoom = 3,
        MainCabin = 4,
        LiveWell = 5,
        BaitWell = 6,
        Refrigeration = 7,
        Heating = 8,
        DewPoint = 9,
        Freezer = 13,
        ExhaustGas = 14,
    }
}

codes! {
    /// Where a humidity was measured (PGN 130311).
    HumiditySource {
        Inside = 0,
        Outside = 1,
    }
}

codes! {
    /// What a pressure is of (PGN 130314).
    PressureSource {
        Atmospheric = 0,
        Water = 1,
        Steam = 2,
        CompressedAir = 3,
        Hydraulic = 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_reads_back_as_itself() {
        for c in 0..=u8::MAX {
            assert_eq!(Fluid::from_code(c).code(), c);
            assert_eq!(TemperatureSource::from_code(c).code(), c);
        }
        assert_eq!(Fluid::from_code(2), Fluid::GrayWater);
        assert_eq!(Fluid::from_code(9), Fluid::Other(9));
        assert_eq!(
            TemperatureSource::from_code(14),
            TemperatureSource::ExhaustGas
        );
    }
}
