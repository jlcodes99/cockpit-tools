#!/usr/bin/env node

const { existsSync, readdirSync, statSync } = require("node:fs");
const path = require("node:path");
const { spawnSync } = require("node:child_process");

function collectTests(dir, suffix) {
  if (statSync(dir).isFile()) {
    if (!dir.endsWith(suffix)) {
      throw new Error(`Expected a ${suffix} file or test directory: ${dir}`);
    }
    return [dir];
  }
  const files = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const fullPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      files.push(...collectTests(fullPath, suffix));
    } else if (entry.isFile() && entry.name.endsWith(suffix)) {
      files.push(fullPath);
    }
  }
  return files;
}

const paths = process.argv.slice(2);
const release = paths[0] === "--release";
if (release) paths.shift();
const suite = release ? "release script" : "TypeScript";
const suffix = release ? ".test.cjs" : ".test.ts";
const defaults = release ? ["scripts"] : ["src", "tests"];
const roots = paths.length > 0 ? paths : defaults.filter((dir) => existsSync(dir));
let files;
try {
  files = [...new Set(roots.flatMap((root) => collectTests(path.resolve(root), suffix)))].sort();
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
if (files.length === 0) {
  console.error(`No ${suite} test files found.`);
  process.exit(1);
}

console.log(`Running ${files.length} ${suite} test files.`);
const tsxCli = path.join(__dirname, "..", "node_modules", "tsx", "dist", "cli.mjs");
const runner = release ? [] : [tsxCli];
// Keep absolute paths for discovery and deduplication. Repeating a long
// checkout path for every file can exceed the Windows command-line limit.
const cwd = process.cwd();
const testArgs = files.map((file) => {
  const name = path.relative(cwd, file);
  return name.startsWith("-") ? "." + path.sep + name : name;
});
const result = spawnSync(process.execPath, [...runner, "--test", ...testArgs], {
  stdio: "inherit",
});

if (result.error) {
  console.error(result.error.message);
  process.exit(1);
}
process.exit(result.status ?? 1);
