//! Plugin infrastructure. Plugin input and output are untrusted (`SECURITY.md` §9).

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by plugin install and uninstall (item 16)")
)]
pub mod storage;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the plugin runtime host (item 15)")
)]
pub mod runtime;
