use std::fmt;

/// The keys the machine tells apart. Every other key is `Other` and carries nothing: the code of a
/// typed key never enters the crate (19.2, privacy by construction).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyCode {
    LeftAlt,
    RightAlt,
    LeftShift,
    RightShift,
    Other,
}

impl fmt::Debug for KeyCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::LeftAlt => "LeftAlt",
            Self::RightAlt => "RightAlt",
            Self::LeftShift => "LeftShift",
            Self::RightShift => "RightShift",
            Self::Other => "Other",
        };
        formatter.write_str(name)
    }
}

impl KeyCode {
    const fn modifier_bit(self) -> u8 {
        match self {
            Self::LeftAlt => 0b0001,
            Self::RightAlt => 0b0010,
            Self::LeftShift => 0b0100,
            Self::RightShift => 0b1000,
            Self::Other => 0,
        }
    }
}

const ALT_BITS: u8 = 0b0011;
const SHIFT_BITS: u8 = 0b1100;

/// One key event: a key went down (`pressed`, auto-repeat included) or up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub pressed: bool,
}

/// What the machine asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChordAction {
    SwitchLayout,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// No modifier is down, or a chord is being collected.
    Open,
    /// Another key was pressed while a modifier was down, or the chord already fired: nothing
    /// fires until every modifier is up.
    Blocked,
}

/// The `Alt+Shift` layout switch (19.2) as a state machine over key events.
///
/// The chord counts when an Alt (left or right) and a Shift (left or right) are down in either
/// order and no other key was pressed meanwhile; it fires once, when the first of its keys is
/// released. Auto-repeat only repeats a press that is already counted. The machine keeps the four
/// modifier bits and the phase, no other key and no history.
pub struct ChordSwitch {
    down: u8,
    chord_seen: bool,
    phase: Phase,
}

impl Default for ChordSwitch {
    fn default() -> Self {
        Self::new()
    }
}

impl ChordSwitch {
    pub const fn new() -> Self {
        Self {
            down: 0,
            chord_seen: false,
            phase: Phase::Open,
        }
    }

    pub fn feed(&mut self, event: KeyEvent) -> Option<ChordAction> {
        let bit = event.code.modifier_bit();
        if bit == 0 {
            if event.pressed && self.down != 0 {
                self.phase = Phase::Blocked;
            }
            return None;
        }
        if event.pressed {
            self.down |= bit;
            if self.phase == Phase::Open && self.down & ALT_BITS != 0 && self.down & SHIFT_BITS != 0
            {
                self.chord_seen = true;
            }
            return None;
        }
        self.down &= !bit;
        let fire = self.phase == Phase::Open && self.chord_seen;
        if fire {
            self.phase = Phase::Blocked;
        }
        self.chord_seen = false;
        if self.down == 0 {
            self.phase = Phase::Open;
        }
        fire.then_some(ChordAction::SwitchLayout)
    }
}

impl fmt::Debug for ChordSwitch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ChordSwitch")
            .field("modifiers_down", &format_args!("{:#06b}", self.down))
            .field("chord_seen", &self.chord_seen)
            .field("blocked", &(self.phase == Phase::Blocked))
            .finish()
    }
}
