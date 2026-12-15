//! Any bytes as an ENC cell file: `enc::read` must never panic (hard rule 5). The second half of
//! the input is also tried as an update file to the first.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = enc::read(data);
    let (base, update) = data.split_at(data.len() / 2);
    let _ = enc::read_with_updates(base, &[update]);
});
