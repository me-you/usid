//! # usid-wasm — WebAssembly build of USID (Unique Sorted ID)
//!
//! Exposes the `usid` crate to JavaScript in browsers, Web Workers, Node.js and Cloudflare
//! Workers. IDs are identical to the Rust and command-line versions.
//!
//! ```js
//! import { generate, generateMany, Generator, convert, isValid, lengthOf } from "usid-wasm";
//!
//! generate();                               // "0vRafx0q5naxtmrcqpOZjsHr" (24 chars)
//! generate({ long: true, dot: true });      // 26-char ID with dots (28 chars)
//! generateMany(1000, { short: true });      // 1000 IDs of 20 chars
//! const gen = new Generator({ number: true });
//! gen.next();
//! convert(id, { number: true, dot: true }); // change the format (length is detected)
//! isValid(id);                              // true / false
//! lengthOf(id);                             // 20 / 24 / 26, or undefined
//! ```
//!
//! See README.md for options, Cloudflare Workers and database notes.

use js_sys::{Array, Reflect};
use usid::{Encoding, Format, Length, Usid};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TS_TYPES: &'static str = r#"
/** Options for generating IDs */
export interface GenerateOptions {
  /** Length (default 24). "short" = 20, "long" = 26 */
  length?: 20 | 24 | 26 | "short" | "long";
  /** true = 20 characters (same as length: 20) */
  short?: boolean;
  /** true = 26 characters (same as length: 26) */
  long?: boolean;
  /** true = digits only (default: base62) */
  number?: boolean;
  /** true = dot separators (seconds.nanoseconds.random) */
  dot?: boolean;
}

/** Options for converting IDs (the length is taken from the ID) */
export interface FormatOptions {
  /** true = digits only (default: base62) */
  number?: boolean;
  /** true = dot separators */
  dot?: boolean;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// Options for generating IDs (TypeScript type: GenerateOptions above)
    #[wasm_bindgen(typescript_type = "GenerateOptions")]
    pub type GenerateOptions;

    /// Options for converting IDs (TypeScript type: FormatOptions above)
    #[wasm_bindgen(typescript_type = "FormatOptions")]
    pub type FormatOptions;
}

/// Generates one ID
#[wasm_bindgen]
pub fn generate(options: Option<GenerateOptions>) -> Result<String, JsError> {
    let (length, fmt) = read_generate_options(options.as_ref().map(|o| o.as_ref()))?;
    Ok(Usid::new(length).map_err(to_js_error)?.format(fmt))
}

/// Most IDs one `generateMany` / `Generator.many` call returns. Larger counts are rejected with an
/// error; generate in chunks instead. At most about 49 MB of text plus the JS array
const MAX_MANY: usize = 1_000_000;

/// Generates many IDs at once (faster than one call per ID: fewer JS/WASM round trips).
/// `count` must be an integer from 0 to 1,000,000
#[wasm_bindgen(js_name = generateMany, unchecked_return_type = "string[]")]
pub fn generate_many(
    #[wasm_bindgen(unchecked_param_type = "number")] count: JsValue,
    options: Option<GenerateOptions>,
) -> Result<Array, JsError> {
    let count = read_count(&count)?;
    let (length, fmt) = read_generate_options(options.as_ref().map(|o| o.as_ref()))?;
    many(length, fmt, count)
}

/// Generator that reads its options once; faster for repeated calls with the same options
///
/// ```js
/// const gen = new Generator({ long: true, dot: true });
/// gen.next();      // one ID
/// gen.many(1000);  // array of 1000 IDs
/// ```
#[wasm_bindgen]
pub struct Generator {
    length: Length,
    fmt: Format,
}

#[wasm_bindgen]
impl Generator {
    #[wasm_bindgen(constructor)]
    pub fn new(options: Option<GenerateOptions>) -> Result<Generator, JsError> {
        let (length, fmt) = read_generate_options(options.as_ref().map(|o| o.as_ref()))?;
        Ok(Generator { length, fmt })
    }

    /// Generates one ID
    pub fn next(&self) -> Result<String, JsError> {
        Ok(Usid::new(self.length)
            .map_err(to_js_error)?
            .format(self.fmt))
    }

    /// Generates many IDs. `count` must be an integer from 0 to 1,000,000
    #[wasm_bindgen(unchecked_return_type = "string[]")]
    pub fn many(
        &self,
        #[wasm_bindgen(unchecked_param_type = "number")] count: JsValue,
    ) -> Result<Array, JsError> {
        many(self.length, self.fmt, read_count(&count)?)
    }

    /// Length of the IDs this generator makes (20 / 24 / 26)
    #[wasm_bindgen(getter)]
    pub fn length(&self) -> u8 {
        self.length.chars() as u8
    }
}

/// Validates the count passed from JavaScript. It is taken as a `JsValue`, so values that are not
/// numbers (`"3"`, `null`, `true`, ...) are rejected instead of being converted, and negative,
/// fractional, NaN and huge numbers are rejected instead of being wrapped into a u32
fn read_count(count: &JsValue) -> Result<usize, JsError> {
    match count.as_f64() {
        Some(n) if n >= 0.0 && n.fract() == 0.0 && n <= MAX_MANY as f64 => Ok(n as usize),
        _ => Err(JsError::new(&format!(
            "count must be an integer from 0 to {MAX_MANY}: {}. Generate larger amounts in chunks",
            describe(count)
        ))),
    }
}

/// Short description of a JS value for error messages
fn describe(v: &JsValue) -> String {
    match v.as_f64() {
        Some(n) => n.to_string(),
        None if v.is_null() => "null".into(),
        None => match v.as_string() {
            Some(s) => format!("{s:?} (a string)"),
            None => format!(
                "a value of type {}",
                v.js_typeof().as_string().unwrap_or_default()
            ),
        },
    }
}

/// Builds one newline-joined string and splits it once in JS (two round trips in total)
fn many(length: Length, fmt: Format, count: usize) -> Result<Array, JsError> {
    if count == 0 {
        return Ok(Array::new());
    }
    let bytes = (fmt.id_len(length) + 1)
        .checked_mul(count)
        .ok_or_else(|| JsError::new("too many IDs requested"))?;
    let mut text = String::new();
    text.try_reserve_exact(bytes)
        .map_err(|_| JsError::new(&format!("not enough memory for {count} IDs")))?;
    for i in 0..count {
        if i > 0 {
            text.push('\n');
        }
        text.push_str(&Usid::new(length).map_err(to_js_error)?.format(fmt));
    }
    Ok(js_sys::JsString::from(text).split("\n"))
}

/// Converts an existing ID to another format (digits / dots). The length is detected from the ID
#[wasm_bindgen]
pub fn convert(id: &str, options: Option<FormatOptions>) -> Result<String, JsError> {
    let fmt = read_format_options(options.as_ref().map(|o| o.as_ref()))?;
    let parsed = Usid::parse(id).ok_or_else(|| JsError::new(&format!("not a valid USID: {id}")))?;
    Ok(parsed.format(fmt))
}

/// Whether the string is a valid USID (any of the 12 formats)
#[wasm_bindgen(js_name = isValid)]
pub fn is_valid(id: &str) -> bool {
    usid::is_valid(id)
}

/// Length of the ID (20 / 24 / 26), or undefined if invalid
#[wasm_bindgen(js_name = lengthOf)]
pub fn length_of(id: &str) -> Option<u8> {
    Usid::parse(id).map(|t| t.length().chars() as u8)
}

fn read_generate_options(options: Option<&JsValue>) -> Result<(Length, Format), JsError> {
    let fmt = read_format_options(options)?;
    let Some(options) = options else {
        return Ok((Length::default(), fmt));
    };

    let mut length = Length::default();
    if read_bool(options, "short")? == Some(true) {
        length = Length::L20;
    }
    if read_bool(options, "long")? == Some(true) {
        length = Length::L26;
    }

    let value = get(options, "length")?;
    if !value.is_undefined() && !value.is_null() {
        length = if let Some(n) = value.as_f64() {
            Length::from_chars(n as usize)
                .filter(|_| n.fract() == 0.0)
                .ok_or_else(|| {
                    JsError::new(&format!(
                        "length must be 20, 24, 26, \"short\" or \"long\": {n}"
                    ))
                })?
        } else if let Some(s) = value.as_string() {
            match s.as_str() {
                "short" => Length::L20,
                "long" => Length::L26,
                other => other
                    .parse::<usize>()
                    .ok()
                    .and_then(Length::from_chars)
                    .ok_or_else(|| {
                        JsError::new(&format!(
                            "length must be 20, 24, 26, \"short\" or \"long\": {s}"
                        ))
                    })?,
            }
        } else {
            return Err(JsError::new("length must be a number or a string"));
        };
    }
    Ok((length, fmt))
}

fn read_format_options(options: Option<&JsValue>) -> Result<Format, JsError> {
    let mut fmt = Format::default();
    let Some(options) = options else {
        return Ok(fmt);
    };
    if !options.is_object() {
        return Err(JsError::new(
            "options must be an object (e.g. { number: true })",
        ));
    }
    if read_bool(options, "number")? == Some(true) {
        fmt.encoding = Encoding::Decimal;
    }
    if let Some(dot) = read_bool(options, "dot")? {
        fmt.dot = dot;
    }
    Ok(fmt)
}

fn get(obj: &JsValue, key: &str) -> Result<JsValue, JsError> {
    Reflect::get(obj, &JsValue::from_str(key))
        .map_err(|_| JsError::new(&format!("cannot read option {key}")))
}

fn read_bool(obj: &JsValue, key: &str) -> Result<Option<bool>, JsError> {
    let v = get(obj, key)?;
    if v.is_undefined() || v.is_null() {
        Ok(None)
    } else {
        v.as_bool()
            .map(Some)
            .ok_or_else(|| JsError::new(&format!("{key} must be true or false")))
    }
}

fn to_js_error(e: usid::Error) -> JsError {
    match e {
        usid::Error::ClockOutOfRange => JsError::new(
            "the clock is unavailable or out of range (years 2000-3799). \
             On Cloudflare Workers the clock is 0 in global scope; generate IDs inside fetch or another handler",
        ),
        other => JsError::new(&other.to_string()),
    }
}
