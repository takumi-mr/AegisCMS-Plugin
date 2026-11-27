#!/usr/bin/env node
// plugins/* を Wasm にビルドし、各ディレクトリの plugin.wasm を置き換える。
//
//   node scripts/build-wasm.mjs            # すべて
//   node scripts/build-wasm.mjs official-ads official-charts
//   node scripts/build-wasm.mjs --check    # ビルドして、コミット済みの plugin.wasm と同じか表示するだけ
//
// Wasm のバイト列はビルドした環境（パス・ツールチェーン）で変わるので、--check の食い違いは
// 「ソースが変わった」とは限らない。同じ環境で作り直す前後の比較に使う
//
// 要 `rustup target add wasm32-unknown-unknown`
import { execFileSync } from "node:child_process";
import { copyFileSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const args = process.argv.slice(2);
const check = args.includes("--check");
const wanted = args.filter((a) => !a.startsWith("--"));
const plugins = readdirSync("plugins").filter(
  (p) => wanted.length === 0 || wanted.includes(p),
);

const crateName = (dir) => {
  const toml = readFileSync(join("plugins", dir, "Cargo.toml"), "utf8");
  const m = toml.match(/^name\s*=\s*"([^"]+)"/m);
  if (!m) throw new Error(`${dir}: no package name in Cargo.toml`);
  return m[1];
};

const crates = plugins.map((dir) => ({ dir, crate: crateName(dir) }));
execFileSync(
  "cargo",
  [
    "build",
    "--release",
    "--target",
    "wasm32-unknown-unknown",
    ...crates.flatMap(({ crate }) => ["-p", crate]),
  ],
  { stdio: "inherit" },
);

let stale = 0;
for (const { dir, crate } of crates) {
  const built = join(
    "target",
    "wasm32-unknown-unknown",
    "release",
    `${crate.replaceAll("-", "_")}.wasm`,
  );
  const committed = join("plugins", dir, "plugin.wasm");
  if (check) {
    const same =
      Buffer.compare(readFileSync(built), readFileSync(committed)) === 0;
    console.log(`${same ? "ok   " : "STALE"} ${committed}`);
    if (!same) stale += 1;
  } else {
    copyFileSync(built, committed);
    console.log(`updated ${committed}`);
  }
}
if (stale > 0) {
  console.error(
    `${stale} plugin.wasm file(s) differ from the source; run node scripts/build-wasm.mjs`,
  );
  process.exit(1);
}
