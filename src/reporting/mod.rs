//! Reports and the six completion states (`SPEC.md` §18).

pub mod csv;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the Reports page export (item 16)")
)]
pub mod export;
pub mod html;
pub mod json;
mod labels;
