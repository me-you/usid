//! Integration tests for the `usid` command: output, exit codes and error handling.

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Output, Stdio};

fn usid(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_usid"))
        .args(args)
        .output()
        .expect("run usid")
}

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

#[test]
fn generates_count_ids() {
    let o = usid(&["3", "--long", "-d"]);
    assert_eq!(o.status.code(), Some(0));
    let out = stdout(&o);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|l| l.len() == 28 && usid::is_valid(l)));
    assert!(stderr(&o).is_empty());
}

#[test]
fn convert_prints_valid_ids_before_an_invalid_one() {
    let o = usid(&[
        "convert",
        "00000100000500000000",
        "invalid",
        "00000100000500000000",
    ]);
    assert_eq!(o.status.code(), Some(2));
    // The first ID was converted and is printed; processing stops at the invalid one
    assert_eq!(stdout(&o), "00000100000500000000\n");
    assert!(stderr(&o).contains("not a valid USID: invalid"));
}

#[test]
fn convert_rejects_length_change_after_earlier_output() {
    let o = usid(&["convert", "-n", "00000100000500000000"]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(stdout(&o), "00000000001000000005000000000000000\n");

    let o = usid(&[
        "convert",
        "--len",
        "20",
        "00000100000500000000",
        "0vRIwk08M0kX00000000000g",
    ]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(stdout(&o), "00000100000500000000\n");
    assert!(stderr(&o).contains("the length cannot be converted"));
}

#[test]
fn usage_errors_exit_with_2_and_print_nothing() {
    for args in [
        &["-x"][..],
        &["--len", "25"],
        &["--len"],
        &["abc"],
        &["1", "2"],
        &["convert"],
    ] {
        let o = usid(args);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(o.stdout.is_empty(), "{args:?}");
        assert!(stderr(&o).starts_with("usid: "), "{args:?}");
        assert!(stderr(&o).contains("Usage:"), "{args:?}");
    }
}

#[test]
fn help_and_version() {
    let o = usid(&["--help"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).starts_with("USID (Unique Sorted ID)"));
    let o = usid(&["-V"]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(stdout(&o), format!("usid {}\n", env!("CARGO_PKG_VERSION")));
}

/// Runs `cmd`, reads one line, then closes the pipe like `head -n 1` does.
/// The command must stop quietly with exit code 0
fn assert_quiet_on_closed_pipe(mut cmd: Command) {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run usid");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    out.read_line(&mut first).unwrap();
    assert!(usid::is_valid(first.trim_end()), "{first:?}");
    drop(out); // close the read end while usid is still writing
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(0), "stderr {err:?}");
    assert!(err.is_empty(), "stderr {err:?}");
}

/// `usid 1000000 | head -n 1`
#[test]
fn closed_pipe_while_generating_exits_quietly() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_usid"));
    cmd.arg("1000000");
    assert_quiet_on_closed_pipe(cmd);
}

// Converting to a pipe that has no reader is tested in `cli_closed_pipe.rs`
