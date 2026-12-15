//! Any bytes: reading a dashboards file never panics, and what's read writes out and reads back
//! as the same dashboards (ids, names, tiles). Not byte for byte: serde_json may read a huge
//! number in a field we don't use one bit differently after writing it (no float_roundtrip).
#![no_main]

use libfuzzer_sys::fuzz_target;
use settings::dashfile;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(r) = dashfile::read(text) {
        let back = dashfile::read(&dashfile::write(&r.dashboards)).expect("our own output reads");
        assert_eq!(back.left_out, 0, "every dashboard written reads back");
        assert_eq!(back.dashboards.len(), r.dashboards.len());
        for (a, b) in r.dashboards.iter().zip(&back.dashboards) {
            assert_eq!(a["id"], b["id"]);
            assert_eq!(a["name"], b["name"]);
            assert_eq!(a["layouts"].as_array().map(Vec::len), b["layouts"].as_array().map(Vec::len));
        }
    }
});
