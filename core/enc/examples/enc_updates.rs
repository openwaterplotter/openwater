//! Print what an S-57 update file asks for, record by record (for debugging updates):
//!
//!   cargo run -p enc --example enc_updates -- <cell.001>

use enc::iso8211::{self, Cursor};

fn main() -> Result<(), enc::Error> {
    let path = std::env::args().nth(1).unwrap_or_default();
    let bytes = std::fs::read(&path)?;
    for r in iso8211::records(&bytes)? {
        let tags: Vec<&str> = r.fields.iter().map(|f| f.tag).collect();
        let head = if let Some(f) = r.field("FRID") {
            let mut c = Cursor::new(f.data);
            let (rcnm, rcid, prim, grup, objl, rver, ruin) = (
                c.u8("")?,
                c.u32("")?,
                c.u8("")?,
                c.u8("")?,
                c.u16("")?,
                c.u16("")?,
                c.u8("")?,
            );
            format!(
                "FRID {rcnm}/{rcid} prim {prim} grup {grup} objl {objl} rver {rver} ruin {ruin}"
            )
        } else if let Some(f) = r.field("VRID") {
            let mut c = Cursor::new(f.data);
            let (rcnm, rcid, rver, ruin) = (c.u8("")?, c.u32("")?, c.u16("")?, c.u8("")?);
            format!("VRID {rcnm}/{rcid} rver {rver} ruin {ruin}")
        } else {
            tags.first().copied().unwrap_or("?").to_string()
        };
        let mut controls = Vec::new();
        for tag in ["FSPC", "VRPC", "SGCC", "FFPC"] {
            if let Some(f) = r.field(tag) {
                let mut c = Cursor::new(f.data);
                controls.push(format!(
                    "{tag}({} @{} n{})",
                    c.u8("")?,
                    c.u16("")?,
                    c.u16("")?
                ));
            }
        }
        let sizes: Vec<String> = r
            .fields
            .iter()
            .map(|f| format!("{}:{}", f.tag, f.data.len()))
            .collect();
        println!("{head}  {}  [{}]", controls.join(" "), sizes.join(" "));
    }
    Ok(())
}
