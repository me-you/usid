// Test with a clock that stands still during a request, as in Cloudflare Workers production
//   node test/frozen-clock-test.cjs
//
// On Cloudflare, performance.timeOrigin is 0 and performance.now() / Date.now() only advance
// on I/O (fetch etc.). IDs must stay unique and ordered with a frozen clock.
const assert = require("node:assert/strict");

let t = 1_795_514_936_324; // milliseconds
Object.defineProperty(globalThis, "performance", {
  value: { timeOrigin: 0, now: () => t },
  configurable: true,
});
Date.now = () => t;

const { generate, generateMany, convert } = require("../pkg/node/usid_wasm.js");

const all = [];
for (let req = 0; req < 100; req++) {   // 100 requests
  for (let i = 0; i < 1000; i++) all.push(generate());
  all.push(...generateMany(1000));
  if (req % 10 === 9) t += 1;            // occasional I/O advances 1 ms
}

assert.equal(new Set(all).size, all.length, "duplicates");
assert.deepEqual(all, [...all].sort(), "not in creation order");

// ID time is close to the frozen clock (ahead only by the +1 ns steps)
const [sec, nano] = convert(all.at(-1), { number: true, dot: true }).split(".");
const ms = (Number(sec) + 946_684_800) * 1000 + Number(nano) / 1e6;
assert.ok(Math.abs(ms - t) < 2, `off by ${ms - t}ms`);

console.log(`ok   ${all.length.toLocaleString()} IDs with a frozen clock: unique and ordered`);
