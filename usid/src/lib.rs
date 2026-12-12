//! # USID — Unique Sorted ID
//!
//! Short, time-sortable, URL-safe unique IDs.
//!
//! ```
//! let id = usid::generate().unwrap();          // e.g. "0vRafx0q5naxtmrcqpOZjsHr"
//! assert_eq!(id.len(), 24);
//! let parsed: usid::Usid = id.parse().unwrap(); // any of the 12 formats
//! assert_eq!(parsed.to_string(), id);
//! ```
//!
//! ## Format
//!
//! A USID is three fixed-width, zero-padded parts: seconds, nanoseconds and random.
//! Three [`Length`]s (amount of randomness), two [`Encoding`]s and an optional dot
//! separator give 12 formats. The full specification is in `SPEC.md`.
//!
//! ```text
//! length  base62       base62+dots  digits         digits+dots  random
//!   20    20 (6+6+8)   22           35 (11+9+15)   37           ~47.6 bits
//!   24    24 (6+6+12)  26           42 (11+9+22)   44           ~71.5 bits  <- default
//!   26    26 (6+6+14)  28           46 (11+9+26)   48           ~83.4 bits
//!
//!  seconds     : seconds since 2000-01-01T00:00:00Z (UTC), until year 3799
//!  nanoseconds : 0 - 999,999,999
//!  random      : CSPRNG (per-thread ChaCha12, periodically reseeded from the OS)
//! ```
//!
//! - Within one format, byte-wise string order equals value order.
//! - IDs of different lengths still sort by time: the time part has the same position and width.
//! - One generator (the state of one instance of this library, normally one per process) issues
//!   strictly increasing times, in the order it assigns them, even if the clock repeats or goes
//!   back. With concurrent calls, that order can differ from the order in which the calls return.
//! - Separate generators (processes, machines, browser tabs) rely on the random part to avoid
//!   collisions. Their real-time or causal order is not guaranteed, since clocks differ.
//! - The time part has a resolution of 1 ns; the actual clock resolution and accuracy depend on the
//!   OS and runtime. While the clock is behind the last issued time (it went back, or many IDs were
//!   made within one clock tick), the embedded time runs ahead of the clock.
//! - [`Usid::parse`] and [`Usid::format`] convert between encodings and separators
//!   (the length cannot be changed).
//!
//! ## `fork`
//!
//! The generator state and the per-thread random number generator are copied by `fork(2)` and are
//! not reseeded in the child. A child process that keeps generating IDs shares the parent's last
//! issued time and random sequence, so the two can produce colliding IDs. If a forked child must
//! generate IDs, reseed the random number generator in the child first with
//! `rand::rng().reseed()` (rand 0.9, the version this crate uses), or exec a new program.
//! Ordering across a `fork` is not guaranteed either way.
//!
//! ## Storing USIDs in a database
//!
//! base62 USIDs are case-sensitive: `a` and `A` are different values. In a case-insensitive
//! column (MySQL's default `utf8mb4_0900_ai_ci`, SQL Server's `_CI_` collations) different IDs
//! compare equal. With a linguistic collation (PostgreSQL `en_US`, ...) `ORDER BY` does not follow
//! creation order. Use a collation that compares bytes:
//!
//! ```sql
//! -- MySQL / MariaDB
//! id CHAR(24) CHARACTER SET ascii COLLATE ascii_bin NOT NULL
//! -- PostgreSQL
//! id CHAR(24) COLLATE "C" NOT NULL
//! -- SQL Server
//! id CHAR(24) COLLATE Latin1_General_100_BIN2 NOT NULL
//! -- SQLite: keep the default BINARY collation, never COLLATE NOCASE
//! ```
//!
//! If the collation cannot be changed, use [`Encoding::Decimal`].
//!
//! ## WebAssembly (`wasm32-unknown-unknown`)
//!
//! `std::time::SystemTime` does not work in browsers, so on this target the crate reads
//! `performance.timeOrigin + performance.now()` (or `Date.now()`) and seeds its random number
//! generator from `crypto.getRandomValues`. Nothing needs to be configured. Browsers coarsen the
//! clock to 5 µs - 1 ms, so prefer the 24- or 26-character length when many tabs or devices
//! generate IDs.
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use rand::Rng;

/// base62 alphabet in ASCII order, so fixed-width strings sort like their values
const ALPHABET: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Unix seconds of 2000-01-01T00:00:00Z
const EPOCH_2000_SECS: u64 = 946_684_800;
const NANOS_PER_SEC: u128 = 1_000_000_000;

/// Width of seconds / nanoseconds: [base62, decimal]
const SEC_WIDTH: [usize; 2] = [6, 11];
const NANO_WIDTH: [usize; 2] = [6, 9];

/// Upper bound of the seconds part: 62^6 (about 1,800 years)
const MAX_SECS: u64 = 62u64.pow(6);

const SEPARATOR: char = '.';

/// Generator state of this library instance: every ID made through [`Usid::new`] and the
/// `generate*` functions takes its time from here
static STATE: TimeState = TimeState::new();

/// Reference point, split into seconds and sub-second nanoseconds so that generating an ID
/// needs no u128 division
struct Base {
    /// Nanoseconds since 2000
    nanos: u128,
    /// Whole seconds of `nanos`
    secs: u64,
    /// Sub-second part of `nanos` (0 - 999,999,999)
    sub: u64,
}

impl Base {
    fn new(nanos: u128) -> Self {
        Base {
            nanos,
            secs: (nanos / NANOS_PER_SEC) as u64,
            sub: (nanos % NANOS_PER_SEC) as u64,
        }
    }
}

/// Issues strictly increasing times. The clock reading is passed in, so tests can use a fixed,
/// backward-moving or near-limit clock.
struct TimeState {
    /// Time of the first ID (nanoseconds since 2000); set once, afterwards only read
    base: OnceLock<Base>,
    /// Offset from `base` (ns) of the last issued time. Updated lock-free with compare-and-swap.
    /// Storing only the offset fits in 64 bits (about 584 years of uptime); the IDs themselves
    /// are valid until 3799.
    last: AtomicU64,
}

/// Longest possible ID (26-character length, digits, dots)
const MAX_ID_LEN: usize = 48;

/// Length of a USID (characters in base62 without dots); determines the amount of randomness
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Length {
    /// 20 characters (~47.6 random bits). For IDs generated by a single process
    L20,
    /// 24 characters (~71.5 random bits). The default
    #[default]
    L24,
    /// 26 characters (~83.4 random bits). At least as hard to guess as a ULID
    L26,
}

impl Length {
    pub const ALL: [Length; 3] = [Length::L20, Length::L24, Length::L26];

    /// From 20, 24 or 26
    pub fn from_chars(n: usize) -> Option<Self> {
        match n {
            20 => Some(Length::L20),
            24 => Some(Length::L24),
            26 => Some(Length::L26),
            _ => None,
        }
    }

    /// Number of characters in base62 without dots
    pub fn chars(self) -> usize {
        match self {
            Length::L20 => 20,
            Length::L24 => 24,
            Length::L26 => 26,
        }
    }

    /// base62 digits of the random part
    fn rand_base62_digits(self) -> u32 {
        (self.chars() - SEC_WIDTH[0] - NANO_WIDTH[0]) as u32
    }

    /// Range of the random part (0..this)
    fn rand_space(self) -> u128 {
        62u128.pow(self.rand_base62_digits())
    }

    /// base62 digits of the low half when the random part is split into two u64 halves.
    /// u128 arithmetic is slow, so generation and base62 encoding work on two u64 values
    fn rand_low_digits(self) -> u32 {
        self.rand_base62_digits() / 2
    }

    /// Range of the high half (0..this)
    fn rand_high_space(self) -> u64 {
        62u64.pow(self.rand_base62_digits() - self.rand_low_digits())
    }

    /// Range of the low half (0..this)
    fn rand_low_space(self) -> u64 {
        62u64.pow(self.rand_low_digits())
    }

    /// Decimal digits of the random part (enough for its maximum value)
    fn rand_decimal_digits(self) -> usize {
        (self.rand_space() - 1).to_string().len()
    }

    /// Approximate number of random bits
    pub fn random_bits(self) -> f64 {
        self.rand_base62_digits() as f64 * 62f64.log2()
    }
}

/// Character set of a USID
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Encoding {
    /// base62, `0-9A-Za-z` (short)
    #[default]
    Base62,
    /// Digits `0-9` only
    Decimal,
}

/// Output format: encoding and separators
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Format {
    pub encoding: Encoding,
    /// `true` separates the parts with dots: `seconds.nanoseconds.random`
    pub dot: bool,
}

impl Format {
    /// All four formats
    pub const ALL: [Format; 4] = [
        Format {
            encoding: Encoding::Base62,
            dot: false,
        },
        Format {
            encoding: Encoding::Base62,
            dot: true,
        },
        Format {
            encoding: Encoding::Decimal,
            dot: false,
        },
        Format {
            encoding: Encoding::Decimal,
            dot: true,
        },
    ];

    /// Number of characters of an ID of `length` in this format
    pub fn id_len(&self, length: Length) -> usize {
        self.widths(length).iter().sum::<usize>() + if self.dot { 2 } else { 0 }
    }

    /// Width of each part: [seconds, nanoseconds, random]
    fn widths(&self, length: Length) -> [usize; 3] {
        match self.encoding {
            Encoding::Base62 => [
                SEC_WIDTH[0],
                NANO_WIDTH[0],
                length.rand_base62_digits() as usize,
            ],
            Encoding::Decimal => [SEC_WIDTH[1], NANO_WIDTH[1], length.rand_decimal_digits()],
        }
    }
}

/// Error returned when generating an ID
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The system clock is before 2000-01-01 or beyond the representable range (year 3799)
    ClockOutOfRange,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::ClockOutOfRange => write!(f, "system clock is out of range"),
        }
    }
}

impl std::error::Error for Error {}

/// Error returned by [`Usid::from_str`](std::str::FromStr) for strings that are not a USID
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError;

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid USID")
    }
}

impl std::error::Error for ParseError {}

/// A USID value
///
/// Values are ordered by seconds, then nanoseconds, then the value of the random part, then
/// length (20 < 24 < 26), as defined in `SPEC.md`. For IDs issued by one generator this is the
/// order in which their timestamps were assigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Usid {
    secs: u64,
    nanos: u32,
    /// random = rand_hi * 62^(low digits) + rand_lo (high half first, so ordering matches the value)
    rand_hi: u64,
    rand_lo: u64,
    length: Length,
}

impl Usid {
    /// Generates a new ID of the given length
    pub fn new(length: Length) -> Result<Self, Error> {
        let (secs, nanos) = next_time()?;
        let mut rng = rand::rng();
        Ok(Usid {
            secs,
            nanos,
            // Per-thread CSPRNG (ChaCha12, periodically reseeded from the OS).
            // Both halves are uniform, so the combined value is uniform over 0..62^digits
            rand_hi: rng.random_range(0..length.rand_high_space()),
            rand_lo: rng.random_range(0..length.rand_low_space()),
            length,
        })
    }

    /// Value of the random part
    fn rand(&self) -> u128 {
        self.rand_hi as u128 * self.length.rand_low_space() as u128 + self.rand_lo as u128
    }

    /// Length of this ID
    pub fn length(&self) -> Length {
        self.length
    }

    /// Formats the ID as a string
    pub fn format(&self, fmt: Format) -> String {
        let mut buf = [0u8; MAX_ID_LEN];
        let len = self.write_to(fmt, &mut buf);
        String::from(std::str::from_utf8(&buf[..len]).expect("ascii"))
    }

    /// Writes the ID into a stack buffer and returns its length, so formatting needs at most
    /// one heap allocation. The output is ASCII only (ALPHABET and '.'), so always valid UTF-8.
    fn write_to(&self, fmt: Format, buf: &mut [u8; MAX_ID_LEN]) -> usize {
        let base = match fmt.encoding {
            Encoding::Base62 => 62,
            Encoding::Decimal => 10,
        };
        let [sec_w, nano_w, rand_w] = fmt.widths(self.length);
        let mut pos = 0;

        write_digits_u64(&mut buf[pos..pos + sec_w], self.secs, base);
        pos += sec_w;
        if fmt.dot {
            buf[pos] = SEPARATOR as u8;
            pos += 1;
        }
        write_digits_u64(&mut buf[pos..pos + nano_w], self.nanos as u64, base);
        pos += nano_w;
        if fmt.dot {
            buf[pos] = SEPARATOR as u8;
            pos += 1;
        }
        let rand_buf = &mut buf[pos..pos + rand_w];
        match fmt.encoding {
            // In base62 the two halves written side by side form the whole random part (no u128 division)
            Encoding::Base62 => {
                let low_w = self.length.rand_low_digits() as usize;
                let (hi, lo) = rand_buf.split_at_mut(rand_w - low_w);
                write_digits_u64(hi, self.rand_hi, 62);
                write_digits_u64(lo, self.rand_lo, 62);
            }
            Encoding::Decimal => write_digits(rand_buf, self.rand(), 10),
        }
        pos + rand_w
    }

    /// Parses any of the 12 formats (3 lengths x 2 encodings x 2 separators). Returns `None` if invalid.
    ///
    /// The length and the presence of dots identify the format unambiguously
    /// (e.g. 26 characters with dots is a 24-length ID, without dots a 26-length ID).
    pub fn parse(s: &str) -> Option<Self> {
        let has_dot = s.contains(SEPARATOR);
        for length in Length::ALL {
            for fmt in Format::ALL {
                if fmt.dot == has_dot && fmt.id_len(length) == s.len() {
                    return parse_as(s, length, fmt);
                }
            }
        }
        None
    }
}

/// Order of `SPEC.md` section 1: `S`, `N`, `R`, then length.
///
/// The random part is stored as two halves whose split depends on the length, so the halves can
/// only be compared directly when both IDs have the same length.
impl Ord for Usid {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let time = (self.secs, self.nanos).cmp(&(other.secs, other.nanos));
        if self.length == other.length {
            time.then((self.rand_hi, self.rand_lo).cmp(&(other.rand_hi, other.rand_lo)))
        } else {
            time.then_with(|| self.rand().cmp(&other.rand()))
                .then(self.length.cmp(&other.length))
        }
    }
}

impl PartialOrd for Usid {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Default format (base62, no dots)
impl fmt::Display for Usid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut buf = [0u8; MAX_ID_LEN];
        let len = self.write_to(Format::default(), &mut buf);
        f.write_str(std::str::from_utf8(&buf[..len]).expect("ascii"))
    }
}

/// Parses any of the 12 formats (same as [`Usid::parse`]; [`ParseError`] if invalid)
///
/// ```
/// let id: usid::Usid = "00848758842.000000000.000000000000000".parse().unwrap();
/// assert_eq!(id.length(), usid::Length::L20);
/// assert!("not-an-id".parse::<usid::Usid>().is_err());
/// ```
impl std::str::FromStr for Usid {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Usid::parse(s).ok_or(ParseError)
    }
}

/// Generates one ID with the defaults (24 characters, base62, no dots)
///
/// ```
/// let id = usid::generate().unwrap();
/// assert_eq!(id.len(), 24);
/// ```
pub fn generate() -> Result<String, Error> {
    generate_with(Length::default(), Format::default())
}

/// Generates one ID with the given length and format
///
/// ```
/// use usid::{Encoding, Format, Length};
/// let id = usid::generate_with(Length::L26, Format { encoding: Encoding::Decimal, dot: true }).unwrap();
/// assert_eq!(id.len(), 48);
/// ```
pub fn generate_with(length: Length, fmt: Format) -> Result<String, Error> {
    Ok(Usid::new(length)?.format(fmt))
}

/// Whether the string is a valid USID in any of the 12 formats
pub fn is_valid(s: &str) -> bool {
    Usid::parse(s).is_some()
}

fn parse_as(s: &str, length: Length, fmt: Format) -> Option<Usid> {
    let widths = fmt.widths(length);
    let parts: Vec<&str> = if fmt.dot {
        s.split(SEPARATOR).collect()
    } else {
        let [a, b, _] = widths;
        vec![s.get(..a)?, s.get(a..a + b)?, s.get(a + b..)?]
    };
    if parts.len() != 3 {
        return None;
    }

    let mut values = [0u128; 3];
    for ((part, width), slot) in parts.iter().zip(widths).zip(values.iter_mut()) {
        if part.len() != width {
            return None;
        }
        *slot = match fmt.encoding {
            Encoding::Base62 => decode_base62(part)?,
            Encoding::Decimal => {
                if !part.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                part.parse().ok()?
            }
        };
    }

    let [secs, nanos, rand] = values;
    if secs >= MAX_SECS as u128 || nanos >= NANOS_PER_SEC || rand >= length.rand_space() {
        return None;
    }
    let low = length.rand_low_space() as u128;
    Some(Usid {
        secs: secs as u64,
        nanos: nanos as u32,
        rand_hi: (rand / low) as u64,
        rand_lo: (rand % low) as u64,
        length,
    })
}

/// Current time (nanoseconds since the Unix epoch), native implementation
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod clock {
    use std::time::{SystemTime, UNIX_EPOCH};

    /// OS clock (nanoseconds on Linux, microseconds on macOS, 100 ns on Windows)
    pub(crate) fn unix_nanos() -> Option<u128> {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_nanos())
    }
}

/// Current time (nanoseconds since the Unix epoch) for WebAssembly in browsers, Node.js, etc.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod clock {
    use js_sys::{Date, Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};

    /// `performance`, its `now` function and `timeOrigin`, looked up once
    struct Perf {
        obj: JsValue,
        now: Function,
        origin_ms: f64,
    }

    thread_local! {
        static PERF: Option<Perf> = find_perf();
    }

    fn find_perf() -> Option<Perf> {
        let obj = Reflect::get(&js_sys::global(), &JsValue::from_str("performance")).ok()?;
        if !obj.is_object() {
            return None;
        }
        let now = Reflect::get(&obj, &JsValue::from_str("now"))
            .ok()?
            .dyn_into::<Function>()
            .ok()?;
        let origin_ms = Reflect::get(&obj, &JsValue::from_str("timeOrigin"))
            .ok()?
            .as_f64()?;
        Some(Perf {
            obj,
            now,
            origin_ms,
        })
    }

    /// `performance.timeOrigin + performance.now()` (fractional milliseconds) in nanoseconds.
    /// Falls back to `Date.now()` (milliseconds) when unavailable
    pub(crate) fn unix_nanos() -> Option<u128> {
        let (origin_ms, elapsed_ms) = PERF
            .with(|p| match p {
                Some(p) => p
                    .now
                    .call0(&p.obj)
                    .ok()
                    .and_then(|v| v.as_f64())
                    .map(|e| (p.origin_ms, e)),
                None => None,
            })
            .unwrap_or_else(|| (Date::now(), 0.0));

        // Adding fractional milliseconds loses precision, so integer and fractional parts are converted separately
        let whole = origin_ms.trunc() + elapsed_ms.trunc();
        let frac = origin_ms.fract() + elapsed_ms.fract();
        if !(whole.is_finite() && frac.is_finite()) || whole < 0.0 {
            return None;
        }
        let nanos = whole as u128 * 1_000_000 + (frac * 1_000_000.0).round() as u128;
        Some(nanos)
    }
}

impl TimeState {
    const fn new() -> Self {
        TimeState {
            base: OnceLock::new(),
            last: AtomicU64::new(0),
        }
    }

    /// Next time from the clock reading `unix_nanos` (nanoseconds since the Unix epoch).
    /// Returns (seconds since 2000, sub-second nanoseconds).
    ///
    /// The issued time is validated before it is stored, so an error leaves the state unchanged
    /// and the time never wraps around.
    fn next(&self, unix_nanos: Option<u128>) -> Result<(u64, u32), Error> {
        let now = unix_nanos.ok_or(Error::ClockOutOfRange)?;
        let epoch = EPOCH_2000_SECS as u128 * NANOS_PER_SEC;
        let now = now.checked_sub(epoch).ok_or(Error::ClockOutOfRange)?;

        let base = match self.base.get() {
            Some(base) => base,
            None => {
                // Validate the first issued time (the reading + 1 ns, as `last` starts at 0)
                // before the reference point is fixed, so an out-of-range first reading leaves
                // the generator uninitialized and a later valid reading still works. If another
                // thread initializes first, its reference point (also validated) is used.
                let candidate = Base::new(now);
                split(&candidate, 1)?;
                self.base.get_or_init(|| candidate)
            }
        };
        // If the clock went back before the reference point, use 0; the loop below then issues last + 1 ns
        let offset: u64 = now
            .saturating_sub(base.nanos)
            .try_into()
            .map_err(|_| Error::ClockOutOfRange)?; // only after ~584 years of uptime

        // Issue last + 1 ns when the clock repeats, goes back, or has only microsecond precision (macOS).
        // If another thread updated the value first, retry with its value (lock-free, never blocks)
        let mut last = self.last.load(Ordering::Relaxed);
        loop {
            let next = if offset > last {
                offset
            } else {
                last.checked_add(1).ok_or(Error::ClockOutOfRange)?
            };
            let time = split(base, next)?;
            match self
                .last
                .compare_exchange_weak(last, next, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return Ok(time),
                Err(current) => last = current,
            }
        }
    }
}

/// `base + offset` as (seconds, sub-second nanoseconds), staying in u64.
/// Fails if the seconds would reach the limit of the format (62^6, year 3799)
fn split(base: &Base, offset: u64) -> Result<(u64, u32), Error> {
    let n = NANOS_PER_SEC as u64;
    let sum = base.sub.checked_add(offset).ok_or(Error::ClockOutOfRange)?;
    let secs = base
        .secs
        .checked_add(sum / n)
        .filter(|&s| s < MAX_SECS)
        .ok_or(Error::ClockOutOfRange)?;
    Ok((secs, (sum % n) as u32))
}

/// Next time of this library instance's generator: strictly increasing in the order the times
/// are assigned. Returns (seconds since 2000, sub-second nanoseconds)
fn next_time() -> Result<(u64, u32), Error> {
    STATE.next(clock::unix_nanos())
}

/// Writes `n` as `buf.len()` zero-padded digits in base `base` (characters from ALPHABET)
///
/// u128 division is slow, so values beyond u64 are split once and the halves are written as u64
fn write_digits(buf: &mut [u8], n: u128, base: u64) {
    if let Ok(small) = u64::try_from(n) {
        write_digits_u64(buf, small, base);
    } else {
        let low_width = buf.len() / 2;
        let divisor = (base as u128).pow(low_width as u32);
        let split = buf.len() - low_width;
        // Both halves fit in u64 (each has half the digits, at most about base^13)
        write_digits_u64(&mut buf[..split], (n / divisor) as u64, base);
        write_digits_u64(&mut buf[split..], (n % divisor) as u64, base);
    }
}

/// Every two-digit base62 string, indexed by its value (0..3844)
static PAIRS: [[u8; 2]; 3844] = {
    let mut t = [[0u8; 2]; 3844];
    let mut i = 0;
    while i < 3844 {
        t[i] = [ALPHABET[i / 62], ALPHABET[i % 62]];
        i += 1;
    }
    t
};

fn write_digits_u64(buf: &mut [u8], mut n: u64, base: u64) {
    // base62: two digits per division, using the PAIRS table
    if base == 62 {
        let mut i = buf.len();
        while i >= 2 {
            i -= 2;
            buf[i..i + 2].copy_from_slice(&PAIRS[(n % 3844) as usize]);
            n /= 3844;
        }
        if i == 1 {
            buf[0] = ALPHABET[(n % 62) as usize];
            n /= 62;
        }
        debug_assert_eq!(n, 0, "value does not fit in {} digits", buf.len());
        return;
    }
    for slot in buf.iter_mut().rev() {
        *slot = ALPHABET[(n % base) as usize];
        n /= base;
    }
    debug_assert_eq!(n, 0, "value does not fit in {} digits", buf.len());
}

fn decode_base62(s: &str) -> Option<u128> {
    s.bytes().try_fold(0u128, |acc, b| {
        let d = ALPHABET.iter().position(|&c| c == b)? as u128;
        acc.checked_mul(62)?.checked_add(d)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn lengths_table() {
        let table: Vec<Vec<usize>> = Length::ALL
            .iter()
            .map(|&l| Format::ALL.iter().map(|f| f.id_len(l)).collect())
            .collect();
        assert_eq!(
            table,
            vec![
                vec![20, 22, 35, 37],
                vec![24, 26, 42, 44],
                vec![26, 28, 46, 48]
            ]
        );
        for l in Length::ALL {
            let id = Usid::new(l).unwrap();
            for f in Format::ALL {
                assert_eq!(id.format(f).len(), f.id_len(l), "{l:?} {f:?}");
            }
        }
    }

    #[test]
    fn clock_follows_system_time() {
        // Even with the reference-point scheme, ID time matches the system clock and strictly increases
        let mut prev = 0u128;
        for _ in 0..100_000 {
            let (sec, nano) = next_time().unwrap();
            let t = sec as u128 * NANOS_PER_SEC + nano as u128;
            assert!(t > prev);
            prev = t;
        }
        let sys = clock::unix_nanos().unwrap() - EPOCH_2000_SECS as u128 * NANOS_PER_SEC;
        let diff = sys.abs_diff(prev);
        assert!(diff < NANOS_PER_SEC, "diff {diff}ns");
    }

    #[test]
    fn far_future_seconds_fit() {
        // An ID in year 3799 (just below the seconds limit) can be written and read in all formats
        let id = Usid {
            secs: MAX_SECS - 1,
            nanos: 0,
            rand_hi: 0,
            rand_lo: 0,
            length: Length::L24,
        };
        for f in Format::ALL {
            assert_eq!(Usid::parse(&id.format(f)), Some(id));
        }
    }

    #[test]
    fn case_sensitive() {
        // base62 is case-sensitive (store it with a case-sensitive collation in databases)
        let id = Usid::new(Length::L24).unwrap().to_string();
        let pos = id
            .bytes()
            .rposition(|b| b.is_ascii_alphabetic())
            .expect("contains a letter");
        let mut flipped = id.clone().into_bytes();
        flipped[pos] ^= 0x20; // swap upper/lower case
        let flipped = String::from_utf8(flipped).unwrap();
        assert_ne!(id, flipped);
        assert!(id.eq_ignore_ascii_case(&flipped));
        let (a, b) = (Usid::parse(&id).unwrap(), Usid::parse(&flipped).unwrap());
        assert_ne!(a, b, "IDs differing only in case are different values");
        // The decimal format is not affected by case
        let n = a.format(Format {
            encoding: Encoding::Decimal,
            dot: false,
        });
        assert!(n.bytes().all(|c| c.is_ascii_digit()));
        assert_ne!(
            n,
            b.format(Format {
                encoding: Encoding::Decimal,
                dot: false
            })
        );
    }

    #[test]
    fn default_is_24() {
        assert_eq!(generate().unwrap().len(), 24);
    }

    #[test]
    fn zero_padding() {
        let id = Usid {
            secs: 1,
            nanos: 5,
            rand_hi: 0,
            rand_lo: 0,
            length: Length::L20,
        };
        assert_eq!(id.to_string(), "00000100000500000000");
        assert_eq!(
            id.format(Format {
                encoding: Encoding::Decimal,
                dot: true
            }),
            "00000000001.000000005.000000000000000"
        );
        let max = Usid {
            secs: 0,
            nanos: 999_999_999,
            rand_hi: 0,
            rand_lo: 0,
            length: Length::L24,
        };
        assert_eq!(&max.to_string()[6..12], "15ftgF");
    }

    #[test]
    fn roundtrip_all_formats() {
        for l in Length::ALL {
            for _ in 0..5_000 {
                let id = Usid::new(l).unwrap();
                for f in Format::ALL {
                    assert_eq!(Usid::parse(&id.format(f)), Some(id), "{l:?} {f:?}");
                }
            }
        }
    }

    #[test]
    fn length_26_is_not_ambiguous() {
        // 26 characters: with dots it is a 24-length ID, without dots a 26-length ID
        let dotted24 = Usid::new(Length::L24).unwrap().format(Format {
            encoding: Encoding::Base62,
            dot: true,
        });
        let plain26 = Usid::new(Length::L26).unwrap().to_string();
        assert_eq!(dotted24.len(), 26);
        assert_eq!(plain26.len(), 26);
        assert_eq!(Usid::parse(&dotted24).unwrap().length(), Length::L24);
        assert_eq!(Usid::parse(&plain26).unwrap().length(), Length::L26);
    }

    #[test]
    fn max_random_values() {
        for l in Length::ALL {
            let id = Usid {
                secs: MAX_SECS - 1,
                nanos: 999_999_999,
                rand_hi: l.rand_high_space() - 1,
                rand_lo: l.rand_low_space() - 1,
                length: l,
            };
            assert_eq!(id.rand(), l.rand_space() - 1);
            for f in Format::ALL {
                let s = id.format(f);
                assert_eq!(s.len(), f.id_len(l));
                assert_eq!(Usid::parse(&s), Some(id));
            }
        }
    }

    #[test]
    fn rejects_invalid() {
        for s in [
            "",
            "abc",
            "0vRPR3.0wri2u4iTyYXBo",                 // one dot
            "0vRPR30wri2u4iTyYX-o",                  // invalid character
            "0vRPR3zzzzzz00000000",                  // nanoseconds >= 10^9
            "00848758842.000000000.999999999999999", // random >= 62^8 for length 20
            "0vRPR3.0wri2u.4iTyYXBo.",               // three dots
        ] {
            assert!(!is_valid(s), "{s}");
        }
        assert!(is_valid("00848758842.999999999.000000000000000"));
    }

    #[test]
    fn sorted_in_generation_order() {
        for l in Length::ALL {
            let ids: Vec<Usid> = (0..50_000).map(|_| Usid::new(l).unwrap()).collect();
            for f in Format::ALL {
                let strs: Vec<String> = ids.iter().map(|i| i.format(f)).collect();
                let mut sorted = strs.clone();
                sorted.sort();
                assert_eq!(strs, sorted, "{l:?} {f:?}");
            }
        }
    }

    #[test]
    fn mixed_lengths_sort_by_time() {
        // Mixed lengths still sort by time
        let ids: Vec<String> = (0..30_000)
            .map(|i| Usid::new(Length::ALL[i % 3]).unwrap().to_string())
            .collect();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted);
    }

    #[test]
    fn no_duplicates_across_threads() {
        for l in Length::ALL {
            let handles: Vec<_> = (0..8)
                .map(|_| {
                    std::thread::spawn(move || {
                        (0..100_000)
                            .map(|_| Usid::new(l).unwrap())
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            let mut set = HashSet::new();
            for h in handles {
                for id in h.join().unwrap() {
                    assert!(set.insert(id.to_string()), "duplicate id");
                }
            }
            assert_eq!(set.len(), 800_000);
        }
    }

    #[test]
    fn random_part_is_spread() {
        for l in Length::ALL {
            let rands: HashSet<u128> = (0..10_000).map(|_| Usid::new(l).unwrap().rand()).collect();
            assert_eq!(rands.len(), 10_000);
            // The high digits are used too (values above half of the range appear)
            assert!(rands.iter().any(|&r| r > l.rand_space() / 2));
        }
    }

    #[test]
    fn spec_test_vectors() {
        // Test vectors from SPEC.md section 7: [base62, base62 + dots, decimal + dots]
        let vectors = [
            [
                "00000100000500000000",
                "000001.000005.00000000",
                "00000000001.000000005.000000000000000",
            ],
            [
                "0vRIwk08M0kX00000000000g",
                "0vRIwk.08M0kX.00000000000g",
                "00848758842.123456789.0000000000000000000042",
            ],
            [
                "0vRIwk08M0kXzic5oPqPFOaKB6",
                "0vRIwk.08M0kX.zic5oPqPFOaKB6",
                "00848758842.123456789.12345678901234567890123456",
            ],
        ];
        let dotted = Format {
            encoding: Encoding::Base62,
            dot: true,
        };
        let dec_dotted = Format {
            encoding: Encoding::Decimal,
            dot: true,
        };
        for [b62, b62_dot, dec_dot] in vectors {
            let id: Usid = dec_dot.parse().unwrap();
            assert_eq!(id.to_string(), b62);
            assert_eq!(id.format(dotted), b62_dot);
            assert_eq!(id.format(dec_dotted), dec_dot);
            assert_eq!(b62.parse::<Usid>().unwrap(), id);
        }
        let id: Usid = vectors[1][0].parse().unwrap();
        assert_eq!(
            (id.secs, id.nanos, id.rand(), id.length()),
            (848_758_842, 123_456_789, 42, Length::L24)
        );
    }

    fn usid(secs: u64, nanos: u32, rand: u128, length: Length) -> Usid {
        let low = length.rand_low_space() as u128;
        Usid {
            secs,
            nanos,
            rand_hi: (rand / low) as u64,
            rand_lo: (rand % low) as u64,
            length,
        }
    }

    #[test]
    fn mixed_length_order_follows_random_value() {
        // Mixed lengths: 62^4 (length 20) < 62^6 - 1 (length 24); the halves are split differently
        let a = usid(1, 2, 62u128.pow(4), Length::L20);
        let b = usid(1, 2, 62u128.pow(6) - 1, Length::L24);
        assert!(a < b);
        // Same S, N, R: ordered by length
        let r = 12_345;
        let ids = Length::ALL.map(|l| usid(1, 2, r, l));
        assert!(ids[0] < ids[1] && ids[1] < ids[2]);
        // Time still comes first
        assert!(usid(1, 3, 0, Length::L20) > usid(1, 2, 62u128.pow(14) - 1, Length::L26));
    }

    #[test]
    fn ord_matches_spec_order() {
        // Compare with (S, N, R, L) for random values of mixed lengths
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let ids: Vec<Usid> = (0..20_000)
            .map(|_| {
                let l = Length::ALL[(next() % 3) as usize];
                let r = ((next() as u128) << 64 | next() as u128) % l.rand_space();
                usid(next() % 3, (next() % 3) as u32, r, l)
            })
            .collect();
        for w in ids.windows(2) {
            let key = |u: &Usid| (u.secs, u.nanos, u.rand(), u.length);
            assert_eq!(w[0].cmp(&w[1]), key(&w[0]).cmp(&key(&w[1])));
            assert_eq!(w[0].cmp(&w[1]) == std::cmp::Ordering::Equal, w[0] == w[1]);
        }
    }

    /// Unix nanoseconds of `secs` seconds + `nanos` after 2000-01-01
    fn unix(secs: u64, nanos: u32) -> Option<u128> {
        Some((EPOCH_2000_SECS + secs) as u128 * NANOS_PER_SEC + nanos as u128)
    }

    fn state(base_nanos: u128, last: u64) -> TimeState {
        let s = TimeState::new();
        assert!(s.base.set(Base::new(base_nanos)).is_ok());
        s.last.store(last, Ordering::Relaxed);
        s
    }

    #[test]
    fn fixed_clock_advances_by_1ns() {
        let s = TimeState::new();
        let t: Vec<_> = (0..5)
            .map(|_| s.next(unix(100, 999_999_998)).unwrap())
            .collect();
        assert_eq!(
            t,
            [(100, 999_999_999), (101, 0), (101, 1), (101, 2), (101, 3)]
        );
    }

    #[test]
    fn clock_going_back_never_goes_back() {
        let s = TimeState::new();
        assert_eq!(s.next(unix(100, 500)).unwrap(), (100, 501));
        assert_eq!(s.next(unix(100, 1_000)).unwrap(), (100, 1_000));
        // Clock goes back, even before the reference point
        assert_eq!(s.next(unix(100, 200)).unwrap(), (100, 1_001));
        assert_eq!(s.next(unix(99, 0)).unwrap(), (100, 1_002));
        // Clock catches up
        assert_eq!(s.next(unix(100, 5_000)).unwrap(), (100, 5_000));
    }

    #[test]
    fn rejects_clock_out_of_range() {
        let s = TimeState::new();
        assert_eq!(s.next(None), Err(Error::ClockOutOfRange));
        let before_2000 = Some(EPOCH_2000_SECS as u128 * NANOS_PER_SEC - 1);
        assert_eq!(s.next(before_2000), Err(Error::ClockOutOfRange));
        assert_eq!(
            TimeState::new().next(unix(MAX_SECS, 0)),
            Err(Error::ClockOutOfRange)
        );
        // A new generator issues its first time 1 ns after the clock reading
        assert_eq!(
            TimeState::new().next(unix(MAX_SECS - 1, 999_999_998)),
            Ok((MAX_SECS - 1, 999_999_999))
        );
        assert_eq!(
            TimeState::new().next(unix(MAX_SECS - 1, 999_999_999)),
            Err(Error::ClockOutOfRange)
        );
    }

    #[test]
    fn recovers_after_out_of_range_first_reading() {
        for bad in [
            unix(MAX_SECS, 0),
            unix(MAX_SECS - 1, 999_999_999), // valid reading, but + 1 ns reaches the limit
            Some(EPOCH_2000_SECS as u128 * NANOS_PER_SEC - 1),
            None,
        ] {
            let s = TimeState::new();
            assert_eq!(s.next(bad), Err(Error::ClockOutOfRange));
            assert!(s.base.get().is_none(), "not initialized by a failed call");
            assert_eq!(s.last.load(Ordering::Relaxed), 0);
            assert_eq!(s.next(unix(100, 0)), Ok((100, 1)));
            assert_eq!(s.next(unix(100, 0)), Ok((100, 2)));
        }
    }

    #[test]
    fn counter_limit_fails_without_wrapping() {
        let base = unix(1, 0).unwrap() - EPOCH_2000_SECS as u128 * NANOS_PER_SEC;
        let s = state(base, u64::MAX);
        for _ in 0..2 {
            assert_eq!(s.next(unix(1, 0)), Err(Error::ClockOutOfRange));
        }
        assert_eq!(s.last.load(Ordering::Relaxed), u64::MAX, "state unchanged");
    }

    #[test]
    fn seconds_limit_after_adjustment_leaves_state_unchanged() {
        // The clock is just below the limit, but last + 1 ns would reach year 3799
        let base =
            unix(MAX_SECS - 1, 999_999_998).unwrap() - EPOCH_2000_SECS as u128 * NANOS_PER_SEC;
        let s = state(base, 0);
        assert_eq!(
            s.next(unix(MAX_SECS - 1, 999_999_998)),
            Ok((MAX_SECS - 1, 999_999_999))
        );
        assert_eq!(
            s.next(unix(MAX_SECS - 1, 999_999_998)),
            Err(Error::ClockOutOfRange)
        );
        assert_eq!(s.last.load(Ordering::Relaxed), 1, "state unchanged");
    }

    #[test]
    fn base62_table_matches_digit_by_digit() {
        let mut values = vec![0u64, 1, 61, 62, 3843, 3844, MAX_SECS - 1, 62u64.pow(7) - 1];
        values.extend((0..20_000u64).map(|i| i.wrapping_mul(0x9E37_79B9_7F4A_7C15) % 62u64.pow(7)));
        for n in values {
            for width in 1..=7usize {
                if n >= 62u64.pow(width as u32) {
                    continue;
                }
                let mut fast = vec![0u8; width];
                write_digits_u64(&mut fast, n, 62);
                let mut slow = vec![0u8; width];
                let mut m = n;
                for slot in slow.iter_mut().rev() {
                    *slot = ALPHABET[(m % 62) as usize];
                    m /= 62;
                }
                assert_eq!(fast, slow, "{n} in {width} digits");
            }
        }
    }
}
