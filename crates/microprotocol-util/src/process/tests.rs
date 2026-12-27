//! The ancestry walk, alone: the process table is made up

use super::*;

fn proc(pid: i32, ppid: i32, start: u64) -> Proc {
    Proc { pid, ppid, start: (start, 0) }
}

#[test]
fn descendants_are_found_through_every_level_and_not_the_root_or_others() {
    // 10 is the shell; 11 and 12 its children; 13 a grandchild; 20 is another tree
    let table = [proc(1, 0, 1), proc(10, 1, 5), proc(11, 10, 6), proc(12, 10, 6), proc(13, 11, 7), proc(20, 1, 5), proc(21, 20, 6)];
    let mut found: Vec<i32> = descendants(&table, 10).iter().map(|process| process.pid).collect();
    found.sort();
    assert_eq!(found, [11, 12, 13]);
}

#[test]
fn a_command_that_left_the_shells_group_is_still_below_it() {
    let table = [proc(10, 1, 5), proc(11, 10, 6), proc(12, 11, 6)];
    assert_eq!(descendants(&table, 10).len(), 2);
}

#[test]
fn a_cycle_in_a_bad_table_ends() {
    let table = [proc(10, 11, 5), proc(11, 10, 5)];
    assert_eq!(descendants(&table, 10).len(), 1);
}

#[test]
fn a_reused_pid_is_not_still_alive() {
    let before = [proc(11, 10, 6), proc(12, 10, 6)];
    let now = [proc(11, 10, 6), proc(12, 99, 400)];
    assert_eq!(still_alive(&before, &now), [proc(11, 10, 6)]);
}

// outside the sandbox: it denies the process listing (proc_listallpids sees nothing)
#[cfg(target_os = "macos")]
#[test]
fn outside_the_snapshot_sees_this_process_below_its_parent() {
    let table = snapshot();
    let me = std::process::id() as i32;
    let mine = table.iter().find(|process| process.pid == me).expect("this process");
    assert!(descendants(&table, mine.ppid).iter().any(|process| process.pid == me));
}
