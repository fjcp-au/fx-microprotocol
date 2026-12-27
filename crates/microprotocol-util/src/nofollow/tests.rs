use std::os::unix::fs::symlink;

use super::*;

/// a canonical temp folder (macOS's temp folders are behind `/var`, itself a link)
fn root() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let real = std::fs::canonicalize(tmp.path()).unwrap();
    // the sandbox keeps a test from opening `/` and the folders above its own: walks start in the temp folder
    ANCHOR.with(|a| *a.borrow_mut() = Some(real.clone()));
    (tmp, real)
}

fn decl(pairs: &[(&Path, &Path)]) -> Declared {
    Declared::new(pairs.iter().map(|(a, b)| (a.to_path_buf(), b.to_path_buf())))
}

fn refused(e: &io::Error) -> &LinkRefused {
    link_refused(e).unwrap_or_else(|| panic!("not a link refusal: {e}"))
}

#[test]
fn create_dir_all_over_an_undeclared_link_is_refused() {
    let (_t, r) = root();
    std::fs::create_dir(r.join("real")).unwrap();
    symlink(r.join("real"), r.join("alias")).unwrap();
    let dir = Dir::open_root(&r).unwrap();
    let e = dir.create_dir_all(Path::new("alias/sub")).unwrap_err();
    assert!(link_refused(&e).is_some(), "{e}");
    assert!(!r.join("real/sub").exists());
}

#[test]
fn an_undeclared_link_is_refused_naming_where_it_leads() {
    let (_t, r) = root();
    std::fs::create_dir(r.join("real")).unwrap();
    std::fs::write(r.join("real/f"), "x").unwrap();
    symlink(r.join("real"), r.join("alias")).unwrap();
    let e = Dir::open(&r.join("alias"), &Declared::none()).unwrap_err();
    assert_eq!(refused(&e).target, r.join("real"));
    assert_eq!(refused(&e).path, r.join("alias"));
    let e = open_file(&r.join("alias/f"), &Declared::none()).unwrap_err();
    assert_eq!(refused(&e).path, r.join("alias"));
    let dir = Dir::open_root(&r).unwrap();
    assert!(link_refused(&dir.open_dir(OsStr::new("alias")).unwrap_err()).is_some());
    symlink(r.join("real/f"), r.join("flink")).unwrap();
    assert!(link_refused(&dir.open_file(OsStr::new("flink")).unwrap_err()).is_some());
}

#[test]
fn a_declared_link_is_followed_and_the_same_link_re_pointed_is_refused() {
    let (_t, r) = root();
    std::fs::create_dir(r.join("real")).unwrap();
    std::fs::create_dir(r.join("other")).unwrap();
    std::fs::write(r.join("real/f"), "real").unwrap();
    std::fs::write(r.join("other/f"), "other").unwrap();
    symlink(r.join("real"), r.join("alias")).unwrap();
    let declared = decl(&[(&r.join("alias"), &r.join("real/"))]);
    assert_eq!(read_file(&r.join("alias/f"), &declared).unwrap(), b"real");
    assert_eq!(Dir::open(&r.join("alias"), &declared).unwrap().path(), r.join("real"));
    std::fs::remove_file(r.join("alias")).unwrap();
    symlink(r.join("other"), r.join("alias")).unwrap();
    let e = read_file(&r.join("alias/f"), &declared).unwrap_err();
    assert_eq!(refused(&e).target, r.join("other"));
}

#[test]
fn a_relative_target_is_taken_from_the_links_folder() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("a/real")).unwrap();
    std::fs::write(r.join("a/real/f"), "x").unwrap();
    std::fs::create_dir(r.join("b")).unwrap();
    symlink("../a/real", r.join("b/alias")).unwrap();
    let declared = decl(&[(&r.join("b/alias"), &r.join("a/real"))]);
    assert_eq!(read_file(&r.join("b/alias/f"), &declared).unwrap(), b"x");
}

#[test]
fn a_link_inside_a_declared_folder_needs_its_own_entry() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("real/sub")).unwrap();
    std::fs::write(r.join("real/sub/f"), "x").unwrap();
    std::fs::create_dir(r.join("elsewhere")).unwrap();
    std::fs::write(r.join("elsewhere/f"), "y").unwrap();
    symlink(r.join("real"), r.join("alias")).unwrap();
    symlink(r.join("elsewhere"), r.join("real/inner")).unwrap();
    let declared = decl(&[(&r.join("alias"), &r.join("real"))]);
    assert!(read_file(&r.join("alias/sub/f"), &declared).is_ok());
    let e = read_file(&r.join("alias/inner/f"), &declared).unwrap_err();
    assert_eq!(refused(&e).path, r.join("real/inner"));
    let both = decl(&[(&r.join("alias"), &r.join("real")), (&r.join("real/inner"), &r.join("elsewhere"))]);
    assert_eq!(read_file(&r.join("alias/inner/f"), &both).unwrap(), b"y");
}

#[test]
fn a_target_that_is_itself_a_link_needs_its_own_entry() {
    let (_t, r) = root();
    std::fs::create_dir(r.join("real")).unwrap();
    std::fs::write(r.join("real/f"), "x").unwrap();
    symlink(r.join("real"), r.join("hop2")).unwrap();
    symlink(r.join("hop2"), r.join("hop1")).unwrap();
    let one = decl(&[(&r.join("hop1"), &r.join("hop2"))]);
    let e = read_file(&r.join("hop1/f"), &one).unwrap_err();
    assert_eq!(refused(&e).path, r.join("hop2"));
    let two = decl(&[(&r.join("hop1"), &r.join("hop2")), (&r.join("hop2"), &r.join("real"))]);
    assert_eq!(read_file(&r.join("hop1/f"), &two).unwrap(), b"x");
}

#[test]
fn a_declared_link_reached_through_a_linked_parent_is_followed() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("home/cfg")).unwrap();
    std::fs::create_dir(r.join("store")).unwrap();
    std::fs::write(r.join("store/f"), "x").unwrap();
    symlink(r.join("store"), r.join("home/cfg/rules")).unwrap();
    symlink(r.join("home"), r.join("via")).unwrap();
    // declared by a path through the link `via`, the walk reaches it at the real folder
    let declared = decl(&[(&r.join("via/cfg/rules"), &r.join("store"))]);
    let start = Dir::open_root(&r.join("via")).unwrap();
    assert_eq!(start.path(), r.join("home"));
    let start = Dir::open_root_declaring(&r.join("via"), declared).unwrap();
    assert_eq!(start.open_rel(Path::new("cfg/rules")).unwrap().read_file(OsStr::new("f")).unwrap(), b"x");
}

#[test]
fn a_path_only_link_is_followed_wherever_it_leads_and_a_target_link_only_to_its_target() {
    let (_t, r) = root();
    std::fs::create_dir(r.join("one")).unwrap();
    std::fs::create_dir(r.join("two")).unwrap();
    std::fs::write(r.join("one/f"), "1").unwrap();
    std::fs::write(r.join("two/f"), "2").unwrap();
    symlink(r.join("one"), r.join("alias")).unwrap();
    let any = Declared::with_path_only([(r.join("alias"), None)]);
    assert_eq!(read_file(&r.join("alias/f"), &any).unwrap(), b"1");
    // the same link, re-pointed: the path-only entry still follows it
    std::fs::remove_file(r.join("alias")).unwrap();
    symlink(r.join("two"), r.join("alias")).unwrap();
    assert_eq!(read_file(&r.join("alias/f"), &any).unwrap(), b"2");
    // an entry with a target follows it only there
    let to_one = decl(&[(&r.join("alias"), &r.join("one"))]);
    assert!(link_refused(&read_file(&r.join("alias/f"), &to_one).unwrap_err()).is_some());
    // another path is not declared by it
    symlink(r.join("one"), r.join("other")).unwrap();
    assert!(link_refused(&read_file(&r.join("other/f"), &any).unwrap_err()).is_some());
}

#[test]
fn a_within_link_is_followed_only_to_a_direct_child_of_its_folder() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("v/1/deep")).unwrap();
    std::fs::create_dir(r.join("v/2")).unwrap();
    std::fs::create_dir(r.join("elsewhere")).unwrap();
    for d in ["v/1", "v/2", "v/1/deep", "elsewhere"] {
        std::fs::write(r.join(d).join("f"), d).unwrap();
    }
    std::fs::write(r.join("v/file"), "file").unwrap();
    let within = Declared::with_leads([(r.join("current"), Leads::Within(r.join("v")))]);
    // a direct child, absolute: followed, and again once re-pointed to another child
    symlink(r.join("v/1"), r.join("current")).unwrap();
    assert_eq!(read_file(&r.join("current/f"), &within).unwrap(), b"v/1");
    std::fs::remove_file(r.join("current")).unwrap();
    // a relative target is made absolute from the link's folder
    symlink("v/2", r.join("current")).unwrap();
    assert_eq!(read_file(&r.join("current/f"), &within).unwrap(), b"v/2");
    // a deeper folder, the folder itself, and one elsewhere are refused
    for target in [r.join("v/1/deep"), r.join("v"), r.join("elsewhere")] {
        std::fs::remove_file(r.join("current")).unwrap();
        symlink(&target, r.join("current")).unwrap();
        assert!(link_refused(&read_file(&r.join("current/f"), &within).unwrap_err()).is_some(), "{target:?}");
    }
    // the kind counts: a link to a file child is refused, read as a file or walked as a folder
    std::fs::remove_file(r.join("current")).unwrap();
    symlink(r.join("v/file"), r.join("current")).unwrap();
    assert!(link_refused(&read_file(&r.join("current"), &within).unwrap_err()).is_some());
    assert!(link_refused(&read_file(&r.join("current/f"), &within).unwrap_err()).is_some());
}

#[test]
fn a_within_folder_written_through_a_link_higher_up_still_matches() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("real/v/1")).unwrap();
    std::fs::write(r.join("real/v/1/f"), "x").unwrap();
    symlink(r.join("real"), r.join("via")).unwrap();
    symlink(r.join("real/v/1"), r.join("real/current")).unwrap();
    let within = Declared::with_leads([(r.join("real/current"), Leads::Within(r.join("via/v")))]);
    assert_eq!(read_file(&r.join("real/current/f"), &within).unwrap(), b"x");
}

#[cfg(target_os = "macos")]
#[test]
fn a_folder_passed_through_needs_search_not_read() {
    use std::os::unix::fs::PermissionsExt;
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("a/b")).unwrap();
    std::fs::write(r.join("a/b/f"), "x").unwrap();
    struct Restore(PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    let restore = Restore(r.join("a"));
    std::fs::set_permissions(r.join("a"), std::fs::Permissions::from_mode(0o111)).unwrap();
    let got = Dir::open(&r.join("a/b"), &Declared::none()).and_then(|d| d.read_file(OsStr::new("f")));
    drop(restore);
    assert_eq!(got.unwrap(), b"x");
}

#[test]
fn outside_a_system_link_is_followed() {
    assert!(Dir::open(Path::new("/tmp"), &Declared::none()).is_ok());
    assert!(Dir::open(Path::new("/var"), &Declared::none()).is_ok());
}

#[test]
fn a_link_this_user_owns_is_not_a_system_link() {
    let (_t, r) = root();
    std::fs::create_dir(r.join("real")).unwrap();
    symlink(r.join("real"), r.join("alias")).unwrap();
    assert!(link_refused(&Dir::open(&r.join("alias"), &Declared::none()).unwrap_err()).is_some());
}

#[test]
fn deleting_removes_a_declared_link_and_never_its_target() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("real")).unwrap();
    std::fs::write(r.join("real/f"), "x").unwrap();
    std::fs::create_dir(r.join("work")).unwrap();
    symlink(r.join("real"), r.join("work/alias")).unwrap();
    let declared = decl(&[(&r.join("work/alias"), &r.join("real"))]);
    let work = Dir::open_root_declaring(&r.join("work"), declared).unwrap();
    let done = work.remove_contents(&[]);
    assert_eq!((done.removed, done.failed.len()), (1, 0));
    assert_eq!(done.links, vec![(r.join("work/alias"), r.join("real"))]);
    assert!(r.join("real/f").exists());
    assert!(std::fs::symlink_metadata(r.join("work/alias")).is_err());
}

#[test]
fn a_folder_swapped_for_a_declared_link_during_a_removal_is_refused_not_entered() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("real")).unwrap();
    std::fs::write(r.join("real/f"), "x").unwrap();
    std::fs::create_dir_all(r.join("work/sub")).unwrap();
    let declared = decl(&[(&r.join("work/sub"), &r.join("real"))]);
    let work = Dir::open_root_declaring(&r.join("work"), declared).unwrap();
    let swap = r.clone();
    AFTER_KIND.with(|h| {
        *h.borrow_mut() = Some(Box::new(move |_, _| {
            std::fs::remove_dir(swap.join("work/sub")).unwrap();
            symlink(swap.join("real"), swap.join("work/sub")).unwrap();
        }));
    });
    let e = work.remove_entry(OsStr::new("sub")).unwrap_err();
    AFTER_KIND.with(|h| *h.borrow_mut() = None);
    assert!(link_refused(&e).is_some(), "{e}");
    assert!(r.join("real/f").exists());
}

#[test]
fn a_link_swapped_in_between_two_steps_of_the_walk_is_refused() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("work/a/b")).unwrap();
    std::fs::write(r.join("work/a/b/f"), "x").unwrap();
    std::fs::create_dir_all(r.join("secret")).unwrap();
    let work = Dir::open_root(&r.join("work")).unwrap();
    let swap = r.clone();
    BEFORE_OPEN.with(|h| {
        *h.borrow_mut() = Some(Box::new(move |_, name| {
            if name == "b" {
                std::fs::remove_dir_all(swap.join("work/a/b")).unwrap();
                symlink(swap.join("secret"), swap.join("work/a/b")).unwrap();
            }
        }));
    });
    let e = work.open_rel(Path::new("a/b")).unwrap_err();
    BEFORE_OPEN.with(|h| *h.borrow_mut() = None);
    assert_eq!(refused(&e).target, r.join("secret"));
}

#[test]
fn a_link_swapped_in_during_the_walk_from_the_root_is_refused() {
    let (_t, r) = root();
    std::fs::create_dir_all(r.join("a/b")).unwrap();
    std::fs::write(r.join("a/b/f"), "x").unwrap();
    std::fs::create_dir(r.join("secret")).unwrap();
    let swap = r.clone();
    BEFORE_WALK.with(|h| {
        *h.borrow_mut() = Some(Box::new(move |here, name| {
            if here == swap.join("a") && name == "b" {
                std::fs::remove_dir_all(swap.join("a/b")).unwrap();
                symlink(swap.join("secret"), swap.join("a/b")).unwrap();
            }
        }));
    });
    let e = open_file(&r.join("a/b/f"), &Declared::none()).unwrap_err();
    BEFORE_WALK.with(|h| *h.borrow_mut() = None);
    assert_eq!(refused(&e).target, r.join("secret"));
}

#[test]
fn a_new_file_is_never_written_through_a_link() {
    let (_t, r) = root();
    std::fs::write(r.join("victim"), "keep").unwrap();
    symlink(r.join("victim"), r.join("w")).unwrap();
    let dir = Dir::open_root(&r).unwrap();
    assert!(dir.write_new(OsStr::new("w"), b"bad").is_err());
    assert_eq!(std::fs::read(r.join("victim")).unwrap(), b"keep");
    dir.write_new(OsStr::new("ok"), b"fine").unwrap();
    assert_eq!(dir.read_file(OsStr::new("ok")).unwrap(), b"fine");
}

#[test]
fn a_path_with_dot_dot_or_a_relative_path_is_refused() {
    assert!(open_file(Path::new("/a/../b"), &Declared::none()).is_err());
    assert!(open_file(Path::new("a/b"), &Declared::none()).is_err());
}

#[test]
fn a_loop_of_declared_links_stops() {
    let (_t, r) = root();
    symlink(r.join("two"), r.join("one")).unwrap();
    symlink(r.join("one"), r.join("two")).unwrap();
    let declared = decl(&[(&r.join("one"), &r.join("two")), (&r.join("two"), &r.join("one"))]);
    let e = Dir::open(&r.join("one"), &declared).unwrap_err();
    assert!(e.to_string().contains("links followed"), "{e}");
}

#[test]
fn a_lone_file_is_read_as_sole() {
    let (_t, r) = root();
    std::fs::write(r.join("f"), "x").unwrap();
    assert_eq!(read_sole(&r.join("f"), &Declared::none()).unwrap(), b"x");
}

#[test]
fn outside_a_file_with_other_hard_links_is_not_read_as_sole() {
    let (_t, r) = root();
    std::fs::write(r.join("f"), "x").unwrap();
    std::fs::hard_link(r.join("f"), r.join("g")).unwrap();
    let e = read_sole(&r.join("f"), &Declared::none()).unwrap_err();
    assert_eq!(hard_linked(&e).unwrap().links, 2);
}

#[test]
fn declared_leaves_out_a_relative_entry() {
    assert!(Declared::new([(PathBuf::from("a"), PathBuf::from("/b"))]).is_empty());
    assert!(Declared::new([(PathBuf::from("/a"), PathBuf::from("b"))]).is_empty());
}

/// make a FIFO (a named pipe): opening one for reading blocks until a writer comes
fn mkfifo(path: &Path) {
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
}

/// run `f` on a thread and give it a few seconds: a hang is a failure, not a stuck test run
fn within<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(5)).expect("the open blocked on a FIFO")
}

#[test]
fn a_fifo_planted_at_an_entry_is_refused_not_waited_on() {
    let (_t, r) = root();
    std::fs::create_dir(r.join("work")).unwrap();
    mkfifo(&r.join("work/AGENTS.md"));
    let work = Dir::open_root(&r.join("work")).unwrap();
    let e = within(move || work.open_file(OsStr::new("AGENTS.md")).unwrap_err());
    assert!(e.to_string().contains("not a file"), "{e}");
}

#[test]
fn a_declared_link_to_a_fifo_is_refused_not_waited_on() {
    let (_t, r) = root();
    std::fs::create_dir(r.join("work")).unwrap();
    mkfifo(&r.join("pipe"));
    symlink(r.join("pipe"), r.join("work/alias")).unwrap();
    let declared = decl(&[(&r.join("work/alias"), &r.join("pipe"))]);
    let work = Dir::open_root_declaring(&r.join("work"), declared).unwrap();
    let e = within(move || work.open_file(OsStr::new("alias")).unwrap_err());
    assert!(e.to_string().contains("not a file"), "{e}");
}

#[test]
fn a_fifo_at_the_end_of_a_path_is_refused_not_waited_on() {
    let (_t, r) = root();
    mkfifo(&r.join("pipe"));
    let p = r.join("pipe");
    let e = within(move || open_file(&p, &Declared::none()).unwrap_err());
    assert!(e.to_string().contains("not a file"), "{e}");
}
