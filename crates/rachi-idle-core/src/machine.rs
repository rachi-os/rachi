use crate::settings::{PowerSource, Schedule, Settings, Stage};

/// Why the lock runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockReason {
    Idle,
    /// logind asked for it (`Lock` signal of the session).
    Requested,
    /// The machine is about to sleep.
    Sleep,
}

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The compositor says the idle time of `Stage` is reached.
    IdleReached(Stage),
    /// Input after idle time.
    Resumed,
    PowerSourceChanged(PowerSource),
    SettingsChanged(Settings),
    /// `PrepareForSleep(true)` is going to sleep, `false` is the wake-up.
    PrepareForSleep(bool),
    /// The `Lock` signal of the session.
    LogindLock,
    /// The lock command returned.
    LockFinished {
        succeeded: bool,
    },
    /// The delay inhibitor could not be taken.
    InhibitorRefused,
}

/// What the daemon must do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Watch these idle times instead of what was watched.
    Arm(Schedule),
    RunLock(LockReason),
    /// The lock failed; the message is for the journal.
    LockFailed(LockReason),
    ScreensOff,
    ScreensOn,
    Suspend,
    TakeInhibitor,
    ReleaseInhibitor,
    /// The machine slept and woke while the lock before sleep had not returned: logind did not wait
    /// for the inhibitor any longer. The message is for the journal.
    SleptBeforeLocked,
}

/// The state: settings, the power source and what is in flight.
#[derive(Debug)]
pub struct Machine {
    settings: Settings,
    source: PowerSource,
    screens_off: bool,
    inhibitor_held: bool,
    locking: Option<LockReason>,
    release_after_lock: bool,
}

impl Machine {
    /// Starts the machine; the actions are what the daemon does first.
    pub fn start(settings: Settings, source: PowerSource) -> (Self, Vec<Action>) {
        let machine = Self {
            settings,
            source,
            screens_off: false,
            inhibitor_held: true,
            locking: None,
            release_after_lock: false,
        };
        let first = vec![machine.arm(), Action::TakeInhibitor];
        (machine, first)
    }

    fn arm(&self) -> Action {
        Action::Arm(Schedule::of(self.settings.timeouts(self.source)))
    }

    /// The new timers start from zero and never tell about input that came before they fire, so screens
    /// that are off would be taken for off from then on. They go on and the idle time is counted anew.
    fn rearm(&mut self) -> Vec<Action> {
        let mut actions = vec![self.arm()];
        actions.extend(self.wake_screens());
        actions
    }

    fn lock(&mut self, reason: LockReason) -> Vec<Action> {
        if self.locking.is_some() {
            return Vec::new();
        }
        self.locking = Some(reason);
        vec![Action::RunLock(reason)]
    }

    fn wake_screens(&mut self) -> Vec<Action> {
        if std::mem::take(&mut self.screens_off) {
            vec![Action::ScreensOn]
        } else {
            Vec::new()
        }
    }

    fn timeout_is_set(&self, stage: Stage) -> bool {
        Schedule::of(self.settings.timeouts(self.source))
            .seconds(stage)
            .is_some()
    }

    pub fn handle(&mut self, event: Event) -> Vec<Action> {
        match event {
            Event::IdleReached(stage) if !self.timeout_is_set(stage) => Vec::new(),
            Event::IdleReached(Stage::Lock) => self.lock(LockReason::Idle),
            Event::IdleReached(Stage::ScreensOff) => {
                if std::mem::replace(&mut self.screens_off, true) {
                    Vec::new()
                } else {
                    vec![Action::ScreensOff]
                }
            }
            Event::IdleReached(Stage::Sleep) => vec![Action::Suspend],
            Event::Resumed => self.wake_screens(),
            Event::PowerSourceChanged(source) if source == self.source => Vec::new(),
            Event::PowerSourceChanged(source) => {
                self.source = source;
                self.rearm()
            }
            Event::SettingsChanged(settings) if settings == self.settings => Vec::new(),
            Event::SettingsChanged(settings) => {
                self.settings = settings;
                self.rearm()
            }
            Event::LogindLock => self.lock(LockReason::Requested),
            Event::PrepareForSleep(true) => {
                self.release_after_lock = self.inhibitor_held;
                self.lock(LockReason::Sleep)
            }
            Event::PrepareForSleep(false) => {
                self.release_after_lock = false;
                // No lock starts while the machine sleeps: one that still runs was overtaken.
                let mut actions = if self.locking.is_some() {
                    vec![Action::SleptBeforeLocked]
                } else {
                    Vec::new()
                };
                actions.extend(self.wake_screens());
                if !self.inhibitor_held {
                    self.inhibitor_held = true;
                    actions.push(Action::TakeInhibitor);
                }
                actions
            }
            Event::LockFinished { succeeded } => self.finish_lock(succeeded),
            Event::InhibitorRefused => {
                self.inhibitor_held = false;
                Vec::new()
            }
        }
    }

    fn finish_lock(&mut self, succeeded: bool) -> Vec<Action> {
        let Some(reason) = self.locking.take() else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        if !succeeded {
            actions.push(Action::LockFailed(reason));
        }
        if std::mem::take(&mut self.release_after_lock) {
            self.inhibitor_held = false;
            actions.push(Action::ReleaseInhibitor);
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Timeouts;

    const fn timeouts(lock_s: u32, screen_off_s: u32, sleep_s: u32) -> Timeouts {
        Timeouts {
            lock_s,
            screen_off_s,
            sleep_s,
        }
    }

    const fn settings() -> Settings {
        Settings {
            ac: timeouts(300, 330, 0),
            battery: timeouts(120, 150, 600),
        }
    }

    fn started(source: PowerSource) -> Machine {
        Machine::start(settings(), source).0
    }

    #[test]
    fn start_arms_the_timeouts_of_the_source_and_takes_the_inhibitor() {
        let (_, first) = Machine::start(settings(), PowerSource::Ac);
        assert_eq!(
            first,
            [
                Action::Arm(Schedule(vec![(Stage::Lock, 300), (Stage::ScreensOff, 330)])),
                Action::TakeInhibitor
            ]
        );
    }

    #[test]
    fn a_power_source_switch_rearms_the_timeouts() {
        let mut machine = started(PowerSource::Ac);
        let actions = machine.handle(Event::PowerSourceChanged(PowerSource::Battery));
        assert_eq!(
            actions,
            [Action::Arm(Schedule(vec![
                (Stage::Lock, 120),
                (Stage::ScreensOff, 150),
                (Stage::Sleep, 600)
            ]))]
        );
        assert!(
            machine
                .handle(Event::PowerSourceChanged(PowerSource::Battery))
                .is_empty()
        );
    }

    #[test]
    fn new_settings_rearm_and_the_same_settings_do_nothing() {
        let mut machine = started(PowerSource::Ac);
        assert!(
            machine
                .handle(Event::SettingsChanged(settings()))
                .is_empty()
        );
        let changed = Settings {
            ac: timeouts(60, 0, 0),
            ..settings()
        };
        assert_eq!(
            machine.handle(Event::SettingsChanged(changed)),
            [Action::Arm(Schedule(vec![(Stage::Lock, 60)]))]
        );
    }

    #[test]
    fn zero_never_fires() {
        let mut machine = started(PowerSource::Ac);
        assert!(machine.handle(Event::IdleReached(Stage::Sleep)).is_empty());
        let none = Settings {
            ac: timeouts(0, 0, 0),
            ..settings()
        };
        assert_eq!(
            machine.handle(Event::SettingsChanged(none)),
            [Action::Arm(Schedule(Vec::new()))]
        );
        for stage in [Stage::Lock, Stage::ScreensOff, Stage::Sleep] {
            assert!(machine.handle(Event::IdleReached(stage)).is_empty());
        }
    }

    #[test]
    fn idle_locks_switches_the_screens_off_and_input_brings_them_back() {
        let mut machine = started(PowerSource::Ac);
        assert_eq!(
            machine.handle(Event::IdleReached(Stage::Lock)),
            [Action::RunLock(LockReason::Idle)]
        );
        assert_eq!(
            machine.handle(Event::IdleReached(Stage::ScreensOff)),
            [Action::ScreensOff]
        );
        assert!(
            machine
                .handle(Event::IdleReached(Stage::ScreensOff))
                .is_empty()
        );
        assert_eq!(machine.handle(Event::Resumed), [Action::ScreensOn]);
        assert!(machine.handle(Event::Resumed).is_empty());
    }

    /// The new timers start from zero, so nothing would tell about input that came before they fire.
    #[test]
    fn rearming_with_the_screens_off_switches_them_on_and_they_go_off_again() {
        let mut machine = started(PowerSource::Ac);
        machine.handle(Event::IdleReached(Stage::ScreensOff));
        let actions = machine.handle(Event::PowerSourceChanged(PowerSource::Battery));
        assert_eq!(actions.len(), 2);
        assert!(matches!(actions[0], Action::Arm(_)));
        assert_eq!(actions[1], Action::ScreensOn);
        assert_eq!(
            machine.handle(Event::IdleReached(Stage::ScreensOff)),
            [Action::ScreensOff]
        );
    }

    #[test]
    fn idle_sleep_suspends() {
        let mut machine = started(PowerSource::Battery);
        assert_eq!(
            machine.handle(Event::IdleReached(Stage::Sleep)),
            [Action::Suspend]
        );
    }

    #[test]
    fn the_lock_runs_once_at_a_time() {
        let mut machine = started(PowerSource::Ac);
        assert_eq!(
            machine.handle(Event::LogindLock),
            [Action::RunLock(LockReason::Requested)]
        );
        assert!(machine.handle(Event::IdleReached(Stage::Lock)).is_empty());
        assert!(
            machine
                .handle(Event::LockFinished { succeeded: true })
                .is_empty()
        );
        assert_eq!(
            machine.handle(Event::LogindLock),
            [Action::RunLock(LockReason::Requested)]
        );
    }

    #[test]
    fn the_inhibitor_goes_only_after_the_lock_returned_and_a_new_one_comes_after_resume() {
        let mut machine = started(PowerSource::Ac);
        assert_eq!(
            machine.handle(Event::PrepareForSleep(true)),
            [Action::RunLock(LockReason::Sleep)]
        );
        assert_eq!(
            machine.handle(Event::LockFinished { succeeded: true }),
            [Action::ReleaseInhibitor]
        );
        assert_eq!(
            machine.handle(Event::PrepareForSleep(false)),
            [Action::TakeInhibitor]
        );
    }

    #[test]
    fn a_lock_already_running_before_sleep_is_waited_for() {
        let mut machine = started(PowerSource::Ac);
        machine.handle(Event::IdleReached(Stage::Lock));
        assert!(machine.handle(Event::PrepareForSleep(true)).is_empty());
        assert_eq!(
            machine.handle(Event::LockFinished { succeeded: true }),
            [Action::ReleaseInhibitor]
        );
    }

    #[test]
    fn a_failed_lock_releases_the_inhibitor_and_says_so() {
        let mut machine = started(PowerSource::Ac);
        machine.handle(Event::PrepareForSleep(true));
        assert_eq!(
            machine.handle(Event::LockFinished { succeeded: false }),
            [
                Action::LockFailed(LockReason::Sleep),
                Action::ReleaseInhibitor
            ]
        );
    }

    #[test]
    fn a_failed_idle_lock_is_reported_and_keeps_the_inhibitor() {
        let mut machine = started(PowerSource::Ac);
        machine.handle(Event::IdleReached(Stage::Lock));
        assert_eq!(
            machine.handle(Event::LockFinished { succeeded: false }),
            [Action::LockFailed(LockReason::Idle)]
        );
    }

    /// logind waits for a delay inhibitor only as long as its `InhibitDelayMaxSec`; a lock slower than
    /// that is overtaken by the sleep, and the wake-up comes while the lock still runs.
    #[test]
    fn a_wake_up_before_the_lock_returned_is_said_and_the_inhibitor_is_kept() {
        let mut machine = started(PowerSource::Ac);
        machine.handle(Event::PrepareForSleep(true));
        assert_eq!(
            machine.handle(Event::PrepareForSleep(false)),
            [Action::SleptBeforeLocked]
        );
        assert!(
            machine
                .handle(Event::LockFinished { succeeded: true })
                .is_empty()
        );
        assert_eq!(
            machine.handle(Event::PrepareForSleep(true)),
            [Action::RunLock(LockReason::Sleep)]
        );
        assert_eq!(
            machine.handle(Event::LockFinished { succeeded: true }),
            [Action::ReleaseInhibitor]
        );
    }

    #[test]
    fn resume_turns_the_screens_on_even_without_input() {
        let mut machine = started(PowerSource::Ac);
        machine.handle(Event::IdleReached(Stage::ScreensOff));
        machine.handle(Event::PrepareForSleep(true));
        machine.handle(Event::LockFinished { succeeded: true });
        assert_eq!(
            machine.handle(Event::PrepareForSleep(false)),
            [Action::ScreensOn, Action::TakeInhibitor]
        );
    }

    #[test]
    fn a_refused_inhibitor_is_not_released_and_is_asked_for_again_after_resume() {
        let mut machine = started(PowerSource::Ac);
        machine.handle(Event::InhibitorRefused);
        machine.handle(Event::PrepareForSleep(true));
        assert!(
            machine
                .handle(Event::LockFinished { succeeded: true })
                .is_empty()
        );
        assert_eq!(
            machine.handle(Event::PrepareForSleep(false)),
            [Action::TakeInhibitor]
        );
    }
}
