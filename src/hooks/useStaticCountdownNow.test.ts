import test from 'node:test';
import assert from 'node:assert/strict';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';
import * as clock from '../utils/staticCountdownClock';

test('countdown catches up after an empty page, focus and suspension without duplicate timers', () => {
  const doc = Object.assign(new EventTarget(), { hidden: false });
  const win = new EventTarget();
  let time = 10_000;
  let active = 0;
  const timers = {
    ...clock,
    scheduleStaticCountdownTick() {
      active++;
      return () => { active--; };
    },
  };
  const hook = loadHookModule(new URL('./useStaticCountdownNow.ts', import.meta.url), {
    '../utils/staticCountdownClock': timers,
  }, { document: doc, window: win, Date: { now: () => time } });
  const targets: number[] = [];
  const render = () => hook.render(() => hook.exports.useStaticCountdownNow(targets));
  assert.equal(render(), time);
  assert.equal(active, 0);
  time += 120_000;
  targets.push(time + 10_000);
  assert.equal(render(), time);
  win.dispatchEvent(new Event('focus'));
  assert.equal(active, 1);
  doc.hidden = true;
  doc.dispatchEvent(new Event('visibilitychange'));
  assert.equal(active, 0);
  time += 30_000;
  doc.hidden = false;
  doc.dispatchEvent(new Event('visibilitychange'));
  assert.equal(hook.flush(), time);
  assert.equal(active, 0);
  hook.unmount();
});
