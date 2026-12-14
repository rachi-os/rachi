//! The alphanumeric block of an ANSI keyboard with the ISO key left of Z: the xkb name of each key
//! and its place in key units (one letter key is 1.0 wide). Keys the layout does not define are
//! shown empty; the modifier and function keys are not part of a layout and are not listed.

pub struct Row {
    pub offset: f32,
    pub keys: &'static [&'static str],
}

pub const ROWS: [Row; 4] = [
    Row {
        offset: 0.0,
        keys: &[
            "TLDE", "AE01", "AE02", "AE03", "AE04", "AE05", "AE06", "AE07", "AE08", "AE09", "AE10",
            "AE11", "AE12",
        ],
    },
    Row {
        offset: 1.5,
        keys: &[
            "AD01", "AD02", "AD03", "AD04", "AD05", "AD06", "AD07", "AD08", "AD09", "AD10", "AD11",
            "AD12", "BKSL",
        ],
    },
    Row {
        offset: 1.75,
        keys: &[
            "AC01", "AC02", "AC03", "AC04", "AC05", "AC06", "AC07", "AC08", "AC09", "AC10", "AC11",
        ],
    },
    Row {
        offset: 1.25,
        keys: &[
            "LSGT", "AB01", "AB02", "AB03", "AB04", "AB05", "AB06", "AB07", "AB08", "AB09", "AB10",
        ],
    },
];
