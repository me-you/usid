# USID（Unique Sorted ID）

[English](README.md) | 日本語

UUID・ULID の代わりに使える、短くて時系列順に並ぶユニークID です。システムの時計が戻っても、ID は決して逆行しません。

```text
0vRafx0q5naxtmrcqpOZjsHr    24文字・base62・生成順に並ぶ
```

| ディレクトリ | 内容 | 公開先 |
|---|---|---|
| `usid` | Rust 版（本体・リファレンス実装）とコマンド `usid` | crates.io `usid` |
| `usid-wasm` | WASM 版（ブラウザ・Node.js・Cloudflare Workers） | npm `usid-wasm` |
| `bench` | README の速度比較の計測コード（比較対象の版を固定） | 公開しない |

使い方は各ディレクトリの README.ja.md を見てください。最初に読むなら `usid/README.ja.md` です。

## ビルドの順番

```sh
cd usid && cargo test --release && cargo build --release
cd ../usid-wasm && ./build.sh && node test/node-test.mjs && node test/frozen-clock-test.cjs
```

## ドキュメント

- 形式の仕様書：`usid/SPEC.md`
- データベースへの保存と ORM のマイグレーション例：`usid/DATABASE.md`（英語）
- Rust の API：[docs.rs/usid](https://docs.rs/usid)
- JavaScript の API：`usid-wasm/README.md`

## ライセンス

Apache License 2.0（[LICENSE-APACHE](LICENSE-APACHE)）と MIT License（[LICENSE-MIT](LICENSE-MIT)）のデュアルライセンスです。使う人がどちらか好きな方を選べます。
