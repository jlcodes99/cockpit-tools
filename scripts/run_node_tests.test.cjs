const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join, win32 } = require("node:path");
const test = require("node:test");
const { runInNewContext } = require("node:vm");

const script = readFileSync(join(__dirname, "run_node_tests.cjs"), "utf8");
const cwd = "C:\\Users\\Example User\\Documents\\GitHub\\Open source projects\\antigravity-cockpit-tools";

function run(files, options = []) {
  const execPath = "C:\\Program Files\\nodejs\\node.exe";
  let command, exit;
  runInNewContext(script, {
    __dirname: win32.join(cwd, "scripts"),
    process: { argv: [execPath, "runner", ...options, ...files], execPath,
      cwd: () => cwd, exit: status => { exit = status; } },
    require(name) {
      if (name === "node:path") return { ...win32, resolve: (...args) => win32.resolve(cwd, ...args) };
      if (name === "node:fs") return { statSync: () => ({ isFile: () => true }) };
      if (name === "node:child_process") return {
        spawnSync(exe, args) {
          command = [exe, ...args];
          return { status: 7 };
        },
      };
      throw Error(name);
    },
  });
  assert.equal(exit, 7, "propagate the child test runner status");
  return command;
}

test("a long Windows checkout is not repeated in every test argument", () => {
  const files = Array.from({ length: 292 }, (_, i) => "src\\components\\codex\\prediction rules " + i + ".test.ts");
  const command = run([...files, win32.resolve(cwd, files[0])]);
  const length = args => args.map(arg => arg.includes(" ") ? '"' + arg + '"' : arg).join(" ").length + 1;
  assert.ok(length(files.map(f => win32.resolve(cwd, f))) > 32767);
  assert.ok(length(command) <= 32767);
  assert.equal(command[2], "--test");
  assert.deepEqual(command.slice(3).map(f => win32.resolve(cwd, f)), files.map(f => win32.resolve(cwd, f)).sort());
});

test("explicit option-like filenames and paths on another drive stay test arguments", () => {
  const command = run(["-case.test.cjs", "D:\\shared files\\fixture.test.cjs"], ["--release"]);
  assert.deepEqual(command.slice(1), ["--test", ".\\-case.test.cjs", "D:\\shared files\\fixture.test.cjs"]);
});
