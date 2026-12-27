//! The panic hook is global to the process, so this test has a file of its own.

use microprotocol_log::{install_panic_hook, subscriber, Level, Options, CURRENT};
use std::fs;
use std::thread;

#[test]
fn a_main_thread_panic_is_critical_and_another_threads_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("logs");
    tracing::subscriber::set_global_default(subscriber(&dir, Options::new(Level::Info))).unwrap();
    install_panic_hook();

    // a thread named "main" stands in for the process's main thread
    let r = thread::Builder::new().name("main".into()).spawn(|| panic!("boom")).unwrap().join();
    assert!(r.is_err());
    let r = thread::Builder::new().name("worker".into()).spawn(|| panic!("{}", String::from("bang"))).unwrap().join();
    assert!(r.is_err());

    let text = fs::read_to_string(dir.join(CURRENT)).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains(" critical pid "), "{}", lines[0]);
    assert!(lines[0].contains(" panic: panic in thread main at "), "{}", lines[0]);
    assert!(lines[0].ends_with(": boom"), "{}", lines[0]);
    assert!(lines[1].contains(" error pid "), "{}", lines[1]);
    assert!(lines[1].contains("panic in thread worker at "), "{}", lines[1]);
    assert!(lines[1].ends_with(": bang"), "{}", lines[1]);
}
