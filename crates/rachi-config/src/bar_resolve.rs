//! The bar's user layer laid over a base (spec 05.10).

use crate::bar::{
    Background, Bar, Edit, Islands, Lane, Lanes, Look, Notifications, Position, Preset, Resolved,
    Warning,
};

/// `bar.opacity` when nothing says otherwise (D-005).
const OPACITY: f64 = 0.9;

/// The islands of the bar (D-006, D-007) in the order on the screen: the lane, the name of the island and
/// its modules, by the names the shell gives them. An island is what a press opens as one, so a module is
/// ordered within its island and does not leave it; the strip and the floating bar keep the same groups.
const ISLANDS: &[(Lane, &str, &[&str])] = &[
    (Lane::Start, "workspaces", &["workspaces"]),
    (Lane::Start, "notifications", &["notifications"]),
    (Lane::Start, "agents", &["agentsUsage", "agentsReset"]),
    (
        Lane::Center,
        "center",
        &["media", "clock", "date", "timer", "bars"],
    ),
    (
        Lane::End,
        "end",
        &["microphone", "layout", "network", "volume", "battery"],
    ),
];

/// Where a module of the bar is at home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Home {
    pub lane: Lane,
    pub island: &'static str,
    /// The place of the island among the islands of the bar.
    order: usize,
}

/// Why lanes cannot be drawn as they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Misplaced {
    /// The bar has no such module.
    Unknown(String),
    /// The module stands in a lane that is not the lane of its island.
    Lane(String),
    /// The module stands among the modules of another island.
    Island(String),
}

impl Lane {
    /// The name as the commands and `bar.toml` write it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
        }
    }
}

impl Lanes {
    /// The modules of the first release (05.10, D-006) by lane, in the order of the islands. The ids
    /// are the base's data; later bases may add.
    pub fn standard() -> Self {
        let mut lanes = Self::default();
        for (lane, _, modules) in ISLANDS {
            lanes
                .lane_mut(*lane)
                .extend(modules.iter().map(|id| (*id).to_owned()));
        }
        lanes
    }

    /// The island a module of the bar belongs to; `None` for an id the bar does not have.
    pub fn home_of(id: &str) -> Option<Home> {
        ISLANDS
            .iter()
            .enumerate()
            .find(|(_, (_, _, modules))| modules.contains(&id))
            .map(|(order, (lane, island, _))| Home {
                lane: *lane,
                island,
                order,
            })
    }

    /// The first module the shell cannot draw where these lanes put it: every module stands in the lane
    /// of its island, and the modules of an island stand together, the islands in their order.
    pub fn misplaced(&self) -> Option<Misplaced> {
        for (lane, modules) in [
            (Lane::Start, &self.start),
            (Lane::Center, &self.center),
            (Lane::End, &self.end),
        ] {
            let mut reached = 0;
            for id in modules {
                let Some(home) = Self::home_of(id) else {
                    return Some(Misplaced::Unknown(id.clone()));
                };
                if home.lane != lane {
                    return Some(Misplaced::Lane(id.clone()));
                }
                if home.order < reached {
                    return Some(Misplaced::Island(id.clone()));
                }
                reached = home.order;
            }
        }
        None
    }

    fn lane_mut(&mut self, lane: Lane) -> &mut Vec<String> {
        match lane {
            Lane::Start => &mut self.start,
            Lane::Center => &mut self.center,
            Lane::End => &mut self.end,
        }
    }

    fn take(&mut self, id: &str) -> bool {
        let mut found = false;
        for lane in [&mut self.start, &mut self.center, &mut self.end] {
            let before = lane.len();
            lane.retain(|present| present != id);
            found |= lane.len() != before;
        }
        found
    }

    /// Whether `id` is in any lane.
    pub fn contains(&self, id: &str) -> bool {
        [&self.start, &self.center, &self.end]
            .iter()
            .any(|lane| lane.iter().any(|present| present == id))
    }

    fn place(&mut self, id: &str, lane: Lane, after: Option<&str>) {
        let modules = self.lane_mut(lane);
        let index = match after {
            None => 0,
            Some(anchor) => modules
                .iter()
                .position(|present| present == anchor)
                .map_or(modules.len(), |at| at + 1),
        };
        modules.insert(index, id.to_owned());
    }

    /// The module an edit names in `after` to land at `index` of `lane`
    /// (`None`: first). Counted without `skipping`, the module that is about
    /// to move; an index past the end means the end.
    pub fn anchor(&self, lane: Lane, index: usize, skipping: Option<&str>) -> Option<String> {
        let modules = match lane {
            Lane::Start => &self.start,
            Lane::Center => &self.center,
            Lane::End => &self.end,
        };
        let others: Vec<&String> = modules
            .iter()
            .filter(|present| Some(present.as_str()) != skipping)
            .collect();
        let before = index.checked_sub(1)?;
        others
            .get(before.min(others.len().checked_sub(1)?))
            .map(|id| (*id).clone())
    }

    /// The lanes with `edits` replayed in order. An edit that no longer
    /// finds what it names does nothing; a module is never shown twice.
    pub fn edited(&self, edits: &[Edit]) -> Self {
        let mut lanes = self.clone();
        for edit in edits {
            match edit {
                Edit::Add { id, lane, after } => {
                    if !lanes.contains(id) {
                        lanes.place(id, *lane, after.as_deref());
                    }
                }
                Edit::Remove { id } => {
                    lanes.take(id);
                }
                Edit::Move { id, lane, after } => {
                    lanes.take(id);
                    lanes.place(id, *lane, after.as_deref());
                }
            }
        }
        lanes
    }
}

fn warn(key: &str, preset: Preset, reason: &str) -> Warning {
    Warning {
        key: key.to_owned(),
        message: format!("`{key}` is ignored by the `{preset:?}` archetype: {reason}"),
    }
}

/// Applies the incompatible combinations of 05.10: the look is corrected
/// and a warning says what was ignored.
fn reconciled(mut look: Look) -> (Look, Vec<Warning>) {
    let mut warnings = Vec::new();
    let preset = look.preset;
    let full_strip = matches!(preset, Preset::Fixed);
    let single_piece = matches!(
        preset,
        Preset::Fixed | Preset::Floating | Preset::IslandLauncher | Preset::MorphIsland
    );
    if full_strip && look.inset != 0.0 {
        warnings.push(warn("bar.inset", preset, "the strip sits at the edge"));
        look.inset = 0.0;
    }
    if full_strip && look.radius != 0.0 {
        warnings.push(warn("bar.radius", preset, "the strip has no rounding"));
        look.radius = 0.0;
    }
    if single_piece && look.segment_gap != 0.0 {
        warnings.push(warn("bar.segmentGap", preset, "there are no segments"));
        look.segment_gap = 0.0;
    }
    if !matches!(preset, Preset::Islands) && look.islands != Islands::Small {
        warnings.push(warn("bar.islands", preset, "it has no islands"));
        look.islands = Islands::Small;
    }
    if !matches!(preset, Preset::Islands) && look.notifications != Notifications::Cards {
        if look.notifications == Notifications::Island {
            warnings.push(warn(
                "bar.notifications",
                preset,
                "it has no islands, cards are used",
            ));
        }
        look.notifications = Notifications::Cards;
    }
    if matches!(preset, Preset::Islands) {
        let black = "the islands are black capsules (D-007)";
        if look.background != Background::Clear {
            warnings.push(warn("bar.background", preset, black));
            look.background = Background::Clear;
        }
        if (look.opacity - OPACITY).abs() > f64::EPSILON {
            warnings.push(warn("bar.opacity", preset, black));
            look.opacity = OPACITY;
        }
    }
    if look.background == Background::Glass {
        warnings.push(warn(
            "bar.background",
            preset,
            "blur under the bar is not made yet, `clear` is used",
        ));
        look.background = Background::Clear;
    }
    if !(0.0..=1.0).contains(&look.opacity) {
        warnings.push(warn(
            "bar.opacity",
            preset,
            "it is a share from 0 to 1, 0.9 is used",
        ));
        look.opacity = OPACITY;
    }
    if matches!(preset, Preset::Rail) && matches!(look.position, Position::Top | Position::Bottom) {
        warnings.push(warn(
            "bar.position",
            preset,
            "the rail stands on a side edge, `start` is used",
        ));
        look.position = Position::Start;
    }
    (look, warnings)
}

impl Edit {
    /// The module the edit names.
    pub fn id(&self) -> &str {
        match self {
            Self::Add { id, .. } | Self::Remove { id } | Self::Move { id, .. } => id,
        }
    }
}

/// Why the shell would not draw `edit` laid over `lanes`, which it can draw; `None` when it would. The
/// commands refuse such an edit, so it is one written by hand or by a release whose bar had other modules.
fn undrawn(lanes: &Lanes, edit: &Edit) -> Option<String> {
    let id = edit.id();
    let Some(home) = Lanes::home_of(id) else {
        return Some(format!("the bar has no module `{id}`"));
    };
    let wrong = lanes.edited(std::slice::from_ref(edit)).misplaced()?;
    Some(match wrong {
        Misplaced::Lane(_) => format!(
            "`{id}` belongs to the `{}` lane and does not leave it",
            home.lane.name()
        ),
        Misplaced::Island(_) | Misplaced::Unknown(_) => format!(
            "`{id}` stays among the modules of its island `{}`",
            home.island
        ),
    })
}

/// `lanes` with the edits of `key` replayed in order. An edit the shell would not draw is left out, and
/// a warning names it by its place in the list; lanes the shell cannot draw to begin with (a base of
/// another release) take every edit as it is.
fn replayed(mut lanes: Lanes, edits: &[Edit], key: &str, warnings: &mut Vec<Warning>) -> Lanes {
    if lanes.misplaced().is_some() {
        return lanes.edited(edits);
    }
    for (place, edit) in edits.iter().enumerate() {
        match undrawn(&lanes, edit) {
            Some(reason) => warnings.push(Warning {
                key: format!("{key}[{place}]"),
                message: format!("`{key}[{place}]` is ignored: {reason}"),
            }),
            None => lanes = lanes.edited(std::slice::from_ref(edit)),
        }
    }
    lanes
}

impl Bar {
    /// Every edit of the layer the shell does not draw over `base`: the main list, then the list of
    /// each monitor over the main one. What `resolve` warns of, for the whole file at once.
    pub fn undrawn(&self, base: &Lanes) -> Vec<Warning> {
        let mut warnings = Vec::new();
        let lanes = replayed(base.clone(), &self.edits, "bar.edits", &mut warnings);
        for (connector, own) in &self.monitor {
            let key = format!("bar.monitor.{connector}.edits");
            replayed(lanes.clone(), &own.edits, &key, &mut warnings);
        }
        warnings
    }

    /// What the shell draws on `monitor` (`None`: the main bar): the base's
    /// lanes, the user's edits, then the monitor's own edits on top. An edit
    /// the shell would not draw is left out with a warning.
    pub fn resolve(&self, base: &Lanes, monitor: Option<&str>) -> Resolved {
        let (look, mut warnings) = reconciled(self.look.clone());
        let mut lanes = replayed(base.clone(), &self.edits, "bar.edits", &mut warnings);
        if let Some((connector, own)) =
            monitor.and_then(|connector| Some((connector, self.monitor.get(connector)?)))
        {
            let key = format!("bar.monitor.{connector}.edits");
            lanes = replayed(lanes, &own.edits, &key, &mut warnings);
        }
        Resolved {
            look,
            lanes,
            warnings,
        }
    }
}
