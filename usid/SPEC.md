# USID specification

Version 1 — the format used by `usid` 0.1.

This document defines the USID format precisely enough to write an independent implementation.
The key words MUST, SHOULD and MAY are used as in RFC 2119.

## 1. Value

A USID is a triple `(S, N, R)` together with a length `L`:

| Field | Meaning | Range |
|-------|---------|-------|
| `S` | Seconds since 2000-01-01T00:00:00Z (UTC, Unix seconds − 946,684,800) | `0 ≤ S < 62^6` (= 56,800,235,584, i.e. until 3799-12-05T03:13:03Z) |
| `N` | Nanoseconds within the second | `0 ≤ N < 10^9` |
| `R` | Random value | `0 ≤ R < 62^k` |
| `L` | Length: 20, 24 or 26 | `k = L − 12`, so `k` is 8, 12 or 14 |

| L | k | Random bits (`k · log2 62`) |
|---|---|-----------------------------|
| 20 | 8 | ≈ 47.6 |
| 24 | 12 | ≈ 71.5 (default) |
| 26 | 14 | ≈ 83.4 |

The three lengths are called **USID-20**, **USID-24** and **USID-26**. “USID” alone means
USID-24.

USIDs are ordered by `S`, then `N`, then `R` (compared as integers), then `L` (20 < 24 < 26).
Values of different lengths are different values, even if `S`, `N` and `R` are equal; the last
rule orders them.

## 2. Encodings

Each field is written as an unsigned integer, most significant digit first, left-padded with `0`
to a fixed width.

### 2.1 base62 (default)

Alphabet, in ASCII order (value 0 to 61):

```text
0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz
```

| Field | Width |
|-------|-------|
| `S` | 6 |
| `N` | 6 |
| `R` | `k` (8, 12 or 14) |

base62 USIDs are case-sensitive.

### 2.2 Decimal

Alphabet `0123456789`.

| Field | Width |
|-------|-------|
| `S` | 11 |
| `N` | 9 |
| `R` | number of decimal digits of `62^k − 1`: 15, 22 or 26 |

### 2.3 Separator

The three fields are either concatenated, or joined with `.` (U+002E): `S.N.R`.

## 3. String lengths

| L | base62 | base62 + dots | decimal | decimal + dots |
|---|-------:|--------------:|--------:|---------------:|
| 20 | 20 | 22 | 35 | 37 |
| 24 | 24 | 26 | 42 | 44 |
| 26 | 26 | 28 | 46 | 48 |

Among strings without dots all six lengths differ, and among strings with dots all six lengths
differ. The format, and therefore `L`, is determined by the string length and by whether the
string contains a dot.

## 4. Parsing

A parser MUST accept a string if and only if:

1. its length and dot presence match one of the 12 formats in section 3;
2. with dots, it has exactly two dots and each field has the width from section 2;
3. every character of each field belongs to the alphabet of the encoding;
4. `S < 62^6`, `N < 10^9` and `R < 62^k`.

Parsing MUST NOT change case or trim whitespace. Converting a parsed USID to any of the four
formats of the same length MUST give back the same value.

## 5. Ordering

Within one format, comparing two USID strings byte by byte gives the same order as comparing the
values (section 1). Because `S` and `N` have the same position and width for every length, strings of the
same encoding and separator but different lengths still sort by time.

Byte order is required. Case-insensitive or locale-aware comparisons (for example
`utf8mb4_0900_ai_ci` in MySQL, `en_US` in PostgreSQL, `localeCompare` in JavaScript) do not
preserve it.

## 6. Generation

A generator:

- MUST take `S` and `N` from a UTC wall clock.
- MUST make `(S, N)` strictly increasing for all IDs it issues, in the order it assigns their
  times: if the clock reading is not greater than the last issued time, it issues the last issued
  time plus 1 ns. With concurrent calls, the order in which the calls return MAY differ.
- MUST draw `R` uniformly from `[0, 62^k)` using a cryptographically secure random number
  generator.
- MUST fail rather than issue an ID if the clock is before 2000-01-01T00:00:00Z, or if the issued
  `S` would be `≥ 62^6`. This applies to the issued time after the +1 ns adjustment, which can be
  ahead of the clock. A generator MUST NOT wrap around or reuse an earlier time.

`(S, N)` has a resolution of 1 ns. The resolution and accuracy of the clock itself depend on the
platform. While the clock is behind the last issued time, the issued time runs ahead of the clock.

Separate generators (processes, threads with their own state, machines, browser tabs) rely on
`R` to avoid collisions. No real-time or causal order between them is defined, since their clocks
differ. The reference implementation keeps one generator per instance of the library (its static
state), normally one per process.

A generator whose state is copied, for example by `fork(2)`, becomes two generators that share
their last issued time and, unless reseeded, their random number generator state. An
implementation SHOULD document this. The copies MUST reseed their random number generator before
issuing IDs, and ordering between them is not defined.

## 7. Test vectors

| Value | base62 | base62 + dots | decimal + dots |
|-------|--------|---------------|----------------|
| `S=1, N=5, R=0, L=20` | `00000100000500000000` | `000001.000005.00000000` | `00000000001.000000005.000000000000000` |
| `S=848758842, N=123456789, R=42, L=24` | `0vRIwk08M0kX00000000000g` | `0vRIwk.08M0kX.00000000000g` | `00848758842.123456789.0000000000000000000042` |
| `S=848758842, N=123456789, R=12345678901234567890123456, L=26` | `0vRIwk08M0kXzic5oPqPFOaKB6` | `0vRIwk.08M0kX.zic5oPqPFOaKB6` | `00848758842.123456789.12345678901234567890123456` |

`N = 999,999,999` is `15ftgF` in base62. `S = 848758842` is 2026-11-23T14:20:42Z.

Strings that MUST be rejected:

| String | Reason |
|--------|--------|
| `0vRPR3.0wri2u4iTyYXBo` | one dot |
| `0vRPR30wri2u4iTyYX-o` | `-` is not in the alphabet |
| `0vRPR3zzzzzz00000000` | `N ≥ 10^9` |
| `00848758842.000000000.999999999999999` | `R ≥ 62^8` for `L = 20` |
| `0vRPR3.0wri2u.4iTyYXBo.` | three dots |
