// SPDX-License-Identifier: GPL-3.0-only

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_px3.rs"));
}

fn main() {
    let _ = (tmt_ai::core_crate_name(), embedded::EMBEDDED_PX3.len());
}
