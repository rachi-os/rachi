/// Where the machine takes its power from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerSource {
    Ac,
    Battery,
}

/// The things that happen after some idle time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Lock,
    ScreensOff,
    Sleep,
}

/// Seconds of idle time per stage; `0` means never.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeouts {
    pub lock_s: u32,
    pub screen_off_s: u32,
    pub sleep_s: u32,
}

/// The timeouts of both power sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub ac: Timeouts,
    pub battery: Timeouts,
}

impl Settings {
    pub const fn timeouts(&self, source: PowerSource) -> Timeouts {
        match source {
            PowerSource::Ac => self.ac,
            PowerSource::Battery => self.battery,
        }
    }
}

/// What the compositor is asked to watch: only the stages that are not "never", in order of the stages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Schedule(pub Vec<(Stage, u32)>);

impl Schedule {
    pub(crate) fn of(timeouts: Timeouts) -> Self {
        Self(
            [
                (Stage::Lock, timeouts.lock_s),
                (Stage::ScreensOff, timeouts.screen_off_s),
                (Stage::Sleep, timeouts.sleep_s),
            ]
            .into_iter()
            .filter(|(_, seconds)| *seconds > 0)
            .collect(),
        )
    }

    pub fn seconds(&self, stage: Stage) -> Option<u32> {
        self.0
            .iter()
            .find(|(candidate, _)| *candidate == stage)
            .map(|(_, seconds)| *seconds)
    }
}
