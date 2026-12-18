//! The bar's user layer laid over a base (spec 05.10).

use crate::bar::{Bar, Edit, Islands, Lane, Lanes, Look, Position, Preset, Resolved, Warning};

impl Lanes {
    /// The modules a bar shows at rest (05.10): workspaces, clock, network,
    /// sound and battery. The ids are the base's data; later bases may add.
    pub fn standard() -> Self {
        let ids = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Self {
            start: ids(&["workspaces"]),
            center: ids(&["clock"]),
            end: ids(&["network", "sound", "battery"]),
        }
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

impl Bar {
    /// What the shell draws on `monitor` (`None`: the main bar): the base's
    /// lanes, the user's edits, then the monitor's own edits on top.
    pub fn resolve(&self, base: &Lanes, monitor: Option<&str>) -> Resolved {
        let mut lanes = base.edited(&self.edits);
        if let Some(own) = monitor.and_then(|connector| self.monitor.get(connector)) {
            lanes = lanes.edited(&own.edits);
        }
        let (look, warnings) = reconciled(self.look.clone());
        Resolved {
            look,
            lanes,
            warnings,
        }
    }
}
