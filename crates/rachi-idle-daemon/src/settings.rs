//! `power.toml` of the user as settings of the idle machine, and the watch that applies a changed file
//! without a restart (a look at the file every two seconds: one small read).

use std::thread;
use std::time::Duration;

use rachi_config::{Config, IdleTimeouts, Power};
use rachi_idle_core::{Event, Settings, Timeouts};

use crate::message::{Mailbox, Message, Report};

const LOOK_EVERY: Duration = Duration::from_secs(2);

fn timeouts(from: IdleTimeouts) -> Timeouts {
    Timeouts {
        lock_s: from.lock_s,
        screen_off_s: from.screen_off_s,
        sleep_s: from.sleep_s,
    }
}

pub fn settings_of(power: &Power) -> Settings {
    Settings {
        ac: timeouts(power.ac),
        battery: timeouts(power.battery),
    }
}

/// The settings now; a file that cannot be read gives the defaults and a line in the journal.
pub fn read(config: &Config) -> Settings {
    match config.power() {
        Ok(power) => settings_of(&power),
        Err(cause) => {
            Report::say(&format!(
                "power.toml is not usable, using the defaults: {cause}"
            ));
            settings_of(&Power::default())
        }
    }
}

/// Posts the settings whenever the file changes to something valid. A broken file keeps the last
/// good settings and is reported once per change.
pub fn watch(config: Config, mailbox: Mailbox, mut known: Settings) {
    thread::spawn(move || {
        let mut complained = String::new();
        loop {
            thread::sleep(LOOK_EVERY);
            match config.power() {
                Ok(power) => {
                    complained.clear();
                    let settings = settings_of(&power);
                    if settings != known {
                        known = settings;
                        if mailbox
                            .send(Message::Event(Event::SettingsChanged(settings)))
                            .is_err()
                        {
                            return;
                        }
                    }
                }
                Err(cause) => {
                    let text = cause.to_string();
                    if text != complained {
                        Report::say(&format!(
                            "power.toml is not usable, keeping the last settings: {text}"
                        ));
                        complained = text;
                    }
                }
            }
        }
    });
}
