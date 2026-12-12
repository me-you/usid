// Turn pkg/web, pkg/node and pkg/bundler into one npm package (pkg/package.json).
// Called by build.sh after the three builds.
//
//   import { generate } from "usid-wasm";        Node.js, Vite, webpack, ... (no init needed)
//   import init, { generate } from "usid-wasm/web";  plain browsers, Web Workers, Cloudflare Workers
import { copyFileSync, readFileSync, rmSync, writeFileSync } from "node:fs";

const REPOSITORY = "https://github.com/me-you/usid";

const root = new URL("../", import.meta.url);
const pkg = new URL("pkg/", root);
const cargo = readFileSync(new URL("Cargo.toml", root), "utf8");
const version = cargo.match(/^version\s*=\s*"([^"]+)"/m)[1];
const name = "usid_wasm";

// Each build keeps its own package.json so Node.js knows whether its .js files are ESM or CommonJS.
// Files wasm-pack writes next to the build (.gitignore would hide them from npm publish) are removed.
const builds = { web: "module", bundler: "module", node: "commonjs" };
for (const [dir, type] of Object.entries(builds)) {
  for (const f of [".gitignore", "README.md", "LICENSE-APACHE", "LICENSE-MIT"]) {
    rmSync(new URL(`${dir}/${f}`, pkg), { force: true });
  }
  writeFileSync(new URL(`${dir}/package.json`, pkg), JSON.stringify({ type }, null, 2) + "\n");
}

const manifest = {
  name: "usid-wasm",
  version,
  description:
    "USID (Unique Sorted ID): short, time-sortable, URL-safe unique IDs. WebAssembly build for browsers, Node.js and Cloudflare Workers.",
  license: "MIT OR Apache-2.0",
  keywords: ["id", "ulid", "uuid", "base62", "sortable", "unique-id", "wasm"],
  ...(REPOSITORY && {
    repository: { type: "git", url: `git+${REPOSITORY}.git`, directory: "usid-wasm" },
    homepage: `${REPOSITORY}/tree/main/usid-wasm#readme`,
    bugs: { url: `${REPOSITORY}/issues` },
  }),
  main: `./node/${name}.js`,
  module: `./bundler/${name}.js`,
  types: `./bundler/${name}.d.ts`,
  exports: {
    ".": {
      node: { types: `./node/${name}.d.ts`, default: `./node/${name}.js` },
      default: { types: `./bundler/${name}.d.ts`, default: `./bundler/${name}.js` },
    },
    "./web": { types: `./web/${name}.d.ts`, default: `./web/${name}.js` },
    "./web/usid_wasm_bg.wasm": `./web/${name}_bg.wasm`,
    "./package.json": "./package.json",
  },
  sideEffects: [`./bundler/${name}.js`, "./bundler/snippets/*"],
  engines: { node: ">=19" },
};
writeFileSync(new URL("package.json", pkg), JSON.stringify(manifest, null, 2) + "\n");

for (const f of ["README.md", "LICENSE-APACHE", "LICENSE-MIT"]) {
  copyFileSync(new URL(f, root), new URL(f, pkg));
}
console.log(`pkg/package.json: usid-wasm@${version}`);
