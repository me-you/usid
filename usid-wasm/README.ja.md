# usid-wasm

[English](README.md) | 日本語

USID（Unique Sorted ID：時系列ソート可能なユニークID）の WebAssembly 版です。ブラウザ・Web Worker・Node.js・Cloudflare Workers から使えます。
中身はコマンド版（`../usid`）と同じライブラリで、ID の形式も同じです。どちらで作った ID も相互に変換できます。

## なぜ USID か

**システムの時計は、止まることも、ずれることも、戻ることもある。ID はそうであってはならない。**

同じ WASM インスタンスの中では、USID は必ず直前の ID より大きくなります。時計が同じ値を返したときも、
（Cloudflare Workers のように）止まったときも、戻ったときも同じです。各 ID の時刻には現在時刻を使い、
それが直前より後でなければ「直前の ID の時刻 + 1ns」を使います。既定は24文字（ULID は26文字、UUID は36文字）で、
生成順に並び、中央サーバーやマシン ID の割り当ても要りません。

## ID の構成と書式

```text
秒(2000年起点) + ナノ秒 + 乱数

名前                base62  base62+ドット  数字  数字+ドット  乱数
 USID-20 (short)     20       22          35      37       約47.6bit
 USID-24 (既定)      24       26          42      44       約71.5bit
 USID-26 (long)      26       28          46      48       約83.4bit
```

長さは3種類で、それぞれ USID-20・USID-24・USID-26 と呼びます。単に「USID」と書いた場合は USID-24 を指します。

## フォルダ構成

```text
usid-wasm/
├── README.md / README.ja.md
├── Cargo.toml          WASM 版のクレート（本体は ../usid を参照）
├── src/lib.rs          JavaScript に公開する関数
├── build.sh            ビルド（pkg/ を作る）
├── scripts/npm-package.mjs  pkg/ を1つの npm パッケージにまとめる（build.sh が呼ぶ）
├── pkg/                npm に公開するパッケージ（package.json）
│   ├── web/            ブラウザ用（"usid-wasm/web"、init() が必要）
│   ├── node/           Node.js 用（"usid-wasm" を Node.js で読んだとき）
│   └── bundler/        Vite・webpack など用（"usid-wasm" をバンドラーで読んだとき）
├── test/
│   ├── node-test.mjs          Node.js での動作確認
│   └── frozen-clock-test.cjs  時計が止まる環境（Cloudflare Workers 本番）の再現テスト
└── example/
    ├── index.html             ブラウザで試せるデモ
    └── cloudflare/            Cloudflare Workers の例（worker.js・wrangler.toml）
```

`pkg/` は `./build.sh` で作ります（Git には入れません）。

## インストール

```sh
npm install usid-wasm
```

## 使い方

### Node.js・Vite・webpack などのバンドラー

```js
import { generate } from "usid-wasm";      // または const { generate } = require("usid-wasm");

generate();   // "0vRafx0q5naxtmrcqpOZjsHr"
```

初期化は不要です。Node.js は 19 以上。

### バンドラーを使わないブラウザ・Web Worker

`web` 版を使い、最初に1回 `init()` を呼びます。

```html
<script type="module">
  import init, { generate } from "https://cdn.jsdelivr.net/npm/usid-wasm/web/usid_wasm.js";
  await init();
  console.log(generate());
</script>
```

バンドラーや import map があれば `import init, { generate } from "usid-wasm/web"` と書けます。

### 関数

```js
generate();                               // 24文字（既定）
generate({ length: 20 });                 // 20文字。length: "short" / short: true でも同じ
generate({ long: true, dot: true });      // 26文字版をドット区切りで（28文字）
generate({ number: true });               // 数字版（42文字）
generateMany(1000, { short: true });      // 20文字版を1000個（配列）

// 同じ設定で何度も生成するなら Generator が速い（オプションの読み込みが1回で済む）
const gen = new Generator({ long: true, number: true });
gen.next();                               // 1個
gen.many(1000);                           // 1000個（配列）
gen.length;                               // 26

convert(id, { number: true, dot: true }); // 既存の ID を別の書式に（長さは自動判別）
isValid(id);                              // true / false
lengthOf(id);                             // 20 / 24 / 26（不正なら undefined）
```

### オプション

| 名前     | 値                                        | 既定    |
|----------|-------------------------------------------|---------|
| `length` | `20` / `24` / `26` / `"short"` / `"long"` | `24`    |
| `short`  | `true` で `length: 20` と同じ              |         |
| `long`   | `true` で `length: 26` と同じ              |         |
| `number` | `true` で数字版                            | `false` |
| `dot`    | `true` でドット区切り                      | `false` |

- `length` と `short` / `long` を両方指定した場合は `length` が優先されます。
- `generateMany` と `Generator.many` の個数は 0〜1,000,000 の整数（JS の number 型）です。負の数・小数・`NaN`・上限を超える値、
  number 以外（`"3"`・`null`・`true` など）は `Error` になります。
- この上限は整数のあふれを防ぐためのもので、実行環境のメモリや実行時間の上限内に収まることまでは保証しません
  （最大長の書式で100万個なら、Rust 側の文字列に加えて JS の文字列と配列も必要です）。処理は同期的でその間スレッドを
  占有するので、大量に必要なときや UI を止めたくないときは、分けて呼んでください。
- 不正なオプションや不正な ID を渡すと `Error` を投げます（`isValid` / `lengthOf` は投げません）。
- TypeScript の型定義（`.d.ts`）付きです。

## Web Worker

ブラウザと同じく `web` 版を使います。

```js
// worker.js（new Worker("./worker.js", { type: "module" }) で起動）
import init, { generateMany } from "usid-wasm/web";
await init();
postMessage(generateMany(1000));
```

Worker ごとに別の WASM インスタンスになります。同じ Worker の中では重複せず、
別の Worker どうしは乱数部分で衝突を防ぎます（3つの Worker で各5万個、計15万個を同時に生成して重複なしを確認済み）。

## Cloudflare Workers

`web` 版を使い、WASM は import した `WebAssembly.Module` を `initSync` に渡します。

```js
import { initSync, generate } from "usid-wasm/web";
import wasmModule from "usid-wasm/web/usid_wasm_bg.wasm";

initSync({ module: wasmModule });

export default {
  async fetch(request) {
    return new Response(generate());   // ← 生成は fetch の中で
  },
};
```

完全な例は `example/cloudflare/`（`npx wrangler dev` で起動）。

| 注意点 | 内容 |
|--------|------|
| バンドラー版は使えない | Cloudflare の WASM の読み込み方と合わず、起動時にエラーになる。`usid-wasm/web` を使う |
| グローバルスコープでは生成できない | fetch などの外では時計が 0 になるため、エラーを投げる（間違った ID は作らない） |
| 時計はミリ秒単位で、処理中は止まる | セキュリティ対策で、時計は fetch などの I/O があったときだけ進む。止まっていても同じ Worker（isolate）の中では +1ns ずつずらすので重複しない |
| 世界中の多数の isolate で同時に動く | 別の isolate どうしは乱数だけで衝突を防ぐ「ミリ秒の環境」になる。**24 文字（既定）か 26 文字版を使う**こと。20 文字版は向かない |

## データベースに保存するとき（大文字・小文字の区別）

**base62 版の ID は大文字と小文字を区別します。** `a` と `A` は別の値なので、`0vRbWg0GF0xkhhxwcG7ib519` と
`0vRbWg0GF0xkhhxwcG7iB519` は別の ID です。大文字・小文字を区別しない設定（照合順序）のカラムに保存すると、
次の問題が起きます。

| 起きること | 例 |
|------------|----|
| 別の ID が同じとみなされる | 主キー・UNIQUE 制約で重複エラーになる。`WHERE id = ?` で別の行が返る |
| 並び順が生成順にならない | `ORDER BY id` で時刻順に並ばない（大文字と小文字が混ざった順になる） |

MySQL の既定（`utf8mb4_0900_ai_ci`）や SQL Server の既定（`SQL_Latin1_General_CP1_CI_AS`）は大文字・小文字を区別しません。
PostgreSQL は既定でも同じ値とはみなしませんが、`en_US` や `ja_JP` などの照合順序では並び順が崩れます。

### 推奨するカラム定義

`CHAR(n)` の n は、使う書式の文字数に合わせます（下の「文字数」の表）。例は 24 文字版（既定）です。

| データベース | カラム定義 | 補足 |
|--------------|------------|------|
| MySQL / MariaDB | `id CHAR(24) CHARACTER SET ascii COLLATE ascii_bin NOT NULL` | ASCII だけなので1文字1バイトで済み、索引も小さい。`utf8mb4_bin` / `utf8mb4_0900_bin` でも可 |
| PostgreSQL | `id CHAR(24) COLLATE "C" NOT NULL` | `text COLLATE "C"` でも可。`"C"` にしないと `ORDER BY` が生成順にならない |
| SQLite | `id TEXT NOT NULL`（既定の BINARY のまま） | `COLLATE NOCASE` を付けないこと |
| SQL Server | `id CHAR(24) COLLATE Latin1_General_100_BIN2 NOT NULL` | 既定の `_CI_` 照合順序のままにしないこと |

- MySQL の `CHAR(24) BINARY` という書き方は MySQL 8.0.17 で非推奨になったので、`COLLATE` で照合順序を明示してください。
- `BINARY(24)` / `VARBINARY` 型で保存しても大文字・小文字は区別されます（バイト列として比較されるため）。
- 上の照合順序はどれも文字コード順に比較・並べ替えをするので、`ORDER BY id` が生成順と一致します。

### 文字数（CHAR(n) の n）

| 長さ | base62 | base62・ドット | 数字 | 数字・ドット |
|------|--------|----------------|------|--------------|
| 20 | 20 | 22 | 35 | 37 |
| 24 | 24 | 26 | 42 | 44 |
| 26 | 26 | 28 | 46 | 48 |

### 照合順序を変えられない場合

**数字版（`-n` / `number: true`）を使ってください。** 数字（とドット）だけなので、大文字・小文字の区別に影響されず、
どの照合順序でも重複せず、生成順に並びます。そのかわり文字数は長くなります（24文字版で42文字）。

### アプリ側でも注意すること

- ID を大文字・小文字に変換しない（`toLowerCase()`・`upper()` など）。
- 大文字・小文字を区別しない比較や並べ替えをしない。たとえば JavaScript の `localeCompare` で並べると生成順になりません。
  `Array.prototype.sort()`（引数なし）や `<` / `>` での比較なら生成順になります。
- 表計算ソフト、検索エンジン、ファイル名（macOS・Windows は既定で大文字・小文字を区別しない）なども同じ注意が必要です。

### 確認した内容

- PostgreSQL 16：`COLLATE "C"` では 2,000 件が生成順に並び、`en-US-x-icu`・`ja-JP-x-icu` では生成順になりませんでした。
  大文字・小文字を区別しない照合順序では、1文字だけ大文字・小文字が違う 2 つの ID が 1 件として数えられました。
- SQLite：既定（BINARY）では 2 つとも主キーに保存でき生成順に並び、`COLLATE NOCASE` では 2 件目が重複エラーになりました。
- MySQL・SQL Server は公式ドキュメントに基づく記載です（手元では未検証）。

## ビルド

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack       # 推奨（wasm-opt でファイルが小さくなる）
./build.sh
node test/node-test.mjs       # 動作確認（15項目＋速度）
node test/frozen-clock-test.cjs   # 時計が止まる環境の再現テスト
```

wasm-pack の代わりに `wasm-bindgen-cli` でもビルドできます（`Cargo.lock` の wasm-bindgen と同じ版が必要。build.sh が確認します）。

## デモ

```sh
python3 -m http.server        # このフォルダで実行
```

`http://localhost:8000/example/` を開くと、生成・変換・判定・速度計測を試せます（file:// では動きません）。

## 他の ID との比較

| | **USID-24** | UUID v4 | UUID v7 | ULID | KSUID | NanoID |
|---|---|---|---|---|---|---|
| 文字数 | **24**（USID-20 / -26 は 20 / 26） | 36 | 36 | 26 | 27 | 21 |
| 文字種 | `0-9A-Za-z`（数字版あり） | 16進数と `-` | 16進数と `-` | Crockford base32 | `0-9A-Za-z` | `A-Za-z0-9_-` |
| 生成順に並ぶ | ○ | × | ○ | ○ | ○ | × |
| 時刻の表現の細かさ | **1ns** | – | 1ms | 1ms | 1秒 | – |
| 実際の時計の分解能・精度 | 実行環境による（ブラウザは 5µs〜1ms に丸められる） | – | 同左 | 同左 | 同左 | – |
| 1つの生成器内で必ず増加 | **常に**（1ns 刻みで補正） | – | 実装による | monotonic 生成器のみ | × | – |
| 乱数のビット数 | 71.5（47.6 / 83.4） | 122 | 74 | 80 | 128 | 126 |
| 大文字・小文字の区別 | あり（数字版はなし） | なし | なし | なし | あり | あり |
| 使える期限 | 3799年 | – | 10889年 | 10889年 | 2150年 | – |

USID はいちばん速いわけではありません。ここで比べた中では、**生成順に並ぶ** ID として文字数がいちばん短く、
1つの生成器（WASM インスタンス）の中でナノ秒単位の順序を必ず保つのは USID だけです。UUID v4 と NanoID は速く乱数も多いですが、生成順には並びません。

### 速度（Node.js）

Node.js 22 で1個あたりにかかる時間です（100万個の生成を5回測った最速値）。共有のクラウド環境
（Linux・Intel Xeon 2.1GHz・2 vCPU）での計測なので、実機では値が変わりますが、比率の目安になります。

| パッケージ | 1個あたり |
|-----------|--------:|
| nanoid 6.0 `nanoid()` | 53ns |
| Node.js `crypto.randomUUID()`（UUID v4） | 135ns |
| uuid 14.0 `v4()` | 170ns |
| ulid 3.0 `monotonicFactory()()` | 338ns |
| **usid-wasm 0.1** `generateMany(n)` | **352ns** |
| **usid-wasm 0.1** `Generator.next()` / `generate()` | **413 / 416ns** |
| uuid 14.0 `v7()` | 1,680ns |
| ksuid 3.0 `KSUID.randomSync().string` | 9,900ns |
| ulid 3.0 `ulid()` | 30,000ns |

USID の1個あたりの時間のうち約110〜170ns は、ナノ秒単位で順番をつけるために時計（`performance.now()`）を読む時間です。
大量に作るなら `generateMany` か `Generator` を使ってください。

## 時計と被りにくさ

- 同じページ（同じ WASM インスタンス）の中では、同じ時刻に生成しても重複しません（時刻を +1ns ずらします）。
- 別タブ・別 Worker・別端末とは、乱数部分で衝突を防ぎます。時計がずれるので、それらの間の実際の生成順は保証しません。
- ブラウザの時計はセキュリティ上の理由で丸められます（Chrome で 100µs、Firefox・Safari は 1ms 程度のことがある）。
  複数タブ・複数端末で大量に生成するなら 24 / 26 文字版を使ってください。
- 時刻は `performance.timeOrigin + performance.now()`（無ければ `Date.now()`）です。ページを長時間開いたままにすると、
  OS の時計合わせの影響を受けないぶん実際の時刻と数秒ずれることがあります（順序と一意性には影響しません）。
- 乱数は `crypto.getRandomValues` から種を取る暗号論的乱数（ChaCha12）です。
- **使える期限**：3799年までの時刻を表せます。発行する時刻がこの上限を超える場合は、`Error` を投げて生成しません。
  先頭に戻ったり、同じ時刻を使い回したりすることはありません。
- ID を見れば作成日時が分かります。URL で公開する場合も、ID を知っているだけでアクセスできる設計にはせず、権限チェックで守ってください。

## ライセンス

Apache License 2.0（[LICENSE-APACHE](LICENSE-APACHE)）と MIT License（[LICENSE-MIT](LICENSE-MIT)）のデュアルライセンスです。使う人がどちらか好きな方を選べます。
