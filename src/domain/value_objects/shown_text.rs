//! Text that another computer or a file wrote, made safe to show.

/// `name` without control and direction characters, which could make it read as
/// something else; `None` when nothing is left.
pub fn readable(name: &str) -> Option<String> {
    let shown: String = name
        .chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
                        | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
                )
        })
        .collect();
    let shown = shown.trim();
    (!shown.is_empty()).then(|| shown.to_owned())
}
