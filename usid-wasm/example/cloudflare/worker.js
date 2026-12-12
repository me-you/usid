// Example: usid-wasm on Cloudflare Workers
//
//   cd example/cloudflare
//   npx wrangler dev          → http://localhost:8787/?n=5&long=1&dot=1
//
// Notes
// - Use the web build ("usid-wasm/web" from npm, pkg/web here); the bundler build does not work on Cloudflare
// - Importing the .wasm gives a WebAssembly.Module; pass it to initSync
// - Generate IDs inside fetch (in global scope the clock is 0 and generation throws)
import { initSync, generateMany, convert, isValid, lengthOf } from "../../pkg/web/usid_wasm.js";
import wasmModule from "../../pkg/web/usid_wasm_bg.wasm";

initSync({ module: wasmModule });

export default {
  async fetch(request) {
    const url = new URL(request.url);
    const q = url.searchParams;

    // /check?id=...  validate and convert
    if (url.pathname === "/check") {
      const id = q.get("id") ?? "";
      if (!isValid(id)) return Response.json({ valid: false }, { status: 400 });
      return Response.json({
        valid: true,
        length: lengthOf(id),
        base62: convert(id),
        number: convert(id, { number: true, dot: true }),
      });
    }

    // /?n=5&short=1&long=1&number=1&dot=1  generate
    const n = Math.min(Math.max(Number(q.get("n") ?? 1) || 1, 1), 10_000);
    const ids = generateMany(n, {
      short: q.has("short"),
      long: q.has("long"),
      number: q.has("number"),
      dot: q.has("dot"),
    });
    return Response.json({ ids });
  },
};
