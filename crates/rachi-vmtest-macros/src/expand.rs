//! The tests the attribute adds, as source text: plain strings, so that the
//! rules are tested without a compiler around them.

/// The values of the `shell` axis and the variant of `rachi_vmtest::ShellKind` each one is.
const SHELL: [(&str, &str); 2] = [("rachi", "Rachi"), ("none", "None")];

/// Why the tests are ignored; `scripts/ci-shards.py` finds scenarios by the attribute, not by this text.
const IGNORED: &str = "a VM scenario: needs a test image, QEMU and OVMF";

/// One test per value: `shell_<value>_<function>` calls `function` with the value.
pub fn tests(axis: &str, values: &[String], function: &str) -> Result<String, String> {
    if axis != "shell" {
        return Err(format!(
            "#[vmtest] knows the axis `shell` only, not `{axis}`: the firmware is VMTEST_FIRMWARE of the run"
        ));
    }
    if values.is_empty() {
        return Err("the axis `shell` has no value: `shell = [rachi, none]`".to_owned());
    }
    let mut source = String::new();
    for (position, value) in values.iter().enumerate() {
        if values[..position].contains(value) {
            return Err(format!("the value `{value}` is given twice"));
        }
        let Some((_, variant)) = SHELL.iter().find(|(name, _)| name == value) else {
            return Err(format!(
                "`{value}` is no value of the axis `shell`: rachi, none"
            ));
        };
        source.push_str(&format!(
            "#[test]\n#[ignore = {IGNORED:?}]\nfn shell_{value}_{function}() {{\n    \
             {function}(::rachi_vmtest::ShellKind::{variant});\n}}\n"
        ));
    }
    Ok(source)
}

#[cfg(test)]
mod tests {
    use super::tests;

    fn words(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn each_value_gets_a_test_named_after_it() {
        let source = tests("shell", &words(&["rachi", "none"]), "boots_to_session").unwrap();
        assert!(source.contains("fn shell_rachi_boots_to_session()"));
        assert!(source.contains("boots_to_session(::rachi_vmtest::ShellKind::Rachi);"));
        assert!(source.contains("fn shell_none_boots_to_session()"));
        assert!(source.contains("boots_to_session(::rachi_vmtest::ShellKind::None);"));
        assert_eq!(source.matches("#[test]").count(), 2);
        assert_eq!(source.matches("#[ignore = ").count(), 2);
    }

    #[test]
    fn one_value_gets_one_test() {
        let source = tests("shell", &words(&["none"]), "scenario").unwrap();
        assert_eq!(source.matches("#[test]").count(), 1);
        assert!(!source.contains("Rachi"));
    }

    #[test]
    fn an_unknown_axis_is_refused() {
        let problem = tests("firmware", &words(&["uefi"]), "scenario").unwrap_err();
        assert!(problem.contains("`firmware`"), "{problem}");
    }

    #[test]
    fn an_unknown_value_is_refused() {
        let problem = tests("shell", &words(&["rescue"]), "scenario").unwrap_err();
        assert!(problem.contains("`rescue`"), "{problem}");
    }

    #[test]
    fn an_empty_or_repeated_list_is_refused() {
        assert!(tests("shell", &[], "scenario").is_err());
        assert!(tests("shell", &words(&["none", "none"]), "scenario").is_err());
    }
}
