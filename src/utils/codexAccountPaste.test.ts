import assert from "node:assert/strict";
import test from "node:test";
import { inspectCodexAccountPaste, parseCodexAccountRow, shouldReviewCodexAccountPaste } from "./codexAccountPaste";
import { splitCodexImportPayloads } from "./codexJsonImportProgress";

const row = "user@example.org----demo,密碼!----JBSWY3DPEHPK3PXP";

test("route incomplete and mixed account batches for masked review before validation", () => {
  for (const input of [
    row, "\uFEFF" + row + "\r\n", row + "\nordinary-token", "broken\n" + row,
    JSON.stringify({ fixture: row }) + "\n" + row,
    "user@example.org----", "user@example.org----demo", "user@example.org\tdemo\t123",
    "user@example.org--------", "user@example.org----demo----123456",
    "user@bad..domain----demo----bad", row + "----", row + "----not-a-url",
    row + "----https://", row + "----https://demo.example/\n" + row,
    row.replace("密碼!", "密碼!----more"),
  ]) {
    assert.equal(shouldReviewCodexAccountPaste(input), true);
  }
});

test("keep JSON, JSON Lines, ordinary tokens and legacy four-column mail URLs in their original importer", () => {
  const json = JSON.stringify({ example: row });
  const legacy = row + "----https://mail.example.invalid/box----archive?a=1";
  for (const input of [
    "", "ordinary-token", "a----b----c", "user@example.org", "user@example.org\nordinary----token",
    "https://example.org/user@example.org----demo", json, JSON.stringify([row], null, 2),
    json + "\r\n" + json, json + "\nordinary-token", legacy, "\uFEFF" + legacy + "\n" + legacy,
    row.replace("密碼!", "密碼!-") + "---- HTTP://mail.example.invalid ",
    "user@example.org------------https://mail.example.invalid",
  ]) {
    assert.equal(shouldReviewCodexAccountPaste(input), false);
  }
});

test("reject malformed addresses and control characters without including their values in a preview", () => {
  const invalidRows = [
    "user@.example.org", "user@example..org", "user@example.org.", "user@bad@host.io",
    "user\u0001@host.io", "us\u0085er@host.io", "[user@host.io", "{user@host.io",
  ].map(email => row.replace("user@example.org", email));
  invalidRows.push(row.replace("demo", "de\tmo"), row.replace("demo", "de\u007fmo"));
  assert.deepEqual(inspectCodexAccountPaste(invalidRows.join("\n")), {
    count: invalidRows.length, lines: [], invalid: invalidRows.map((_, i) => i + 1),
    duplicates: [], skipped: [], ready: false,
  });
});

test("paste preview matches the existing line importer and never returns credentials", () => {
  const input = "\uFEFF" + row + "\r\n\r\n" + row.replace("user", "other") + "\n";
  assert.deepEqual(inspectCodexAccountPaste(input), {
    count: 2, lines: [1, 3], invalid: [], duplicates: [], skipped: [], ready: true,
  });
  assert.equal(splitCodexImportPayloads(input).length, 2);
  assert.equal(inspectCodexAccountPaste(row).ready, true);
  assert.equal(inspectCodexAccountPaste(" \n").ready, false);
});

test("equivalent rows collapse without changing aliases, line numbers or password case", () => {
  const equivalent = row.replace("user", "USER").replace("JBSWY3DP", "jbsw-y3dp ");
  const alias = row.replace("user", "user+one");
  const input = ["", row, equivalent, "", alias, alias].join("\r\n");
  assert.deepEqual(inspectCodexAccountPaste(input), {
    count: 2, lines: [2, 5], invalid: [], duplicates: [], skipped: [3, 6], ready: true,
  });
  for (const other of [row.replace("demo", "Demo"), row.replace("JBSW", "JBSA")]) {
    assert.deepEqual(inspectCodexAccountPaste([row, equivalent, other].join("\n")), {
      count: 2, lines: [1], invalid: [], duplicates: [3], skipped: [2], ready: false,
    });
  }
});

test("deduplication matches native ASCII casing without folding distinct Unicode addresses", () => {
  const input = ["Équipe", "équipe", "ÉQUIPE"].map(local => row.replace("user", local)).join("\n");
  assert.deepEqual(inspectCodexAccountPaste(input), {
    count: 2, lines: [1, 2], invalid: [], duplicates: [], skipped: [3], ready: true,
  });
});

test("invalid and conflicting records block the batch with original line numbers", () => {
  const input = [row, "", row.replace("user", "USER").replace("demo", "other"), "bad", row.replace("demo", "x----y")].join("\n");
  assert.deepEqual(inspectCodexAccountPaste(input), {
    count: 4, lines: [1], invalid: [4, 5], duplicates: [3], skipped: [], ready: false,
  });
  for (const bad of ["123456", "", "bad!", "JBSWY3DPEHPK3PXPA"]) {
    assert.equal(inspectCodexAccountPaste(row.split("----").slice(0, 2).join("----") + "----" + bad).ready, false);
  }
  for (const bad of ["", " leading", "trailing "]) {
    assert.equal(inspectCodexAccountPaste(row.replace("demo,密碼!", bad)).ready, false);
  }
});

test("rejects ambiguous password boundaries and malformed Base32 padding", () => {
  for (const suffix of ["-", "--", "---"]) {
    const raw = row.replace("密碼!", "密碼!" + suffix);
    assert.equal(inspectCodexAccountPaste(raw).ready, true);
    assert.equal(parseCodexAccountRow(raw)?.accountPassword, "demo,密碼!" + suffix);
  }
  assert.equal(parseCodexAccountRow(row.replace("密碼!", "密碼!----")), null);
  assert.equal(inspectCodexAccountPaste(row + "=").ready, false);
  assert.equal(inspectCodexAccountPaste(row + "========").ready, false);
  assert.equal(inspectCodexAccountPaste(row + "AA======").ready, true);
  assert.equal(inspectCodexAccountPaste(row + "AB======").ready, false);
  assert.equal(inspectCodexAccountPaste(row + "AB").ready, false);
  assert.equal(inspectCodexAccountPaste(row + "AE").ready, true);
  assert.equal(inspectCodexAccountPaste(row.replace("密碼!", "密-碼!")).ready, true);
});

test("only a complete fixed key is saved, keeping password characters and aliases intact", () => {
  const value = "demo+tag@example.invalid----*中文#,\\---a----jbsw-y3dp ehpk 3pxp";
  assert.deepEqual(parseCodexAccountRow(value), {
    email: "demo+tag@example.invalid", accountPassword: "*中文#,\\---a", twoFactorSecret: "JBSWY3DPEHPK3PXP",
  });
  for (const bad of [value + "\\n", value + "\u0000", value + "\r", value.replace("3pxp", "3pxß"),
    value.replace("3pxp", "1234"), value.replace("中文", "a----b")]) {
    assert.equal(parseCodexAccountRow(bad), null);
  }
});
