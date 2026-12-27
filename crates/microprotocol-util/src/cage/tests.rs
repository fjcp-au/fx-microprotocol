use super::*;

struct Fixture {
    _dir: tempfile::TempDir,
    root: String,
    home: String,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = real(dir.path()).unwrap();
    for sub in ["bin", "run"] {
        std::fs::create_dir(format!("{root}/{sub}")).unwrap();
    }
    std::fs::write(format!("{root}/bin/core"), "").unwrap();
    Fixture { root, home: real(&crate::home_dir()).unwrap(), _dir: dir }
}

fn cage(f: &Fixture) -> Cage {
    Cage { proxy_port: Some(8123), socket: format!("{}/run/s.sock", f.root).into(), ..Cage::default() }
}

#[test]
fn the_shared_shape_is_always_there() {
    let f = fixture();
    let (root, home) = (&f.root, &f.home);
    let profile = cage(&f).profile().unwrap();
    for expected in [
        "(version 1)\n(allow default)\n(deny network*)\n",
        "(allow network-outbound (remote ip \"localhost:8123\"))",
        &format!("(remote unix-socket (path-literal \"{root}/run/s.sock\"))"),
        &format!("(deny file-read* (subpath \"{home}\"))"),
        &format!("(allow file-read*\n  (literal \"{home}\")\n  (subpath \"{root}/run\")\n)"),
        "(deny file-write*)\n(allow file-write*\n  (subpath \"/dev\")\n)",
    ] {
        assert!(profile.contains(expected), "missing {expected} in\n{profile}");
    }
    assert!(!profile.contains("process"), "processes stay at the default unless asked: {profile}");
    // the socket need not exist yet: only its directory is resolved
    assert!(!Path::new(&format!("{root}/run/s.sock")).exists());
}

#[test]
fn named_paths_are_added_and_their_ancestors_may_be_stated() {
    let f = fixture();
    let home = &f.home;
    let profile = Cage {
        reads: vec![Filter::Subpath(format!("{home}/a/b/c")), Filter::Regex(format!("^{}/\\.x", regex_escape(home)))],
        writes: vec![Filter::Subpath(format!("{home}/a/state")), Filter::Literal("/elsewhere/f".into())],
        ..cage(&f)
    }.profile().unwrap();
    for expected in [
        &format!("(subpath \"{home}/a/b/c\")"),
        &format!("(regex #\"^{}/\\.x\")", regex_escape(home)),
        &format!("  (subpath \"/dev\")\n  (subpath \"{home}/a/state\")\n  (literal \"/elsewhere/f\")\n)"),
        "(allow file-read-metadata\n",
        // (the temp dir may itself be under home: its ancestors are listed too)
        &format!("\n  (literal \"{home}/a\")\n"),
        &format!("\n  (literal \"{home}/a/b\")\n"),
    ] {
        assert!(profile.contains(expected), "missing {expected} in\n{profile}");
    }
    assert!(!profile.contains(&format!("(literal \"{home}/a/b/c\")")), "the path itself is not an ancestor: {profile}");
}

#[test]
fn without_a_proxy_port_there_is_no_tcp() {
    let f = fixture();
    let profile = Cage { proxy_port: None, ..cage(&f) }.profile().unwrap();
    assert!(!profile.contains("remote ip"), "{profile}");
    assert!(profile.contains("(deny network*)"), "{profile}");
}

#[test]
fn exec_only_denies_every_other_exec_and_fork() {
    let f = fixture();
    let profile = Cage { exec_only: Some(format!("{}/bin/core", f.root).into()), ..cage(&f) }.profile().unwrap();
    assert!(profile.ends_with(&format!("(deny process-fork)\n(deny process-exec*)\n(allow process-exec (literal \"{}/bin/core\"))\n",
                                       f.root)), "{profile}");
}

#[test]
fn unresolvable_paths_are_refused() {
    let f = fixture();
    let err = Cage { socket: "/no/such/dir/s.sock".into(), ..cage(&f) }.profile().unwrap_err();
    assert!(err.starts_with("cannot resolve /no/such/dir: "), "{err}");
    let missing = format!("{}/bin/nope", f.root);
    let err = Cage { exec_only: Some(missing.clone().into()), ..cage(&f) }.profile().unwrap_err();
    assert!(err.starts_with(&format!("cannot resolve {missing}: ")), "{err}");
}

#[test]
fn paths_that_would_break_the_profile_are_refused() {
    let f = fixture();
    for name in ["q\"uote", "back\\slash"] {
        let odd = format!("{}/{name}", f.root);
        std::fs::create_dir(&odd).unwrap();
        assert_eq!(real(Path::new(&odd)).unwrap_err(), format!("unsupported character in path {odd}"));
        let in_odd = format!("{}/run/{name}", f.root);
        assert_eq!(real_in_dir(Path::new(&in_odd)).unwrap_err(), format!("unsupported character in path {in_odd}"));
    }
}

#[test]
fn real_in_dir_keeps_a_missing_name() {
    let f = fixture();
    assert_eq!(real_in_dir(Path::new(&format!("{}/run/later.sock", f.root))).unwrap(), format!("{}/run/later.sock", f.root));
    assert_eq!(real_in_dir(Path::new("/")).unwrap(), "/");
}

#[test]
fn ancestors_are_the_dirs_between_home_and_the_path() {
    assert_eq!(ancestors_under("/h", "/h/a/b/c"), ["/h/a", "/h/a/b"]);
    assert_eq!(ancestors_under("/h", "/h/a"), Vec::<String>::new());
    assert_eq!(ancestors_under("/h", "/h"), Vec::<String>::new());
    assert_eq!(ancestors_under("/h", "/hx/a/b"), Vec::<String>::new(), "a sibling of home is not under it");
    assert_eq!(ancestors_under("/h", "/elsewhere/a/b"), Vec::<String>::new());
}

#[test]
fn regex_metacharacters_are_escaped() {
    assert_eq!(regex_escape("/Users/x.y"), "/Users/x\\.y");
    assert_eq!(regex_escape("a\\.^$|?*+()[]{}z"), "a\\\\\\.\\^\\$\\|\\?\\*\\+\\(\\)\\[\\]\\{\\}z");
}

/// seatbelt compiles the full profile and runs the allowed executable under
/// it. outside the sandbox (the `outside_` name prefix puts it in the nextest outside profile):
/// seatbelts cannot nest, so it fails inside the sandbox
#[test]
fn outside_seatbelt_accepts_the_profile() {
    let nests = std::process::Command::new(SANDBOX_EXEC).args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
        .stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    assert!(nests, "sandbox-exec cannot nest here: this test runs outside the sandbox only");
    let f = fixture();
    let home = &f.home;
    let profile = Cage {
        reads: vec![Filter::Subpath(format!("{home}/a/b")), Filter::Regex(format!("^{}/\\.x", regex_escape(home)))],
        writes: vec![Filter::Subpath(format!("{home}/a/state"))],
        exec_only: Some("/usr/bin/true".into()),
        ..cage(&f)
    }.profile().unwrap();
    let status = std::process::Command::new(SANDBOX_EXEC).args(["-p", &profile, "/usr/bin/true"]).status().unwrap();
    assert!(status.success(), "sandbox-exec refused\n{profile}");
    let refused = std::process::Command::new(SANDBOX_EXEC).args(["-p", &profile, "/bin/echo", "x"])
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().unwrap();
    assert!(!refused.success(), "an exec beyond the allowed one ran");
}
