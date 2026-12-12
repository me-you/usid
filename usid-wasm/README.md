# usid-wasm

English | [日本語](README.ja.md)

The WebAssembly build of [USID (Unique Sorted ID)](https://github.com/me-you/usid/tree/main/usid): short, time-sortable, URL-safe
unique IDs for browsers, Web Workers, Node.js and Cloudflare Workers. It shares its Rust code with
the [`usid`](https://crates.io/crates/usid) crate, so IDs are identical and interchangeable.

```text
0vRafx0q5naxtmrcqpOZjsHr    24 characters, base62, sorts by creation time
```

## Why USID?

**The system clock can stop, drift, or move backward. Your IDs shouldn't.**

Within one WASM instance, every USID is greater than the one before it, even when the clock
returns the same value, stalls (as on Cloudflare Workers) or goes back: each ID uses the current
time or, if that is not later, the last ID's time plus 1 ns. It is 24 characters by default
(ULID: 26, UUID: 36), sorts by creation time, and needs no central server or machine IDs.

The three lengths are called **USID-20**, **USID-24** (default) and **USID-26**. “USID” alone
means USID-24.

## Install

```sh
npm install usid-wasm
```

## Usage

### Node.js, Vite, webpack and other bundlers

```js
import { generate } from "usid-wasm";      // or: const { generate } = require("usid-wasm");

generate();   // "0vRafx0q5naxtmrcqpOZjsHr"
```

No initialization is needed. Node.js 19 or later.

### Browsers without a bundler, Web Workers

Use the `web` build and call `init()` once:

```html
<script type="module">
  import init, { generate } from "https://cdn.jsdelivr.net/npm/usid-wasm/web/usid_wasm.js";
  await init();
  console.log(generate());
</script>
```

With a bundler or import map you can write `import init, { generate } from "usid-wasm/web"`.

### Cloudflare Workers

```js
import { initSync, generate } from "usid-wasm/web";
import wasmModule from "usid-wasm/web/usid_wasm_bg.wasm";

initSync({ module: wasmModule });

export default {
  async fetch() {
    return new Response(generate());   // generate inside a handler, not in global scope
  },
};
```

The clock is 0 in global scope and only advances on I/O, and many isolates run at once, so use
the 24- or 26-character length. See [`example/cloudflare`](example/cloudflare).

## API

```js
generate();                               // 24 chars (default)
generate({ length: 20 });                 // also length: "short" or short: true
generate({ long: true, dot: true });      // 26-char ID with dots (28 chars)
generate({ number: true });               // digits only (42 chars)
generateMany(1000, { short: true });      // array of 1000 IDs

const gen = new Generator({ long: true, number: true });  // reads options once
gen.next();
gen.many(1000);
gen.length;                               // 26

convert(id, { number: true, dot: true }); // change the format (length is detected)
isValid(id);                              // true / false
lengthOf(id);                             // 20 / 24 / 26, or undefined
```

| Option   | Values                                    | Default |
|----------|-------------------------------------------|---------|
| `length` | `20` / `24` / `26` / `"short"` / `"long"` | `24`    |
| `short`  | `true` = `length: 20`                     |         |
| `long`   | `true` = `length: 26`                     |         |
| `number` | `true` = digits only                      | `false` |
| `dot`    | `true` = dot separators                   | `false` |

`length` wins over `short` / `long`. The count of `generateMany` and `Generator.many` must be an
integer from 0 to 1,000,000 (a JS number); negative, fractional, `NaN` or larger values, and values
that are not numbers (`"3"`, `null`, `true`, ...), throw an `Error`. The limit prevents integer
overflow; it does not guarantee that a call fits the memory or time limits of your runtime (one
million IDs of the longest format also need a JS string and array). The call is synchronous and
blocks its thread, so generate large amounts, or amounts on a UI thread, in chunks. Invalid options or IDs throw an `Error`
(`isValid` and `lengthOf` never throw). TypeScript definitions are included.

## Comparison

| | **USID-24** | UUID v4 | UUID v7 | ULID | KSUID | NanoID |
|---|---|---|---|---|---|---|
| Length (chars) | **24** (USID-20 / -26: 20 / 26) | 36 | 36 | 26 | 27 | 21 |
| Characters | `0-9A-Za-z` (or digits) | hex and `-` | hex and `-` | Crockford base32 | `0-9A-Za-z` | `A-Za-z0-9_-` |
| Sorts by creation time | yes | no | yes | yes | yes | no |
| Time resolution of the format | **1 ns** | – | 1 ms | 1 ms | 1 s | – |
| Actual clock resolution and accuracy | depends on runtime (browsers: 5 µs – 1 ms) | – | same | same | same | – |
| Strictly increasing within one generator | **always** (1 ns steps) | – | implementation-dependent | monotonic mode only | no | – |
| Random bits | 71.5 (47.6 / 83.4) | 122 | 74 | 80 | 128 | 126 |
| Case-sensitive | yes (digit format: no) | no | no | no | yes | yes |
| Usable until | 3799 | – | 10889 | 10889 | 2150 | – |

USID is not the fastest generator; it is the shortest **sortable** text ID here, and the only one that keeps
nanosecond order within one generator (WASM instance). UUID v4 and NanoID are faster or more random, but do not sort.

### Speed (Node.js)

Time per ID in Node.js 22 (best of 5 runs of 1,000,000 IDs), on a shared cloud VM
(Linux, Intel Xeon 2.1 GHz, 2 vCPUs). Your numbers will differ, but the ratios are a fair guide.

| Package | ns / ID |
|---------|--------:|
| nanoid 6.0 `nanoid()` | 53 |
| Node.js `crypto.randomUUID()` (UUID v4) | 135 |
| uuid 14.0 `v4()` | 170 |
| ulid 3.0 `monotonicFactory()()` | 338 |
| **usid-wasm 0.1** `generateMany(n)` | **352** |
| **usid-wasm 0.1** `Generator.next()` / `generate()` | **413 / 416** |
| uuid 14.0 `v7()` | 1,680 |
| ksuid 3.0 `KSUID.randomSync().string` | 9,900 |
| ulid 3.0 `ulid()` | 30,000 |

About 110–170 ns of each USID is spent reading the clock (`performance.now()`), which gives it
nanosecond ordering. Use `generateMany` or a `Generator` for bulk generation.

## Notes

- Within one WASM instance IDs never repeat. Across tabs, workers and devices the random part
  prevents collisions; their real generation order is not guaranteed, since clocks differ. Browsers coarsen the clock (5 µs – 1 ms), so prefer 24 or 26 characters.
- base62 IDs are **case-sensitive**. Sort them with plain `sort()` or `<`, not `localeCompare`,
  and store them in a database with a binary collation (see the [main README](https://github.com/me-you/usid/tree/main/usid#storing-usids-in-a-database)).
- **Time range** — USIDs can represent times up to the year 3799. If the issued time would pass that
  limit, generation throws an `Error`; it never wraps around or reuses a time.
- A USID reveals its creation time. Never rely on an ID being secret for access control.
- Format specification: [SPEC.md](https://github.com/me-you/usid/blob/main/usid/SPEC.md).

## Building from source

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
./build.sh                         # pkg/ = the npm package (web, node, bundler builds)
node test/node-test.mjs
node test/frozen-clock-test.cjs
```

Try the demo with `python3 -m http.server` and open `http://localhost:8000/example/`.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
