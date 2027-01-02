import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import test from 'node:test';
import { deferred, loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';

const settings = { enabled: false, thresholdMib: 64, maxParallel: 2, waitSeconds: 120, recoverySeconds: 45 };

function elements(value: any): any[] {
  if (Array.isArray(value)) return value.flatMap(elements);
  return value?.props ? [value, ...elements(value.props.children)] : [];
}

function panel(invoke: (name: string, args?: any) => Promise<unknown>) {
  let refresh: (() => Promise<void>) | undefined;
  const messages = new Map<string, Record<string, unknown>>();
  const h = loadHookModule(new URL('./CodexLargeUploadQueue.tsx', import.meta.url), {
    '@tauri-apps/api/core': { isTauri: () => true, invoke },
    'react-i18next': { useTranslation: () => ({ t: (key: string, args?: Record<string, unknown>) => {
      messages.set(key, { ...args });
      return key;
    } }) },
    '../../utils/mainWindowContentVisibility': {
      isMainWindowContentVisible: () => true,
      subscribeMainWindowContentVisibility: () => () => {},
    },
  }, { window: {
    setTimeout: (fn: () => Promise<void>) => { refresh = fn; return 1; },
    clearTimeout: () => { refresh = undefined; },
  } });
  h.render(() => {
    const view = h.exports.CodexLargeUploadQueue({ active: true });
    view.props.ref.current = {};
    return view;
  });
  const find = (type: string, text?: string) => elements(h.flush())
    .find(node => node.type === type && (!text || node.props.children === text))?.props;
  const parallel = () => elements(h.flush()).find(node => node.props.name === 'maxParallel')?.props;
  const edit = (value: string) => parallel().onChange({ target: { value } });
  const submit = () => find('form').onSubmit({ preventDefault() {} });
  const message = (key: string) => {
    messages.clear();
    h.flush();
    return messages.get('codex.apiService.largeUpload.' + key);
  };
  const poll = () => {
    h.flush();
    assert.ok(refresh);
    return refresh();
  };
  return { find, parallel, edit, submit, message, poll, unmount: h.unmount };
}

function snapshot(maxParallel: number, limit = Math.min(maxParallel, 2)) {
  return {
    settings: { ...settings, enabled: true, maxParallel },
    active: 1, preparing: 0, waiting: 3, waitingBytes: 0, waitingLimitBytes: 4096 * 1048576,
    waitingLimit: 48, preOutputBytes: 0, preOutputWatermark: 1024 * 1048576,
    rejected: 0, limit, admitted: 4, timedOut: 0,
  };
}

test('the stored ceiling survives a reread and can move from 6 to 15, 10, 6 and 1', async () => {
  let saved = snapshot(6, 2);
  const writes: number[] = [];
  const invoke = async (name: string, args?: any) => {
    if (name === 'codex_large_upload_status') return saved;
    assert.equal(name, 'codex_large_upload_update');
    assert.deepEqual({ ...args.expectedSettings }, saved.settings);
    const next = snapshot(args.settings.maxParallel);
    assert.deepEqual({ ...args.settings }, next.settings);
    writes.push(args.settings.maxParallel);
    saved = next;
    return saved;
  };
  const ui = panel(invoke);
  await settlePromises();
  assert.equal(ui.parallel().min, 1);
  assert.equal(ui.parallel().max, 15);
  assert.equal(ui.parallel().step, 1);
  for (const max of [15, 10, 6, 1]) {
    const previous = saved.settings.maxParallel;
    ui.edit(String(max));
    assert.equal(ui.message('limits')?.max, previous);
    assert.equal(ui.find('button', 'common.save').disabled, false);
    await ui.submit();
    assert.ok(ui.find('span', 'common.saved'));
    await settlePromises();
    assert.equal(ui.parallel().value, String(max));
    assert.deepEqual(ui.message('limits'), { max, limit: Math.min(2, max) });
    assert.deepEqual(ui.message('status'), { active: 1, preparing: 0, waiting: 3 });
    assert.equal(ui.find('button', 'common.save').disabled, true);
    const reopened = panel(invoke);
    await settlePromises();
    assert.equal(reopened.parallel().value, String(max));
    reopened.unmount();
  }
  assert.deepEqual(writes, [15, 10, 6, 1]);
  ui.unmount();
});

test('all 1–15 integers are accepted, with invalid input blocked even on direct submit', async () => {
  let writes = 0;
  const ui = panel(async name => {
    if (name !== 'codex_large_upload_status') ++writes;
    return snapshot(6);
  });
  await settlePromises();
  for (let n = 1; n <= 15; n++) {
    ui.edit(String(n));
    assert.equal(ui.parallel()['aria-invalid'], false);
    assert.equal(ui.find('button', 'common.save').disabled, n === 6);
  }
  for (const invalid of ['', '0', '-1', '16', '123456', '6.5', '1e1', ' 10', 'NaN']) {
    ui.edit(invalid);
    assert.equal(ui.parallel()['aria-invalid'], true);
    assert.equal(ui.find('button', 'common.save').disabled, true);
    assert.ok(ui.find('span', 'codex.apiService.largeUpload.invalid'));
    await ui.submit();
  }
  assert.equal(writes, 0);
  ui.unmount();
});

test('a lower live limit shows draining while existing preparation or uploads exceed it', async () => {
  let current = { ...snapshot(10, 6), active: 6, preparing: 3 };
  const ui = panel(async () => current);
  await settlePromises();
  assert.deepEqual(ui.message('limits'), { max: 10, limit: 6 });
  assert.ok(ui.message('draining'));
  current = { ...current, preparing: 0 };
  await ui.poll();
  assert.equal(ui.message('draining'), undefined);
  current = { ...current, settings: { ...current.settings, enabled: false } };
  await ui.poll();
  assert.deepEqual(ui.message('limits'), { max: 10, limit: '—' });
  ui.unmount();
});

test('save is single-flight and an older status read cannot undo an acknowledged save', async () => {
  const oldRead = deferred<ReturnType<typeof snapshot>>();
  const saving = deferred<ReturnType<typeof snapshot>>();
  let reads = 0;
  let writes = 0;
  const ui = panel(async name => {
    if (name === 'codex_large_upload_status') {
      ++reads;
      return reads === 1 ? snapshot(6) : reads === 2 ? oldRead.promise : snapshot(15);
    }
    ++writes;
    return saving.promise;
  });
  await settlePromises();
  const pending = ui.poll();
  ui.edit('15');
  const submit = ui.find('form').onSubmit;
  const first = submit({ preventDefault() {} });
  await submit({ preventDefault() {} });
  assert.equal(writes, 1);
  assert.equal(ui.parallel().disabled, true);
  saving.resolve(snapshot(15));
  await first;
  assert.equal(ui.parallel().value, '15');
  oldRead.resolve(snapshot(6));
  await pending;
  assert.equal(ui.parallel().value, '15');
  assert.equal(writes, 1);
  ui.unmount();
});

test('changed settings block an older draft, while a mismatched reply never reports success', async () => {
  let current = snapshot(6);
  let writes = 0;
  const ui = panel(async name => {
    if (name === 'codex_large_upload_update') ++writes;
    return current;
  });
  await settlePromises();
  ui.edit('15');
  current = snapshot(10);
  await ui.poll();
  assert.equal(ui.parallel().value, '15');
  assert.equal(ui.message('limits')?.max, 10);
  assert.ok(ui.message('changed'));
  assert.equal(ui.find('button', 'common.save').disabled, true);
  await ui.submit();
  assert.equal(writes, 0);
  ui.find('button', 'common.cancel').onClick();
  assert.equal(ui.parallel().value, '10');
  ui.edit('15');
  await ui.submit();
  assert.equal(writes, 1);
  assert.ok(ui.message('saveFailed'));
  assert.equal(ui.find('span', 'common.saved'), undefined);
  assert.equal(ui.parallel().value, '15');
  ui.unmount();
});

test('a delayed settings write is confirmed by a read after timeout without a replay', async () => {
  let current = snapshot(6);
  let writes = 0;
  const ui = panel(async name => {
    if (name === 'codex_large_upload_status') return current;
    ++writes;
    throw 'large_upload_settings_timeout';
  });
  await settlePromises();
  ui.edit('15');
  await ui.submit();
  assert.ok(ui.find('span', 'common.configSaveTimeout'));
  await settlePromises();
  current = snapshot(15);
  await ui.poll();
  assert.ok(ui.find('span', 'common.saved'));
  assert.equal(ui.parallel().value, '15');
  assert.equal(ui.find('button', 'common.cancel'), undefined);
  assert.equal(writes, 1);
  ui.unmount();
});

test('two editors send their original settings and a conflict cannot overwrite the winning update', async () => {
  let current = snapshot(6);
  const writes: Array<{ settings: typeof settings; expectedSettings: typeof settings }> = [];
  const invoke = async (name: string, args?: any) => {
    if (name === 'codex_large_upload_status') return current;
    writes.push(JSON.parse(JSON.stringify(args)));
    if (args.expectedSettings?.maxParallel !== current.settings.maxParallel) {
      throw 'large_upload_settings_changed';
    }
    current = snapshot(args.settings.maxParallel);
    return current;
  };
  const first = panel(invoke);
  const second = panel(invoke);
  await settlePromises();
  first.edit('10');
  second.edit('12');
  second.edit('15');
  await first.submit();
  // The second window still sees 6. Its next poll has not run yet.
  await second.submit();
  assert.deepEqual(writes, [
    { settings: snapshot(10).settings, expectedSettings: snapshot(6).settings },
    { settings: snapshot(15).settings, expectedSettings: snapshot(6).settings },
  ]);
  assert.equal(current.settings.maxParallel, 10);
  assert.ok(second.message('changed'));
  assert.equal(second.find('span', 'common.saved'), undefined);
  assert.equal(second.parallel().value, '15');
  await settlePromises();
  assert.equal(second.message('limits')?.max, 10);
  second.edit('8');
  assert.ok(second.message('changed'));
  assert.equal(second.find('button', 'common.save').disabled, true);
  await second.submit();
  assert.equal(writes.length, 2);
  second.find('button', 'common.cancel').onClick();
  assert.equal(second.parallel().value, '10');
  second.edit('8');
  await second.submit();
  assert.deepEqual(writes[2], { settings: snapshot(8).settings, expectedSettings: snapshot(10).settings });
  assert.equal(current.settings.maxParallel, 8);
  first.unmount();
  second.unmount();
});

test('invalid persisted ceilings cannot be silently saved back', async () => {
  for (const invalid of [0, 16, 1.5]) {
    const ui = panel(async () => snapshot(invalid));
    await settlePromises();
    assert.ok(ui.message('readFailed'));
    assert.equal(ui.find('form'), undefined);
    ui.unmount();
  }
});

test('a failed refresh keeps a draft but prevents saving over stale settings until a good read', async () => {
  let failed = false;
  let writes = 0;
  const ui = panel(async name => {
    if (name === 'codex_large_upload_update') ++writes;
    if (failed) throw new Error('status unavailable');
    return snapshot(6);
  });
  await settlePromises();
  ui.edit('10');
  failed = true;
  await ui.poll();
  assert.ok(ui.message('readFailed'));
  assert.equal(ui.parallel().value, '10');
  assert.equal(ui.find('button', 'common.save').disabled, true);
  await ui.submit();
  assert.equal(writes, 0);
  failed = false;
  await ui.poll();
  assert.equal(ui.find('button', 'common.save').disabled, false);
  ui.unmount();
});

test('every locale distinguishes the saved maximum, dynamic limit, activity and drain state', () => {
  const locales = new URL('../../locales/', import.meta.url);
  const names = readdirSync(locales).filter(name => name.endsWith('.json'));
  assert.ok(names.includes('zh-CN.json') && names.includes('en.json') && names.includes('ja.json'));
  for (const name of names) {
    const messages = JSON.parse(readFileSync(new URL(name, locales), 'utf8')).codex.apiService.largeUpload;
    for (const key of ['maxParallel', 'dynamicHint', 'draining', 'changed', 'invalidSettings']) assert.ok(messages[key]?.trim(), name);
    assert.deepEqual(messages.limits.match(/{{\w+}}/g)?.sort(), ['{{limit}}', '{{max}}'], name);
    assert.deepEqual(messages.status.match(/{{\w+}}/g)?.sort(), ['{{active}}', '{{preparing}}', '{{waiting}}'], name);
  }
});

test('unreadable queue configuration can be read again without saving defaults', async () => {
  let calls = 0;
  const ui = panel(async name => {
    assert.equal(name, 'codex_large_upload_status');
    if (++calls === 1) throw new Error('invalid JSON');
    return { settings };
  });
  await settlePromises();
  assert.equal(ui.find('form'), undefined);
  assert.equal(ui.find('button', 'codex.apiService.timeouts.resetDefaults'), undefined);
  ui.find('button', 'common.retry').onClick();
  ui.find('form');
  await settlePromises();
  assert.equal(ui.find('input').checked, false);
  assert.equal(ui.find('button', 'common.save').disabled, true);
  assert.equal(calls, 2);
  ui.unmount();
});

test('timeouts and ambiguous reads never offer an unconditional reset, even after a repair draft', async () => {
  let failure = 'large_upload_settings_timeout';
  let writes = 0;
  const ui = panel(async name => {
    if (name !== 'codex_large_upload_status') ++writes;
    throw failure;
  });
  await settlePromises();
  assert.ok(ui.message('readFailed'));
  assert.equal(ui.find('button', 'codex.apiService.timeouts.resetDefaults'), undefined);
  failure = 'large_upload_settings_invalid';
  await ui.poll();
  assert.ok(ui.message('invalidSettings'));
  ui.find('button', 'codex.apiService.timeouts.resetDefaults').onClick();
  assert.equal(ui.find('button', 'common.save').disabled, false);
  failure = 'large_upload_settings_timeout';
  await ui.poll();
  assert.equal(ui.find('button', 'common.save').disabled, true);
  await ui.submit();
  assert.equal(writes, 0);
  ui.unmount();
});

test('saved opt-in stays enabled until the user resets and saves the disabled default', async () => {
  const writes: unknown[] = [];
  const ui = panel(async (name, args) => {
    if (name === 'codex_large_upload_status') return { settings: { ...settings, enabled: true } };
    assert.equal(name, 'codex_large_upload_update');
    writes.push(args);
    return { settings: args.settings };
  });
  await settlePromises();
  assert.equal(ui.find('input').checked, true);
  ui.find('button', 'codex.apiService.timeouts.resetDefaults').onClick();
  assert.equal(ui.find('input').checked, false);
  assert.equal(writes.length, 0);
  await ui.find('form').onSubmit({ preventDefault() {} });
  assert.deepEqual(JSON.parse(JSON.stringify(writes)), [
    {
      settings: { enabled: false, thresholdMib: 20, maxParallel: 3, waitSeconds: 300, recoverySeconds: 60 },
      expectedSettings: { ...settings, enabled: true },
    },
  ]);
  ui.unmount();
});

test('reset after a read failure is a draft and a timed out save keeps edits', async () => {
  const writes: unknown[] = [];
  const ui = panel(async (name, args) => {
    if (name === 'codex_large_upload_status') throw 'large_upload_settings_invalid';
    assert.equal(name, 'codex_large_upload_update');
    writes.push(args);
    throw 'large_upload_settings_timeout';
  });
  await settlePromises();
  ui.find('button', 'codex.apiService.timeouts.resetDefaults').onClick();
  assert.equal(ui.find('input').checked, false);
  assert.equal(writes.length, 0);
  ui.find('input').onChange({ target: { checked: true } });
  assert.equal(ui.find('button', 'common.save').disabled, false);
  await ui.find('form').onSubmit({ preventDefault() {} });
  assert.deepEqual(JSON.parse(JSON.stringify(writes)), [
    {
      settings: { enabled: true, thresholdMib: 20, maxParallel: 3, waitSeconds: 300, recoverySeconds: 60 },
      expectedSettings: null,
      repairInvalid: true,
    },
  ]);
  assert.ok(ui.find('span', 'common.configSaveTimeout'));
  assert.equal(ui.find('input').checked, true);
  ui.unmount();
});
