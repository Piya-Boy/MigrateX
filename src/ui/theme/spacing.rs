//! Spacing scale, radii, and layout sizes (`DESIGN.md` §2, §4.3). Values are egui points.

/// 4px base scale.
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_6: f32 = 24.0;
pub const SPACE_8: f32 = 32.0;
pub const SPACE_12: f32 = 48.0;
/// Half steps the mockups write inline (`gap:2px`, `gap:6px`, `gap:10px`,
/// `margin-top:14px`).
pub const SPACE_0_5: f32 = 2.0;
pub const SPACE_1_5: f32 = 6.0;
pub const SPACE_2_5: f32 = 10.0;
pub const SPACE_3_5: f32 = 14.0;

/// `.page{gap:20px}` between a page's sections.
pub const PAGE_GAP: f32 = 20.0;
pub const CONTENT_PADDING: f32 = SPACE_6;
/// Lower bound of the 16–20px card padding range.
pub const CARD_PADDING: f32 = SPACE_4;
pub const TOPBAR_HEIGHT: f32 = 56.0;
pub const CARD_RADIUS: u8 = 10;
pub const BUTTON_RADIUS: u8 = 7;

pub const SIDEBAR_EXPANDED_WIDTH: f32 = 240.0;
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 64.0;
