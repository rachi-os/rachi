use crate::names::{is_xkb_name, is_xkb_option};
use crate::{Error, InputConfig, Keyboard};

pub fn validate(config: &InputConfig) -> Result<(), Error> {
    for (index, keyboard) in config.keyboards.iter().enumerate() {
        validate_entry(index, keyboard)?;
    }
    for (second, later) in config.keyboards.iter().enumerate() {
        for (first, earlier) in config.keyboards[..second].iter().enumerate() {
            let (left, right) = (&earlier.matcher, &later.matcher);
            if left == right {
                return Err(Error::DuplicateMatch { first, second });
            }
            if left.vendor == right.vendor && left.product == right.product {
                if left.phys.is_none() {
                    return Err(Error::PhysRequired {
                        index: first,
                        other: second,
                    });
                }
                if right.phys.is_none() {
                    return Err(Error::PhysRequired {
                        index: second,
                        other: first,
                    });
                }
            }
        }
    }
    Ok(())
}

fn validate_entry(index: usize, keyboard: &Keyboard) -> Result<(), Error> {
    if keyboard.layouts.is_empty() {
        return Err(Error::NoLayouts { index });
    }
    if keyboard.matcher.phys.as_deref() == Some("") {
        return Err(Error::EmptyPhys { index });
    }
    let bad = |field, value: &str| Error::BadName {
        index,
        field,
        value: value.to_owned(),
    };
    if let Some(layout) = keyboard.layouts.iter().find(|layout| !is_xkb_name(layout)) {
        return Err(bad("layout", layout));
    }
    if let Some(variant) = keyboard
        .variant
        .as_deref()
        .filter(|variant| !is_xkb_name(variant))
    {
        return Err(bad("variant", variant));
    }
    if let Some(option) = keyboard
        .options
        .iter()
        .find(|option| !is_xkb_option(option))
    {
        return Err(bad("option", option));
    }
    Ok(())
}
