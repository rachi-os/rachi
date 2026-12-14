use proptest::prelude::*;
use rachi_input_core::{DeviceKey, Error, InputConfig};

fn entry(vendor: &str, product: &str, phys: Option<&str>, layouts: &str) -> String {
    let phys = phys
        .map(|text| format!(", phys = \"{text}\""))
        .unwrap_or_default();
    format!(
        "[[keyboard]]\nmatch = {{ vendor = \"{vendor}\", product = \"{product}\"{phys} }}\nlayouts = {layouts}\n"
    )
}

proptest! {
    #[test]
    fn two_keyboard_entries_with_the_same_match_are_refused(
        vendor in any::<u16>(),
        product in any::<u16>(),
        phys in proptest::option::of("[a-z0-9/:-]{1,12}"),
    ) {
        let one = entry(&format!("{vendor:04x}"), &format!("{product:04x}"), phys.as_deref(), "[\"us\"]");
        let again = entry(&format!("0x{vendor:X}"), &format!("{product:04x}"), phys.as_deref(), "[\"ru\"]");
        let error = InputConfig::parse(&format!("{one}\n{again}")).unwrap_err();
        prop_assert_eq!(error, Error::DuplicateMatch { first: 0, second: 1 });
    }
}

#[test]
fn unknown_key_is_refused() {
    let top = "colour = 1\n";
    let in_entry = format!("{}extra = 1\n", entry("046d", "c52b", None, "[\"us\"]"));
    let in_match =
        "[[keyboard]]\nmatch = { vendor = 1, product = 2, bus = 3 }\nlayouts = [\"us\"]\n";
    for text in [top, in_entry.as_str(), in_match] {
        let error = InputConfig::parse(text).unwrap_err();
        assert!(
            matches!(error, Error::Parse(ref message) if message.contains("unknown field")),
            "{error}"
        );
    }
}

#[test]
fn vendor_product_without_phys_collision_needs_phys() {
    let both_without = format!(
        "{}{}",
        entry("046d", "c52b", None, "[\"us\"]"),
        entry("046d", "c52b", Some("usb-1"), "[\"ru\"]")
    );
    assert_eq!(
        InputConfig::parse(&both_without).unwrap_err(),
        Error::PhysRequired { index: 0, other: 1 }
    );
    let second_without = format!(
        "{}{}",
        entry("046d", "c52b", Some("usb-1"), "[\"us\"]"),
        entry("046d", "c52b", None, "[\"ru\"]")
    );
    let error = InputConfig::parse(&second_without).unwrap_err();
    assert_eq!(error, Error::PhysRequired { index: 1, other: 0 });
    assert!(error.to_string().contains("keyboard[1]"));
    let both_with = format!(
        "{}{}",
        entry("046d", "c52b", Some("usb-1"), "[\"us\"]"),
        entry("046d", "c52b", Some("usb-2"), "[\"ru\"]")
    );
    assert!(InputConfig::parse(&both_with).is_ok());
}

#[test]
fn ids_accept_numbers_and_hex_strings() {
    let text =
        "[[keyboard]]\nmatch = { vendor = 1133, product = \"0xC52b\" }\nlayouts = [\"us\"]\n";
    let config = InputConfig::parse(text).unwrap();
    assert_eq!(config.keyboards[0].matcher.vendor.0, 0x046d);
    assert_eq!(config.keyboards[0].matcher.product.0, 0xc52b);
    assert!(
        InputConfig::parse(
            "[[keyboard]]\nmatch = { vendor = \"zz\", product = 1 }\nlayouts = [\"us\"]\n"
        )
        .is_err()
    );
    assert!(
        InputConfig::parse(
            "[[keyboard]]\nmatch = { vendor = 70000, product = 1 }\nlayouts = [\"us\"]\n"
        )
        .is_err()
    );
}

#[test]
fn exact_phys_wins_over_vendor_product_only() {
    let text = format!(
        "{}{}{}",
        entry("0001", "0002", None, "[\"us\"]"),
        entry("0003", "0004", Some("usb-1"), "[\"ru\"]"),
        entry("0005", "0006", None, "[\"de\"]"),
    );
    let config = InputConfig::parse(&text).unwrap();
    let layouts = |key: DeviceKey| {
        config
            .match_device(&key)
            .map(|keyboard| keyboard.layouts.clone())
    };
    assert_eq!(
        layouts(DeviceKey::new(1, 2, Some("anything"))),
        Some(vec!["us".into()])
    );
    assert_eq!(
        layouts(DeviceKey::new(3, 4, Some("usb-1"))),
        Some(vec!["ru".into()])
    );
    assert_eq!(layouts(DeviceKey::new(3, 4, Some("usb-2"))), None);
    assert_eq!(layouts(DeviceKey::new(3, 4, None)), None);
    assert_eq!(layouts(DeviceKey::new(9, 9, None)), None);

    let mixed = InputConfig {
        keyboards: InputConfig::parse(&entry("0001", "0002", None, "[\"us\"]"))
            .unwrap()
            .keyboards
            .into_iter()
            .chain(
                InputConfig::parse(&entry("0001", "0002", Some("usb-1"), "[\"ru\"]"))
                    .unwrap()
                    .keyboards,
            )
            .collect(),
        ..Default::default()
    };
    let key = DeviceKey::new(1, 2, Some("usb-1"));
    assert_eq!(mixed.match_device(&key).unwrap().layouts, ["ru"]);
    assert_eq!(
        mixed
            .match_device(&DeviceKey::new(1, 2, Some("other")))
            .unwrap()
            .layouts,
        ["us"]
    );
}

#[test]
fn errors_name_the_entry() {
    let ok = entry("0001", "0002", None, "[\"us\"]");
    let cases = [
        (
            entry("0003", "0004", None, "[]"),
            "keyboard[1] has no layouts",
        ),
        (
            entry("0003", "0004", None, "[\"US\"]"),
            "keyboard[1] layout \"US\"",
        ),
        (
            entry("0003", "0004", Some(""), "[\"us\"]"),
            "keyboard[1] has an empty phys",
        ),
        (
            format!(
                "{}options = [\"capsescape\"]\n",
                entry("0003", "0004", None, "[\"us\"]")
            ),
            "keyboard[1] option",
        ),
        (
            format!(
                "{}variant = \"Bad Name\"\n",
                entry("0003", "0004", None, "[\"us\"]")
            ),
            "keyboard[1] variant",
        ),
    ];
    for (second, expected) in cases {
        let error = InputConfig::parse(&format!("{ok}{second}")).unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
    let duplicate = InputConfig::parse(&format!("{ok}{ok}")).unwrap_err();
    assert_eq!(
        duplicate.to_string(),
        "keyboard[1] has the same match as keyboard[0]"
    );
}

#[test]
fn an_empty_file_has_no_keyboards() {
    assert!(InputConfig::parse("").unwrap().keyboards.is_empty());
}
