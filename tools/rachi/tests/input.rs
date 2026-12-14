//! `rachi schema input` through the binary: the JSON Schema of the per-device keyboard rules.

mod common;

use common::Sandbox;
use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use serde_json::Value;

#[test]
fn schema_input() {
    let sandbox = Sandbox::new();
    let document: Value = assert_json_ok(&sandbox.rachi(&["schema", "input"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_input", document);
}
