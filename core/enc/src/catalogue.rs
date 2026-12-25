//! S-57 object class and attribute codes (the S-57 Object Catalogue, Appendix A), for the
//! classes the app reads and draws. Codes checked against GDAL's s57objectclasses.csv and
//! s57attributes.csv (GDAL is MIT-licensed).

/// Object class acronym for a code, if it's one we know.
pub fn class(code: u16) -> Option<&'static str> {
    Some(match code {
        3 => "ACHBRT",
        4 => "ACHARE",
        5 => "BCNCAR",
        6 => "BCNISD",
        7 => "BCNLAT",
        8 => "BCNSAW",
        9 => "BCNSPP",
        11 => "BRIDGE",
        13 => "BUAARE",
        14 => "BOYCAR",
        15 => "BOYINB",
        16 => "BOYISD",
        17 => "BOYLAT",
        18 => "BOYSAW",
        19 => "BOYSPP",
        20 => "CBLARE",
        21 => "CBLOHD",
        22 => "CBLSUB",
        26 => "CAUSWY",
        27 => "CTNARE",
        30 => "COALNE",
        34 => "CONVYR",
        38 => "DAMCON",
        39 => "DAYMAR",
        42 => "DEPARE",
        43 => "DEPCNT",
        41 => "DWRTPT",
        46 => "DRGARE",
        48 => "DMPGRD",
        51 => "FAIRWY",
        53 => "FERYRT",
        47 => "DRYDOC",
        57 => "FLODOC",
        61 => "GATCON",
        65 => "HULKES",
        68 => "ISTZNE",
        71 => "LNDARE",
        73 => "LNDRGN",
        74 => "LNDMRK",
        75 => "LIGHTS",
        82 => "MARCUL",
        83 => "MIPARE",
        84 => "MORFAC",
        86 => "OBSTRN",
        90 => "PILPNT",
        92 => "PIPARE",
        93 => "PIPOHD",
        94 => "PIPSOL",
        95 => "PONTON",
        96 => "PRCARE",
        98 => "PYLONS",
        112 => "RESARE",
        119 => "SEAARE",
        122 => "SLCONS",
        129 => "SOUNDG",
        145 => "TSELNE",
        146 => "TSSBND",
        148 => "TSSLPT",
        149 => "TSSRON",
        150 => "TSEZNE",
        152 => "TWRTPT",
        153 => "UWTROC",
        159 => "WRECKS",
        302 => "M_COVR",
        309 => "M_SDAT",
        _ => return None,
    })
}

/// Attribute acronym for a code, if it's one we know.
pub fn attribute(code: u16) -> Option<&'static str> {
    Some(match code {
        2 => "BCNSHP",
        18 => "CATCOV",
        4 => "BOYSHP",
        8 => "CATACH",
        9 => "CATBRG",
        23 => "CATDPG",
        38 => "CATMFA",
        39 => "CATMPA",
        56 => "CATREA",
        131 => "RESTRN",
        172 => "TRAFIC",
        10 => "CATBUA",
        11 => "CATCBL",
        17 => "CATCON",
        49 => "CATPYL",
        81 => "CONDTN",
        82 => "CONRAD",
        98 => "HORCLR",
        34 => "CATLND",
        35 => "CATLMK",
        59 => "CATSEA",
        83 => "CONVIS",
        94 => "FUNCTN",
        13 => "CATCAM",
        42 => "CATOBS",
        66 => "CATSPM",
        71 => "CATWRK",
        171 => "TOPSHP",
        36 => "CATLAM",
        40 => "CATMOR",
        45 => "CATPLE",
        60 => "CATSLC",
        37 => "CATLIT",
        75 => "COLOUR",
        76 => "COLPAT",
        87 => "DRVAL1",
        88 => "DRVAL2",
        93 => "EXPSOU",
        95 => "HEIGHT",
        102 => "INFORM",
        107 => "LITCHR",
        116 => "OBJNAM",
        117 => "ORIENT",
        125 => "QUASOU",
        133 => "SCAMIN",
        136 => "SECTR1",
        137 => "SECTR2",
        141 => "SIGGRP",
        142 => "SIGPER",
        149 => "STATUS",
        174 => "VALDCO",
        178 => "VALNMR",
        179 => "VALSOU",
        181 => "VERCLR",
        182 => "VERCCL",
        183 => "VERCOP",
        184 => "VERCSA",
        185 => "VERDAT",
        187 => "WATLEV",
        _ => return None,
    })
}

/// A vertical datum (VERDAT, also DSPM's VDAT and SDAT) by code: what depths or heights are
/// measured from. Names as in the S-57 Object Catalogue.
pub fn vertical_datum(code: u8) -> Option<&'static str> {
    Some(match code {
        1 => "Mean low water springs",
        2 => "Mean lower low water springs",
        3 => "Mean sea level",
        4 => "Lowest low water",
        5 => "Mean low water",
        6 => "Lowest low water springs",
        7 => "Approximate mean low water springs",
        8 => "Indian spring low water",
        9 => "Low water springs",
        10 => "Approximate lowest astronomical tide",
        11 => "Nearly lowest low water",
        12 => "Mean lower low water",
        13 => "Low water",
        14 => "Approximate mean low water",
        15 => "Approximate mean lower low water",
        16 => "Mean high water",
        17 => "Mean high water springs",
        18 => "High water",
        19 => "Approximate mean sea level",
        20 => "High water springs",
        21 => "Mean higher high water",
        22 => "Equinoctial spring low water",
        23 => "Lowest astronomical tide",
        24 => "Local datum",
        25 => "International Great Lakes Datum 1985",
        26 => "Mean water level",
        27 => "Lower low water large tide",
        28 => "Higher high water large tide",
        29 => "Nearly highest high water",
        30 => "Highest astronomical tide",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codes from the S-57 Object Catalogue (Appendix A) for the classes and attributes the
    /// chart rests on: a wrong one draws a depth area as something else.
    #[test]
    fn the_catalogues_codes() {
        for (code, acronym) in [
            (4, "ACHARE"),
            (7, "BCNLAT"),
            (17, "BOYLAT"),
            (30, "COALNE"),
            (42, "DEPARE"),
            (43, "DEPCNT"),
            (71, "LNDARE"),
            (75, "LIGHTS"),
            (86, "OBSTRN"),
            (96, "PRCARE"),
            (129, "SOUNDG"),
            (153, "UWTROC"),
            (159, "WRECKS"),
        ] {
            assert_eq!(class(code), Some(acronym), "class {code}");
        }
        for (code, acronym) in [
            (75, "COLOUR"),
            (87, "DRVAL1"),
            (88, "DRVAL2"),
            (116, "OBJNAM"),
            (133, "SCAMIN"),
            (174, "VALDCO"),
            (179, "VALSOU"),
            (187, "WATLEV"),
        ] {
            assert_eq!(attribute(code), Some(acronym), "attribute {code}");
        }
        assert_eq!(class(0), None);
        // A radio calling-in point (RDOCAL), not drawn: it isn't a precautionary area.
        assert_eq!(class(104), None);
        assert_eq!(attribute(0), None);
        assert_eq!(vertical_datum(12), Some("Mean lower low water"));
        assert_eq!(vertical_datum(30), Some("Highest astronomical tide"));
        assert_eq!(vertical_datum(31), None);
    }
}
