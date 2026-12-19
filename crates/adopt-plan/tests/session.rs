mod common;

use adopt_plan::{AdoptPlan, AdoptStep, plan};
use common::{arch_btrfs, strings, wanted};
use install_model::{SESSION_USER_UNITS, SHELL_MODULE};

fn names(steps: &[AdoptStep]) -> Vec<&'static str> {
    steps
        .iter()
        .map(|step| match step {
            AdoptStep::EnableServices { .. } => "services",
            AdoptStep::EnableModules { .. } => "modules",
            AdoptStep::EnableUserUnits { .. } => "user_units",
            AdoptStep::WriteInstallToml => "install_toml",
            _ => "other",
        })
        .filter(|name| *name != "other")
        .collect()
}

#[test]
fn the_wish_for_arch_is_the_one_list_of_the_installer() {
    let wish = wanted();
    assert_eq!(wish.modules, strings(&[SHELL_MODULE]));
    assert_eq!(wish.user_units, strings(SESSION_USER_UNITS));
}

#[test]
fn the_module_and_the_user_units_are_enabled_after_the_services() {
    let AdoptPlan::Plan {
        modules_to_enable,
        user_units_to_enable,
        steps,
        ..
    } = plan(&arch_btrfs(), &wanted())
    else {
        panic!("expected a plan");
    };
    assert_eq!(modules_to_enable, strings(&[SHELL_MODULE]));
    assert_eq!(user_units_to_enable, strings(SESSION_USER_UNITS));
    assert_eq!(
        names(&steps),
        ["services", "modules", "user_units", "install_toml"]
    );
    assert!(steps.contains(&AdoptStep::EnableModules {
        modules: modules_to_enable
    }));
    assert!(steps.contains(&AdoptStep::EnableUserUnits {
        units: user_units_to_enable
    }));
}

#[test]
fn the_plan_names_the_new_steps_and_fields_in_json() {
    let planned = serde_json::to_value(plan(&arch_btrfs(), &wanted())).unwrap();
    assert_eq!(planned["modules_to_enable"][0], "shell.rachi");
    assert!(planned["user_units_to_enable"].as_array().unwrap().len() >= 3);
    let tags: Vec<&str> = planned["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|step| step["step"].as_str())
        .collect();
    assert!(tags.contains(&"enable_modules"));
    assert!(tags.contains(&"enable_user_units"));
}
