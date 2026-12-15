//! Any bytes as NOAA's chart catalogue (ENCProdCat.xml), downloaded from the internet: the
//! parser must never panic (hard rule 5).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = charts::catalogue::parse_noaa(&String::from_utf8_lossy(data));
});
