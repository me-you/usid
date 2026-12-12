// Tests for usid-wasm (Node.js 19+)
//   ./build.sh && node test/node-test.mjs
import { createRequire } from "node:module";
import assert from "node:assert/strict";

const require = createRequire(import.meta.url);
const usid = require("../pkg/node/usid_wasm.js");
const { generate, generateMany, Generator, convert, isValid, lengthOf } = usid;

let passed = 0;
function test(name, fn) {
  try {
    fn();
    passed++;
    console.log(`ok   ${name}`);
  } catch (e) {
    console.error(`FAIL ${name}\n     ${e.message}`);
    process.exitCode = 1;
  }
}

const BASE62 = /^[0-9A-Za-z]+$/;
const DIGITS = /^[0-9]+$/;

test("default is 24 chars, base62", () => {
  const id = generate();
  assert.equal(id.length, 24);
  assert.match(id, BASE62);
});

test("lengths of all 12 formats", () => {
  const table = {
    20: [20, 22, 35, 37],
    24: [24, 26, 42, 44],
    26: [26, 28, 46, 48],
  };
  for (const [len, expected] of Object.entries(table)) {
    const got = [
      generate({ length: Number(len) }).length,
      generate({ length: Number(len), dot: true }).length,
      generate({ length: Number(len), number: true }).length,
      generate({ length: Number(len), number: true, dot: true }).length,
    ];
    assert.deepEqual(got, expected, `length ${len}`);
  }
});

test("short / long options", () => {
  assert.equal(generate({ short: true }).length, 20);
  assert.equal(generate({ long: true }).length, 26);
  assert.equal(generate({ length: "short" }).length, 20);
  assert.equal(generate({ length: "long" }).length, 26);
  assert.equal(generate({ length: "24" }).length, 24);
  // length wins over short / long
  assert.equal(generate({ long: true, length: 20 }).length, 20);
});

test("character sets", () => {
  assert.match(generate({ number: true }), DIGITS);
  assert.match(generate({ dot: true }), /^[0-9A-Za-z]{6}\.[0-9A-Za-z]{6}\.[0-9A-Za-z]{12}$/);
  assert.match(generate({ number: true, dot: true }), /^\d{11}\.\d{9}\.\d{22}$/);
});

test("generateMany: unique and sorted", () => {
  for (const length of [20, 24, 26]) {
    const ids = generateMany(100_000, { length });
    assert.equal(ids.length, 100_000);
    assert.equal(new Set(ids).size, ids.length, `duplicates for length ${length}`);
    const sorted = [...ids].sort();
    assert.deepEqual(ids, sorted, `length ${length} not in creation order`);
  }
});

test("one at a time: unique and ordered", () => {
  const ids = Array.from({ length: 50_000 }, () => generate());
  assert.equal(new Set(ids).size, ids.length);
  assert.deepEqual(ids, [...ids].sort());
});

test("conversion between all 12 formats", () => {
  for (const length of [20, 24, 26]) {
    const id = generate({ length });
    const forms = [
      convert(id),
      convert(id, { dot: true }),
      convert(id, { number: true }),
      convert(id, { number: true, dot: true }),
    ];
    assert.equal(forms[0], id);
    for (const f of forms) {
      assert.equal(convert(f), id, `${f} → ${id}`);
      assert.equal(lengthOf(f), length);
      assert.ok(isValid(f));
    }
  }
});

test("26-char IDs: 24-length with dots vs 26-length without", () => {
  const a = generate({ length: 24, dot: true });
  const b = generate({ length: 26 });
  assert.equal(a.length, 26);
  assert.equal(b.length, 26);
  assert.equal(lengthOf(a), 24);
  assert.equal(lengthOf(b), 26);
});

test("time part matches the clock (within 1 s)", () => {
  const n = convert(generate(), { number: true, dot: true });
  const [sec, nano] = n.split(".");
  const ms = (Number(sec) + 946_684_800) * 1000 + Number(nano) / 1e6;
  assert.ok(Math.abs(ms - Date.now()) < 1000, `off by ${ms - Date.now()}ms`);
});

test("random part is spread out", () => {
  const rands = new Set(generateMany(10_000).map((id) => id.slice(12)));
  assert.equal(rands.size, 10_000);
});

test("rejects invalid IDs", () => {
  for (const s of ["", "abc", "0vRPR3.0wri2u4iTyYXBo", "0vRPR30wri2u4iTyYX-o", "0vRPR3zzzzzz00000000"]) {
    assert.equal(isValid(s), false, s);
    assert.equal(lengthOf(s), undefined, s);
    assert.throws(() => convert(s), Error, s);
  }
});

test("invalid options throw", () => {
  assert.throws(() => generate({ length: 25 }), /length/);
  assert.throws(() => generate({ length: "middle" }), /length/);
  assert.throws(() => generate({ length: 24.5 }), /length/);
  assert.throws(() => generate({ number: "yes" }), /number/);
  assert.throws(() => generate(5), /object/);
});

test("count of generateMany / Generator.many is checked", () => {
  const g = new Generator();
  for (const many of [(n) => generateMany(n), (n) => g.many(n)]) {
    for (const bad of [-1, 1.5, NaN, Infinity, 1_000_001, 2 ** 32, 2 ** 32 - 1, "3", null, undefined, true, 3n, {}]) {
      assert.throws(() => many(bad), /count must be an integer from 0 to 1000000/, String(bad));
    }
    assert.deepEqual(many(0), []);
    assert.equal(many(3).length, 3);
  }
  // The limit itself works
  assert.equal(generateMany(1_000_000).length, 1_000_000);
});

test("Generator", () => {
  const g = new Generator({ long: true, number: true, dot: true });
  assert.equal(g.length, 26);
  assert.equal(g.next().length, 48);
  const ids = g.many(10_000);
  assert.equal(ids.length, 10_000);
  assert.ok(ids.every((id) => id.length === 48 && isValid(id)));
  assert.equal(new Set(ids).size, ids.length);
  assert.deepEqual(new Generator().many(0), []);
  assert.equal(new Generator().next().length, 24);
  assert.throws(() => new Generator({ length: 21 }), /length/);
});

test("Generator and functions mixed: unique and ordered", () => {
  const g = new Generator({ short: true });
  const ids = [];
  for (let i = 0; i < 10_000; i++) ids.push(i % 2 ? g.next() : generate({ short: true }));
  assert.equal(new Set(ids).size, ids.length);
  assert.deepEqual(ids, [...ids].sort());
});

test("case matters (digits are unaffected)", () => {
  const id = generate();
  const i = [...id].findLastIndex((c) => /[A-Za-z]/.test(c));
  const c = id[i];
  const flipped = id.slice(0, i) + (c === c.toUpperCase() ? c.toLowerCase() : c.toUpperCase()) + id.slice(i + 1);
  assert.notEqual(id, flipped);
  assert.ok(isValid(flipped));
  assert.notEqual(convert(id, { number: true }), convert(flipped, { number: true }));
  assert.match(convert(id, { number: true }), DIGITS);
});

test("sort() keeps creation order, localeCompare does not", () => {
  const ids = generateMany(2000);
  assert.deepEqual([...ids].sort(), ids);
  assert.notDeepEqual([...ids].sort((a, b) => a.localeCompare(b)), ids);
});

test("null / undefined mean defaults", () => {
  assert.equal(generate(null).length, 24);
  assert.equal(generate(undefined).length, 24);
  assert.equal(generate({}).length, 24);
});

// Rough speed
function bench(label, fn, n) {
  fn(); // warm-up
  const t = process.hrtime.bigint();
  fn();
  const ns = Number(process.hrtime.bigint() - t) / n;
  console.log(`     ${label}: ${ns.toFixed(0)} ns/ID (${(1e9 / ns / 1e6).toFixed(2)} M IDs/s)`);
}
console.log("\nSpeed:");
const N = 200_000;
bench("generate() one at a time", () => { for (let i = 0; i < N; i++) generate(); }, N);
bench("generate({long:true, number:true, dot:true}) one at a time", () => {
  const o = { long: true, number: true, dot: true };
  for (let i = 0; i < N; i++) generate(o);
}, N);
bench("generateMany(200000)", () => generateMany(N), N);
const g = new Generator();
bench("Generator.next() one at a time", () => { for (let i = 0; i < N; i++) g.next(); }, N);
const g2 = new Generator({ long: true, number: true, dot: true });
bench("Generator({long, number, dot}).next() one at a time", () => { for (let i = 0; i < N; i++) g2.next(); }, N);
bench("Generator.many(200000)", () => g.many(N), N);

console.log(`\n${passed} passed`);
