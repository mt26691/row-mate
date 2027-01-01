use serde::{Deserialize, Deserializer, Serialize};

use crate::{GroupName, TabId};

/// How the window looked when the human left it. Widths and heights are in the pixels of the design, whatever the
/// screen makes of them.
///
/// It can come from a damaged file. So every number has its range in its type, and one that is missing counts as never
/// chosen. Only the tabs can be wrong: ask the workspace whether they exist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// `None` until the human has moved or resized it.
    pub window: Option<WindowPlace>,
    pub sidebar: Panel<200, 400>,
    /// Nothing draws it before S3.
    pub agent_panel: Panel<260, 480>,
    /// What the left side gets of the width while the window is split, in thousandths.
    pub divider: Within<200, 800>,
    /// The tab on top of the left side. `None` only if it has no tab.
    pub left: Option<TabId>,
    /// The same for the right side. The window is split while that has a tab, and nothing else says so.
    pub right: Option<TabId>,
    /// Where the keyboard is, and where a new tab opens.
    pub focused: Side,
    /// The groups of sources that show only their name. One that no source has means nothing. Ask [`Self::is_folded`].
    #[serde(deserialize_with = "possible_names")]
    pub folded: Vec<GroupName>,
}

impl Layout {
    pub const fn on_top(&self, side: Side) -> Option<TabId> {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    pub(crate) const fn on_top_mut(&mut self, side: Side) -> &mut Option<TabId> {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    pub fn is_folded(&self, group: &GroupName) -> bool {
        self.folded.iter().any(|folded| folded.is_same(group))
    }
}

/// Without those that cannot be a name. They must not cost the human the rest of the layout.
fn possible_names<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<GroupName>, D::Error> {
    let names = Vec::<String>::deserialize(from)?;
    let possible = names.iter().filter_map(|name| GroupName::new(name).ok());
    Ok(possible.collect())
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            window: None,
            sidebar: Panel::shown(256),
            agent_panel: Panel::shown(300),
            divider: Within::new(500),
            left: None,
            right: None,
            focused: Side::Left,
            folded: Vec::new(),
        }
    }
}

/// Which half of a split window. Without a split, every tab is on the left.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub enum Side {
    #[default]
    Left,
    Right,
}

impl Side {
    pub const fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// A panel at the edge of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Panel<const MIN: i32, const MAX: i32> {
    /// What the human wants. A split or a narrow window can hide it all the same. That follows from the width and is not
    /// written here, or the panel would stay away once there is room again.
    pub shown: bool,
    pub width: Within<MIN, MAX>,
}

impl<const MIN: i32, const MAX: i32> Panel<MIN, MAX> {
    pub const fn shown(width: i32) -> Self {
        Self {
            shown: true,
            width: Within::new(width),
        }
    }
}

/// Where the window was. Nothing here promises that one can see it there: the display may be gone or smaller now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlace {
    /// The name that the system gives this display at every start. `None` if it gives none.
    ///
    /// Needed beside the position, because macOS counts from the corner of the display and X11 from that of all
    /// displays together.
    pub display: Option<String>,
    pub x: Within<-100_000, 100_000>,
    pub y: Within<-100_000, 100_000>,
    /// At least as large as the smallest window of the design.
    pub width: Within<1_240, 100_000>,
    pub height: Within<680, 100_000>,
    /// The numbers above are those to go back to, if it fills the screen.
    pub fills: Fills,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fills {
    #[default]
    Nothing,
    /// As large as the screen allows beside its bars.
    Desktop,
    WholeScreen,
}

/// A whole number from `MIN` to `MAX`. Anything else becomes the nearest of them, also when it is read from a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "i64")]
pub struct Within<const MIN: i32, const MAX: i32>(i32);

impl<const MIN: i32, const MAX: i32> Within<MIN, MAX> {
    pub const fn new(number: i32) -> Self {
        // `Ord::clamp` is not `const`.
        if number < MIN {
            Self(MIN)
        } else if number > MAX {
            Self(MAX)
        } else {
            Self(number)
        }
    }

    pub const fn get(self) -> i32 {
        self.0
    }
}

impl<const MIN: i32, const MAX: i32> From<i64> for Within<MIN, MAX> {
    fn from(number: i64) -> Self {
        let nearest = if number < 0 { i32::MIN } else { i32::MAX };
        Self::new(number.try_into().unwrap_or(nearest))
    }
}
