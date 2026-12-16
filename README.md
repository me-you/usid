# USID — Unique Sorted ID

English | [日本語](README.ja.md)

Short, time-sortable, URL-safe unique IDs that never go backward — even when the system clock does.
A shorter alternative to UUID and ULID.

```text
0vRafx0q5naxtmrcqpOZjsHr    24 characters, base62, sorts by creation time
```

| Directory | Contents | Published as |
|-----------|----------|--------------|
| [`usid`](usid) | Rust library and CLI (reference implementation) | [crates.io `usid`](https://crates.io/crates/usid) |
| [`usid-wasm`](usid-wasm) | WebAssembly build for browsers, Node.js and Cloudflare Workers | [npm `usid-wasm`](https://www.npmjs.com/package/usid-wasm) |
| [`bench`](bench) | Speed comparison used in the README (compared versions pinned) | not published |

Start with [`usid/README.md`](usid/README.md).

## Documentation

- [Format specification (SPEC.md)](usid/SPEC.md)
- [Storing USIDs in PostgreSQL and MySQL, with ORM migrations (DATABASE.md)](usid/DATABASE.md)
- Rust API: [docs.rs/usid](https://docs.rs/usid)
- JavaScript API: [usid-wasm/README.md](usid-wasm/README.md)
- [Changelog](usid/CHANGELOG.md)

## Build and test

```sh
cd usid && cargo test --release && cargo build --release
cd ../usid-wasm && ./build.sh && node test/node-test.mjs && node test/frozen-clock-test.cjs
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
