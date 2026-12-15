//! UniFFI's binding generator, built from the same UniFFI version as the library it reads:
//! `cargo run -p chartcore-uniffi --bin uniffi-bindgen -- generate --library <.so> --language
//! kotlin --out-dir <dir>`.

fn main() {
    uniffi::uniffi_bindgen_main()
}
