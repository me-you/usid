//! `usid convert` writing to a pipe that has no reader: it must exit quietly with code 0.
//!
//! The pipe is created and its read end closed before usid starts, so usid's first write always
//! fails with a broken pipe, whatever the output size, pipe buffer size or scheduling.
//! (Closing the pipe in the middle of the output is tested in `cli.rs`.)
//!
//! This is a separate test binary with a single test. On Unix the pipe is created without
//! close-on-exec, so a process spawned by another test at the same moment could inherit the read
//! end and keep the pipe open; with one test per binary nothing else spawns.
//!
//! `std::io::pipe` needs Rust 1.87 and the crate supports 1.70, so the OS function is called
//! directly.

use std::fs::File;
use std::io::Read;
use std::process::{Command, Stdio};

/// (read end, write end) of a new anonymous pipe
#[cfg(unix)]
fn pipe() -> (File, File) {
    use std::os::unix::io::FromRawFd;
    extern "C" {
        fn pipe(fds: *mut std::ffi::c_int) -> std::ffi::c_int;
    }
    let mut fds: [std::ffi::c_int; 2] = [0; 2];
    // SAFETY: `fds` has room for the two descriptors pipe(2) writes
    let r = unsafe { pipe(fds.as_mut_ptr()) };
    assert_eq!(r, 0, "pipe: {}", std::io::Error::last_os_error());
    // SAFETY: both descriptors are new and owned only by the returned files
    unsafe { (File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) }
}

/// (read end, write end) of a new anonymous pipe
#[cfg(windows)]
fn pipe() -> (File, File) {
    use std::ffi::c_void;
    use std::os::windows::io::{FromRawHandle, RawHandle};
    #[link(name = "kernel32")]
    extern "system" {
        fn CreatePipe(
            read: *mut RawHandle,
            write: *mut RawHandle,
            attributes: *const c_void,
            size: u32,
        ) -> i32;
    }
    let mut read: RawHandle = std::ptr::null_mut();
    let mut write: RawHandle = std::ptr::null_mut();
    // SAFETY: the out pointers are valid; null attributes = handles not inheritable (std makes the
    // child's copy inheritable when it spawns); size 0 = default buffer size
    let ok = unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) };
    assert_ne!(ok, 0, "CreatePipe: {}", std::io::Error::last_os_error());
    // SAFETY: both handles are new and owned only by the returned files
    unsafe { (File::from_raw_handle(read), File::from_raw_handle(write)) }
}

#[test]
fn convert_to_pipe_without_reader_exits_quietly() {
    let (read, write) = pipe();
    drop(read); // no reader from the start

    let mut child = Command::new(env!("CARGO_BIN_EXE_usid"))
        .arg("convert")
        .args(std::iter::repeat("00000100000500000000").take(100))
        .stdout(Stdio::from(write)) // the parent's copy is closed after spawning
        .stderr(Stdio::piped())
        .spawn()
        .expect("run usid");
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
