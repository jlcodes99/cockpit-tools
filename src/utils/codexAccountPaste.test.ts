import assert from "node:assert/strict";
import test from "node:test";
import { inspectCodexAccountPaste } from "./codexAccountPaste";
import { splitCodexImportPayloads } from "./codexJsonImportProgress";

const row = "user@example.org----demo,密碼!----JBSWY3DPEHPK3PXP";

test("paste preview matches the existing line importer and never returns credentials", () => {
  const input = "\uFEFF" + row + "\r\n\r\n" + row.replace("user", "other") + "\n";
  assert.deepEqual(inspectCodexAccountPaste(input), {
    count: 2, invalid: [], duplicates: [], ready: true,
  });
  assert.equal(splitCodexImportPayloads(input).length, 2);
  assert.equal(inspectCodexAccountPaste(row).ready, true);
  assert.equal(inspectCodexAccountPaste(" \n").ready, false);
});

test("invalid and duplicate records block the batch with original line numbers", () => {
  const input = [row, "", row.replace("user", "USER"), "bad", row.replace("demo", "x----y")].join("\n");
  assert.deepEqual(inspectCodexAccountPaste(input), {
    count: 4, invalid: [4, 5], duplicates: [3], ready: false,
  });
  for (const bad of ["123456", "", "bad!", "JBSWY3DPEHPK3PXPA"]) {
    assert.equal(inspectCodexAccountPaste(row.split("----").slice(0, 2).join("----") + "----" + bad).ready, false);
  }
  for (const bad of ["", " leading", "trailing "]) {
    assert.equal(inspectCodexAccountPaste(row.replace("demo,密碼!", bad)).ready, false);
  }
});
