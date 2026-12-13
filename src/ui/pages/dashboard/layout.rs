//! The Dashboard's widget layout (`DESIGN.md` §6.2): which widgets show, in what order,
//! at what size. Saved between runs; a stored layout is untrusted and replaced by the
//! default unless it names every widget exactly once.

use crate::ui::theme::icons::Icon;

/// The eight widgets of `Dashboard.dc.html` (`META`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetId {
    Overview,
    Devices,
    Packages,
    Activity,
    System,
    Quick,
    ActiveJob,
    Attention,
}

impl WidgetId {
    pub const ALL: [WidgetId; 8] = [
        WidgetId::Overview,
        WidgetId::Devices,
        WidgetId::Packages,
        WidgetId::Activity,
        WidgetId::System,
        WidgetId::Quick,
        WidgetId::ActiveJob,
        WidgetId::Attention,
    ];

    pub fn title(self) -> &'static str {
        match self {
            WidgetId::Overview => "Migration Overview",
            WidgetId::Devices => "Connected Devices",
            WidgetId::Packages => "Packages & Storage",
            WidgetId::Activity => "Migration Activity",
            WidgetId::System => "System Status",
            WidgetId::Quick => "Quick Actions",
            WidgetId::ActiveJob => "Active Job",
            WidgetId::Attention => "Needs Attention",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            WidgetId::Overview => Icon::Migrate,
            WidgetId::Devices => Icon::Devices,
            WidgetId::Packages => Icon::Package,
            WidgetId::Activity => Icon::History,
            WidgetId::System => Icon::Cpu,
            WidgetId::Quick => Icon::Zap,
            WidgetId::ActiveJob => Icon::Loader,
            WidgetId::Attention => Icon::Alert,
        }
    }

    /// Activity and System Status refresh on their own (`live`).
    pub fn live(self) -> bool {
        matches!(self, WidgetId::Activity | WidgetId::System)
    }

    fn key(self) -> &'static str {
        match self {
            WidgetId::Overview => "overview",
            WidgetId::Devices => "devices",
            WidgetId::Packages => "packages",
            WidgetId::Activity => "activity",
            WidgetId::System => "system",
            WidgetId::Quick => "quick",
            WidgetId::ActiveJob => "activejob",
            WidgetId::Attention => "attention",
        }
    }
}

/// A widget's width on the 12-column grid (`w-s` to `w-x`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Small,
    Medium,
    Large,
    Full,
}

impl Span {
    /// The size picker's order: `S`, `M`, `L`, `XL`.
    pub const ALL: [Span; 4] = [Span::Small, Span::Medium, Span::Large, Span::Full];

    /// The picker's label and its `title`.
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Span::Small => ("S", "Small"),
            Span::Medium => ("M", "Medium"),
            Span::Large => ("L", "Large"),
            Span::Full => ("XL", "Full width"),
        }
    }

    /// Columns out of 12 when the grid is `width` wide (`.dash` container queries).
    pub fn columns(self, width: f32) -> usize {
        if width <= 620.0 {
            12
        } else if width <= 980.0 {
            match self {
                Span::Small | Span::Medium => 6,
                Span::Large | Span::Full => 12,
            }
        } else {
            match self {
                Span::Small => 4,
                Span::Medium => 6,
                Span::Large => 8,
                Span::Full => 12,
            }
        }
    }

    fn key(self) -> &'static str {
        match self {
            Span::Small => "s",
            Span::Medium => "m",
            Span::Large => "l",
            Span::Full => "x",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Shown,
    /// Out of the grid, listed in Customize mode to show again.
    Hidden,
    /// Out of the grid, offered by Add widget.
    Removed,
}

impl Visibility {
    fn key(self) -> &'static str {
        match self {
            Visibility::Shown => "shown",
            Visibility::Hidden => "hidden",
            Visibility::Removed => "removed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub id: WidgetId,
    pub span: Span,
    pub visibility: Visibility,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    slots: Vec<Slot>,
}

impl Default for Layout {
    /// `dashDefault`: six widgets shown, Active Job and Needs Attention removed.
    fn default() -> Self {
        let slot = |id, span, visibility| Slot {
            id,
            span,
            visibility,
        };
        Self {
            slots: vec![
                slot(WidgetId::Overview, Span::Medium, Visibility::Shown),
                slot(WidgetId::Devices, Span::Medium, Visibility::Shown),
                slot(WidgetId::Packages, Span::Large, Visibility::Shown),
                slot(WidgetId::Quick, Span::Small, Visibility::Shown),
                slot(WidgetId::Activity, Span::Medium, Visibility::Shown),
                slot(WidgetId::System, Span::Medium, Visibility::Shown),
                slot(WidgetId::ActiveJob, Span::Medium, Visibility::Removed),
                slot(WidgetId::Attention, Span::Medium, Visibility::Removed),
            ],
        }
    }
}

impl Layout {
    /// The widgets in the grid, in order.
    pub fn shown(&self) -> impl Iterator<Item = &Slot> {
        self.slots
            .iter()
            .filter(|s| s.visibility == Visibility::Shown)
    }

    /// The slot `id` holds, with its span and visibility.
    pub fn slot(&self, id: WidgetId) -> Option<Slot> {
        self.slots.iter().find(|s| s.id == id).copied()
    }

    pub fn with(&self, visibility: Visibility) -> impl Iterator<Item = WidgetId> + '_ {
        self.slots
            .iter()
            .filter(move |s| s.visibility == visibility)
            .map(|s| s.id)
    }

    /// `dashVis`.
    pub fn set_visibility(&mut self, id: WidgetId, visibility: Visibility) {
        if let Some(slot) = self.slots.iter_mut().find(|s| s.id == id) {
            slot.visibility = visibility;
        }
    }

    /// `dashSpan`.
    pub fn set_span(&mut self, id: WidgetId, span: Span) {
        if let Some(slot) = self.slots.iter_mut().find(|s| s.id == id) {
            slot.span = span;
        }
    }

    /// `dashShift`: swaps the widget with its neighbor in the whole list (hidden and
    /// removed widgets included), `-1` earlier or `1` later; nothing past either end.
    pub fn shift(&mut self, id: WidgetId, dir: isize) {
        let Some(i) = self.slots.iter().position(|s| s.id == id) else {
            return;
        };
        if let Some(j) = i.checked_add_signed(dir).filter(|&j| j < self.slots.len()) {
            self.slots.swap(i, j);
        }
    }

    /// `dashMove`: takes `from` out and puts it at `to`'s index (a drop on a widget).
    pub fn move_to(&mut self, from: WidgetId, to: WidgetId) {
        let i = self.slots.iter().position(|s| s.id == from);
        let j = self.slots.iter().position(|s| s.id == to);
        if let (Some(i), Some(j)) = (i, j)
            && i != j
        {
            let slot = self.slots.remove(i);
            self.slots.insert(j, slot);
        }
    }

    /// `overview:m:shown;devices:m:shown;…`, in order.
    pub fn encode(&self) -> String {
        self.slots
            .iter()
            .map(|s| format!("{}:{}:{}", s.id.key(), s.span.key(), s.visibility.key()))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// A stored layout, or `None` unless it lists every widget exactly once with a known
    /// size and visibility.
    pub fn decode(text: &str) -> Option<Self> {
        let parse = |entry: &str| -> Option<Slot> {
            let mut parts = entry.split(':');
            let (id, span, visibility) = (parts.next()?, parts.next()?, parts.next()?);
            if parts.next().is_some() {
                return None;
            }
            Some(Slot {
                id: *WidgetId::ALL.iter().find(|w| w.key() == id)?,
                span: *Span::ALL.iter().find(|s| s.key() == span)?,
                visibility: *[Visibility::Shown, Visibility::Hidden, Visibility::Removed]
                    .iter()
                    .find(|v| v.key() == visibility)?,
            })
        };
        let slots = text.split(';').map(parse).collect::<Option<Vec<_>>>()?;
        let complete = slots.len() == WidgetId::ALL.len()
            && WidgetId::ALL
                .iter()
                .all(|id| slots.iter().filter(|s| s.id == *id).count() == 1);
        complete.then_some(Self { slots })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(layout: &Layout) -> Vec<WidgetId> {
        layout.slots.iter().map(|s| s.id).collect()
    }

    /// `dashShift` swaps neighbors and stops at the ends; `dashMove` splices.
    #[test]
    fn shifting_and_moving_reorder_the_list() {
        use WidgetId::*;
        let mut l = Layout::default();
        l.shift(Overview, -1);
        assert_eq!(l, Layout::default());
        l.shift(Overview, 1);
        assert_eq!(order(&l)[..3], [Devices, Overview, Packages]);
        l.shift(Attention, 1);
        assert_eq!(order(&l)[7], Attention);
        // Moving later puts it where the target was; the target moves up.
        let mut l = Layout::default();
        l.move_to(Overview, Quick);
        assert_eq!(order(&l)[..4], [Devices, Packages, Quick, Overview]);
        // Moving earlier puts it before the target.
        let mut l = Layout::default();
        l.move_to(System, Devices);
        assert_eq!(order(&l)[..3], [Overview, System, Devices]);
        l.move_to(System, System);
        assert_eq!(order(&l)[..3], [Overview, System, Devices]);
    }

    #[test]
    fn a_new_span_survives_encoding() {
        let mut l = Layout::default();
        l.set_span(WidgetId::Quick, Span::Full);
        assert!(l.encode().contains("quick:x:shown"));
        assert_eq!(Layout::decode(&l.encode()), Some(l));
    }

    #[test]
    fn spans_follow_the_container_queries() {
        assert_eq!(Span::Small.columns(1152.0), 4);
        assert_eq!(Span::Large.columns(981.0), 8);
        assert_eq!(Span::Small.columns(980.0), 6);
        assert_eq!(Span::Large.columns(700.0), 12);
        assert_eq!(Span::Medium.columns(620.0), 12);
    }

    #[test]
    fn a_layout_survives_encoding() {
        let mut layout = Layout::default();
        layout.set_visibility(WidgetId::Attention, Visibility::Shown);
        layout.set_visibility(WidgetId::Quick, Visibility::Hidden);
        assert_eq!(Layout::decode(&layout.encode()), Some(layout));
        assert!(
            Layout::default()
                .encode()
                .starts_with("overview:m:shown;devices:m:shown;packages:l:shown;quick:s:shown")
        );
    }

    #[test]
    fn a_stored_layout_must_name_every_widget_once() {
        let good = Layout::default().encode();
        assert!(Layout::decode(&good).is_some());
        for bad in [
            String::new(),
            good.replacen("devices", "overview", 1),
            good.replacen(";attention:m:removed", "", 1),
            good.clone() + ";quick:s:shown",
            good.replacen("overview:m", "overview:z", 1),
            good.replacen("overview:m:shown", "overview:m:gone", 1),
            good.replacen("overview:m:shown", "overview:m:shown:x", 1),
            good.replacen("overview", "unknown", 1),
        ] {
            assert_eq!(Layout::decode(&bad), None, "{bad}");
        }
    }
}
