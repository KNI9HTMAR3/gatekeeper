//! Compares rule evaluation with results recorded from the Python app.
//! Set `GATEKEEPER_PARITY` to check another recording, such as a real config.
#![allow(clippy::unwrap_used)]

use gatekeeper_core::{
    config::Config,
    rules::{CompiledRules, Target},
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Recording {
    config: serde_json::Value,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    url: String,
    app: Option<String>,
    target: String,
    matched: bool,
    protocol: bool,
}

#[test]
fn matches_recorded_python_decisions() {
    let path = std::env::var("GATEKEEPER_PARITY")
        .unwrap_or_else(|_| "tests/data/python_parity.json".into());
    let recording: Recording =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let config = Config::parse(&recording.config.to_string()).unwrap();
    let rules = CompiledRules::new(&config.rules);
    assert!(rules.errors().is_empty(), "{:?}", rules.errors());
    assert!(!recording.cases.is_empty());

    for (i, case) in recording.cases.iter().enumerate() {
        let got = rules.evaluate(&case.url, case.app.as_deref(), &config);
        let want = if case.protocol {
            Target::Protocol(case.target.clone())
        } else {
            Target::Browser(case.target.clone())
        };
        // Index only: recordings may hold private URLs.
        assert_eq!(
            (got.target, got.rule.is_some()),
            (want, case.matched),
            "case {i}"
        );
    }
}
