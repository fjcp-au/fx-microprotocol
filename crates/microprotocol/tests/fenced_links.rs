//! `fenced_links` on the `harness` line and on `hello` (since v8.10.0): the path-only links
//! the toolbox fences, each as the declared path.

use microprotocol::ui_events::{Event, Request};
use serde_json::json;

#[test]
fn the_harness_line_carries_the_fenced_links_and_an_older_one_reads_as_none() {
    let line = json!({"type": "harness", "features": ["viewer"], "fenced_links": ["/a/current", "/b/rules"]});
    let Request::Harness { fenced_links, .. } = serde_json::from_value(line.clone()).unwrap() else { panic!("not a harness line") };
    assert_eq!(fenced_links, ["/a/current", "/b/rules"]);
    let again = serde_json::to_value(serde_json::from_value::<Request>(line.clone()).unwrap()).unwrap();
    assert_eq!(again, line);

    let old = json!({"type": "harness", "features": ["viewer"], "version": "0.24.0"});
    let Request::Harness { fenced_links, .. } = serde_json::from_value(old.clone()).unwrap() else { panic!("not a harness line") };
    assert!(fenced_links.is_empty());
    assert_eq!(serde_json::to_value(serde_json::from_value::<Request>(old.clone()).unwrap()).unwrap(), old, "left out when empty");
}

#[test]
fn hello_carries_the_fenced_links_and_an_older_one_reads_as_none() {
    let line = json!({"type": "hello", "protocol": 2, "version": "7.21.0", "fenced_links": ["/a/current"]});
    let Event::Hello { fenced_links, .. } = serde_json::from_value(line.clone()).unwrap() else { panic!("not a hello") };
    assert_eq!(fenced_links, ["/a/current"]);
    assert_eq!(serde_json::to_value(serde_json::from_value::<Event>(line.clone()).unwrap()).unwrap(), line);

    let old = json!({"type": "hello", "protocol": 2, "version": "7.20.0"});
    let Event::Hello { fenced_links, .. } = serde_json::from_value(old.clone()).unwrap() else { panic!("not a hello") };
    assert!(fenced_links.is_empty());
    assert_eq!(serde_json::to_value(serde_json::from_value::<Event>(old.clone()).unwrap()).unwrap(), old, "left out when empty");
}
