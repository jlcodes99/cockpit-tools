import assert from "node:assert/strict";
import test from "node:test";
import {
  formatQuotaFloorWindows,
  hasQuotaFloor,
  normalizeQuotaFloor,
  parseQuotaFloorDraft,
  resolveEffectiveAccountQuotaFloor,
} from "./codexQuotaFloor.ts";

test("resolveEffectiveAccountQuotaFloor follows strict precedence: explicit > pool default > global default > none", () => {
  const collection = {
    accountIds: ["explicit", "pool-member", "global-member"],
    accountQuotaFloors: {
      explicit: { hourlyPercent: 30, weeklyPercent: null },
      dormant: { hourlyPercent: 25, weeklyPercent: 5 },
    },
    defaultAccountQuotaFloor: { hourlyPercent: 10, weeklyPercent: 3 },
    accountPools: [
      {
        id: "vip",
        label: "VIP Pool",
        accountIds: ["explicit", "pool-member"],
        defaultAccountQuotaFloor: { hourlyPercent: 20, weeklyPercent: 8 },
      },
    ],
  };

  assert.deepEqual(resolveEffectiveAccountQuotaFloor(collection, "explicit"), {
    source: "account",
    floors: { hourlyPercent: 30, weeklyPercent: null },
  });
  assert.deepEqual(resolveEffectiveAccountQuotaFloor(collection, "pool-member"), {
    source: "pool",
    floors: { hourlyPercent: 20, weeklyPercent: 8 },
    poolLabel: "VIP Pool",
  });
  assert.deepEqual(resolveEffectiveAccountQuotaFloor(collection, "global-member"), {
    source: "default",
    floors: { hourlyPercent: 10, weeklyPercent: 3 },
  });
  // Dormant per-account floor outside accountIds is not active until rejoin.
  assert.deepEqual(resolveEffectiveAccountQuotaFloor(collection, "dormant"), {
    source: "none",
    floors: null,
  });
});

test("resolveEffectiveAccountQuotaFloor returns none when default templates are unset", () => {
  const legacyCollection = {
    accountIds: ["a"],
    accountQuotaFloors: {},
  };
  assert.deepEqual(resolveEffectiveAccountQuotaFloor(legacyCollection, "a"), {
    source: "none",
    floors: null,
  });
  assert.equal(hasQuotaFloor(null), false);
  assert.equal(normalizeQuotaFloor({ hourlyPercent: 0, weeklyPercent: 101 }), null);
});

test("parseQuotaFloorDraft validates blank or integer 1..=100 consistently", () => {
  assert.deepEqual(parseQuotaFloorDraft({ hourlyPercent: "", weeklyPercent: "" }), {
    ok: true,
    value: { hourlyPercent: null, weeklyPercent: null },
  });
  assert.deepEqual(parseQuotaFloorDraft({ hourlyPercent: "10", weeklyPercent: "3" }), {
    ok: true,
    value: { hourlyPercent: 10, weeklyPercent: 3 },
  });
  assert.deepEqual(parseQuotaFloorDraft({ hourlyPercent: "0", weeklyPercent: "" }), { ok: false });
  assert.deepEqual(parseQuotaFloorDraft({ hourlyPercent: "101", weeklyPercent: "" }), { ok: false });
  assert.deepEqual(parseQuotaFloorDraft({ hourlyPercent: "10.5", weeklyPercent: "" }), { ok: false });
});

test("formatQuotaFloorWindows joins active windows cleanly", () => {
  assert.equal(
    formatQuotaFloorWindows(
      { hourlyPercent: 10, weeklyPercent: 3 },
      { hourly: "5h", weekly: "7d" },
    ),
    "5h 10% · 7d 3%",
  );
  assert.equal(
    formatQuotaFloorWindows(
      { hourlyPercent: 15, weeklyPercent: null },
      { hourly: "5h", weekly: "7d" },
    ),
    "5h 15%",
  );
  assert.equal(
    formatQuotaFloorWindows(null, { hourly: "5h", weekly: "7d" }),
    "",
  );
});
