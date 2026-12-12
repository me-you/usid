//! `usid` command: generate and convert USIDs (Unique Sorted IDs).
//!
//! ```text
//! usid [options] [count]            generate IDs (default: one)
//! usid convert [options] <ID>...    convert existing IDs to another format
//! ```
//!
//! Run `usid --help` for all options. The ID format is described in the library docs and SPEC.md.

use std::io::{self, BufWriter, Write};

use usid::{Encoding, Format, Length, Usid};

const USAGE: &str = "\
USID (Unique Sorted ID) - short, time-sortable unique IDs

Usage: usid [options] [count]
       usid convert [options] <ID>...

Options:
  -l, --len <20|24|26>  Length of the ID (default: 24). Also --len=26
      --short           Same as --len 20
      --long            Same as --len 26
  -n, --number          Digits only (default: base62)
  -b, --base62          base62 0-9A-Za-z (default)
  -d, --dot             Separate parts with dots (seconds.nanoseconds.random)
      --no-dot          No separators (default)
  -h, --help            Print this help
  -V, --version         Print version

Lengths:
  length  base62  base62+dots  digits  digits+dots  random bits
    20      20        22         35        37          ~47.6
    24      24        26         42        44          ~71.5  (default)
    26      26        28         46        48          ~83.4

Examples:
  usid                  one 24-character ID
  usid --short          one 20-character ID
  usid --long -d        26-character ID with dots
  usid -nd 3            three IDs, digits with dots
  usid convert -n <ID>  convert an existing ID to digits (length is detected)

Note: base62 IDs are case-sensitive. Store them with a binary collation.";

fn main() {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let result = run(&mut out);
    // Lines written before an error are always printed: output is sequential, one line per ID
    let flushed = out.flush();
    let code = match result.and(flushed.map_err(Stop::Io)) {
        Ok(()) => 0,
        // The reader closed the pipe (e.g. `usid 100000 | head -n 1`): stop quietly
        Err(Stop::Io(e)) if e.kind() == io::ErrorKind::BrokenPipe => 0,
        Err(Stop::Io(e)) => {
            eprintln!("usid: cannot write output: {e}");
            1
        }
        Err(Stop::Generate(e)) => {
            eprintln!("usid: {e}");
            1
        }
        Err(Stop::Usage(msg)) => {
            eprintln!("usid: {msg}\n\n{USAGE}");
            2
        }
    };
    std::process::exit(code);
}

/// Why `run` stopped early
enum Stop {
    /// Writing the output failed
    Io(io::Error),
    /// Invalid arguments or IDs (exit code 2)
    Usage(String),
    /// An ID could not be generated (exit code 1)
    Generate(usid::Error),
}

impl From<io::Error> for Stop {
    fn from(e: io::Error) -> Self {
        Stop::Io(e)
    }
}

fn fail<T>(msg: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Usage(msg.into()))
}

/// Parses the arguments and writes the output, one line at a time
fn run(out: &mut impl Write) -> Result<(), Stop> {
    let mut args = std::env::args().skip(1).peekable();
    let convert = args.peek().map(String::as_str) == Some("convert");
    if convert {
        args.next();
    }

    let mut fmt = Format::default();
    let mut length: Option<Length> = None;
    let mut rest = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-n" | "--number" => fmt.encoding = Encoding::Decimal,
            "-b" | "--base62" => fmt.encoding = Encoding::Base62,
            "-d" | "--dot" => fmt.dot = true,
            "--no-dot" => fmt.dot = false,
            "--short" => length = Some(Length::L20),
            "--long" => length = Some(Length::L26),
            "-l" | "--len" => {
                let Some(v) = args.next() else {
                    return fail("--len requires a value: 20, 24 or 26");
                };
                length = Some(parse_length(&v)?);
            }
            "-h" | "--help" => {
                writeln!(out, "{USAGE}")?;
                return Ok(());
            }
            "-V" | "--version" => {
                writeln!(out, "usid {}", env!("CARGO_PKG_VERSION"))?;
                return Ok(());
            }
            s if s.starts_with("--len=") => length = Some(parse_length(&s["--len=".len()..])?),
            // Combined short flags such as -nd
            s if s.starts_with('-') && !s.starts_with("--") && s.len() > 2 => {
                for c in s[1..].chars() {
                    match c {
                        'n' => fmt.encoding = Encoding::Decimal,
                        'b' => fmt.encoding = Encoding::Base62,
                        'd' => fmt.dot = true,
                        'l' => {
                            return fail("-l cannot be combined with other flags; use e.g. -l 24")
                        }
                        _ => return fail(format!("unknown option: -{c}")),
                    }
                }
            }
            s if s.starts_with('-') => return fail(format!("unknown option: {s}")),
            _ => rest.push(arg),
        }
    }

    if convert {
        if rest.is_empty() {
            return fail("no ID to convert");
        }
        // IDs before an invalid one are converted and printed; then the command exits with 2
        for s in rest {
            let Some(id) = Usid::parse(&s) else {
                return fail(format!("not a valid USID: {s}"));
            };
            if let Some(l) = length {
                if l != id.length() {
                    return fail(format!(
                        "{s} is a {}-character USID; the length cannot be converted (remove --len / --short / --long)",
                        id.length().chars()
                    ));
                }
            }
            writeln!(out, "{}", id.format(fmt))?;
        }
        return Ok(());
    }

    let length = length.unwrap_or_default();
    let count: usize = match rest.as_slice() {
        [] => 1,
        [n] => match n.parse() {
            Ok(n) => n,
            Err(_) => return fail(format!("count must be a number: {n}")),
        },
        _ => return fail("too many arguments"),
    };

    for _ in 0..count {
        let id = Usid::new(length).map_err(Stop::Generate)?;
        writeln!(out, "{}", id.format(fmt))?;
    }
    Ok(())
}

fn parse_length(s: &str) -> Result<Length, Stop> {
    match s.parse().ok().and_then(Length::from_chars) {
        Some(l) => Ok(l),
        None => fail(format!("length must be 20, 24 or 26: {s}")),
    }
}
