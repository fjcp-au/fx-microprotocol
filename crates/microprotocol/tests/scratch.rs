//! The scratch templates (docs/scratch.md) are config a harness accepts: both
//! headers pass the version 2 check, and the microspace's rules parse, the
//! web rule among them. And the fixture frames read as the types say.

use std::path::Path;

use microprotocol_sandbox::config_tiers::{self, MACROSPACE_FORMAT, MICROSPACE_FORMAT};
use microprotocol::scratch::{self, Refusal, Reply, ScratchNew};
use microprotocol_sandbox::toolbox_config::toml_to_json;
use microprotocol_sandbox::policy;
use microprotocol_util::locations;
use serde_json::Value;

const FIXTURE: &str = include_str!("../../../docs/fixtures/scratch.jsonl");

fn table(text: &str) -> serde_json::Map<String, Value> {
    match toml_to_json(&toml::Value::Table(text.parse().unwrap())) {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

#[test]
fn the_templates_are_version_2_config() {
    config_tiers::check_header(Path::new("config.toml"), &table(scratch::MACROSPACE_CONFIG), MACROSPACE_FORMAT).unwrap();
    let micro = table(scratch::MICROSPACE_CONFIG);
    config_tiers::check_header(Path::new("config.toml"), &micro, MICROSPACE_FORMAT).unwrap();

    let state = tempfile::tempdir().unwrap();
    let made = scratch::ensure_microspace(&state.path().join(scratch::DIR)).unwrap();
    locations::freeze_microspace(Some(made.to_str().unwrap()));
    let rules = policy::parse_sandbox_rules(micro["toolbox"].get("rules"), "scratch config.toml", None).unwrap();
    assert!(rules.len() > 3);
    let raw = micro["toolbox"]["rules"].as_array().unwrap();
    assert!(raw.iter().all(|r| r.get("op").and_then(|o| o.as_str()) != Some("network")), "no network rule of its own");
}

#[test]
fn the_fixture_frames_read() {
    let mut seen = Vec::new();
    for line in FIXTURE.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).unwrap();
        let kind = v["type"].as_str().unwrap().to_string();
        let frame = v.clone();
        let back = match kind.as_str() {
            "scratch-new" => serde_json::to_value(serde_json::from_value::<ScratchNew>(frame).unwrap()),
            "microspaces" => {
                let row = v["items"].as_array().unwrap().last().unwrap();
                assert_eq!(row["scratch"], true, "scratch rows come last");
                seen.push(kind);
                continue;
            }
            _ => serde_json::to_value(serde_json::from_value::<Reply>(frame).unwrap()),
        }
        .unwrap();
        // `req` is the harness's envelope, not the types'
        let mut expected = v.clone();
        expected.as_object_mut().unwrap().remove("req");
        assert_eq!(back, expected, "{line}");
        if let Ok(Reply::ScratchRefused { reason, .. }) = serde_json::from_value::<Reply>(v) {
            assert_ne!(reason, Refusal::Other, "{line}");
        }
        seen.push(kind);
    }
    for kind in ["scratch-new", "scratch-made", "scratch-refused", "microspaces"] {
        assert!(seen.iter().any(|s| s == kind), "{kind} missing from the fixture");
    }
}
