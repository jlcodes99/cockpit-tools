import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';
import md5 from 'blueimp-md5';
import ts from 'typescript';
import { CODEX_API_SERVICE_BIND_ID } from '../types/instance';
import { isCodexLaunchCancelled } from '../utils/codexLaunchCancellation';

// Exercise the preview, copy and execute handlers in memory without a real
// terminal, account data or filesystem access from the controller.
const declarations: string[] = [];
for (const [file, names] of [
  ['./codexAccountsControllerModel.ts', ['normalizePathForCompare', 'sanitizeCodexCliInstanceName', 'joinFilePath']],
  ['./useCodexAccountsAccessController.tsx', [
    'buildCodexCliInstanceDraft',
    'handleCopyCodexCliCommand', 'prepareCodexCliRuntime', 'handleExecuteCodexCli',
  ]],
] as const) {
  const src = ts.createSourceFile(file, readFileSync(new URL(file, import.meta.url), 'utf8'), ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  ts.forEachChild(src, function visit(node) {
    if ((ts.isFunctionDeclaration(node) || ts.isVariableDeclaration(node)) && node.name &&
        names.some(name => name === node.name?.getText(src))) {
      declarations.push((ts.isFunctionDeclaration(node) ? '' : 'const ') + node.getText(src).replace(/^export /, '') + ';');
      return;
    }
    ts.forEachChild(node, visit);
  });
}
const handlers = new vm.Script(ts.transpileModule(declarations.join('\n') +
  '\n({buildCodexCliInstanceDraft, handleCopyCodexCliCommand, handleExecuteCodexCli})',
  { compilerOptions: { target: ts.ScriptTarget.ES2022 } }).outputText);

type Instance = {
  id: string; name: string; userDataDir: string; workingDir: string; bindAccountId: string;
  extraArgs: string; launchMode: string;
};

function fixture(account = 'A') {
  const instances: Instance[] = [];
  const calls: string[] = [];
  const context = {
    md5, CODEX_API_SERVICE_BIND_ID, isCodexLaunchCancelled, selectedTerminal: 'test',
    codexCliInstanceDefaultsRef: { current: { rootDir: '/profiles' } },
    codexInstanceStore: { instances: [] as Instance[], refreshInstances: async () => {} },
    accounts: [{ id: account }], t: (key: string) => key, window: { setTimeout() {} },
    navigator: { clipboard: { writeText: async (command: string) => calls.push(command) } },
    cliLaunchModal: { accountId: account, accountLabel: account, bindAccountId: account,
      target: account === CODEX_API_SERVICE_BIND_ID ? 'apiService' : 'account',
      workingDir: '/repo', terminalCommand: 'preview', instanceId: null, runtimePrepared: false },
    setCliLaunchingAccountId() {},
    setCliLaunchModal(update: (prev: object) => any) { context.cliLaunchModal = update(context.cliLaunchModal); },
    codexInstanceService: {
      listInstances: async () => instances,
      createInstance: async (payload: Instance) => {
        if (instances.some(item => item.name.toLowerCase() === payload.name.toLowerCase() ||
          item.userDataDir.toLowerCase() === payload.userDataDir.toLowerCase())) throw Error('instance already exists');
        const created = { ...payload, id: 'new-' + instances.length };
        instances.push(created);
        return created;
      },
      startInstance: async (id: string) => { calls.push('start ' + id); return instances.find(item => item.id === id); },
      getCodexInstanceLaunchCommand: async (id: string) => ({ launchCommand: 'copy ' + id, terminalCommand: 'preview' }),
      executeCodexInstanceLaunchCommand: async (id: string) => { calls.push('execute ' + id); },
    },
  };
  const h = handlers.runInNewContext(context);
  return {
    instances, calls, context,
    preview: async () => {
      const { draft, instanceId } = await h.buildCodexCliInstanceDraft(context.cliLaunchModal, '/repo');
      Object.assign(context.cliLaunchModal, { instanceId, instanceDraft: draft });
      return draft;
    },
    execute: h.handleExecuteCodexCli, copy: h.handleCopyCodexCliCommand,
  };
}

test('quick CLI keeps a rebound instance untouched and reuses the alternative for this directory', async () => {
  for (const account of ['A', CODEX_API_SERVICE_BIND_ID]) {
    const f = fixture(account);
    const draft = await f.preview();
    const occupied = { ...draft, id: 'existing', launchMode: 'cli', bindAccountId: 'B' };
    f.instances.push({ ...occupied });
    await f.execute();
    assert.deepEqual(f.calls, ['start new-1', 'execute new-1']);
    assert.deepEqual(f.instances[0], occupied);
    assert.equal(f.instances[1].bindAccountId, account);
    assert.notEqual(f.instances[1].name, occupied.name);
    assert.notEqual(f.instances[1].userDataDir, occupied.userDataDir);
    await f.execute();
    assert.equal(f.instances.length, 2);
    assert.deepEqual(f.calls.slice(2), ['execute new-1']);
  }
});

test('quick CLI ignores a stale preview and checks the binding again between copy and execute', async () => {
  const f = fixture();
  const old = { ...await f.preview(), id: 'old', launchMode: 'cli' };
  f.context.codexInstanceStore.instances.push(old);
  await f.preview();
  f.instances.push({ ...old, bindAccountId: 'B' }, { ...old, id: 'current', name: 'current', userDataDir: '/current' });
  await f.copy();
  assert.deepEqual(f.calls, ['start current', 'copy current']);
  f.instances[1].workingDir = '/another';
  await f.execute();
  assert.deepEqual(f.calls.slice(2), ['start new-2', 'execute new-2']);
  assert.equal(f.instances[2].workingDir, '/repo');
  assert.equal(f.instances[2].bindAccountId, 'A');
});
