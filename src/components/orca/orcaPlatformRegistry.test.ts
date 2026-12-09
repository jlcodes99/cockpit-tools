import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import type { OrcaWorkspaceView } from '../../types/orca';
import {
  getAvailableOrcaAccounts,
  getOrcaPlatformSpec,
  getOrderedOrcaPlatforms,
  ORCA_PLATFORM_SPECS,
} from './orcaPlatformRegistry';

function buildStubWorkspace(): OrcaWorkspaceView {
  return {
    userDataDir: '/tmp/orca',
    orcaRunning: false,
    runtimeConnected: false,
    orcaInstalled: true,
    bindings: [
      {
        bindingId: 'cockpit-codex-1',
        driver: 'codex',
        orcaAgentId: 'codex',
        integrationMode: 'native_chat',
        displayName: 'Codex',
        isActiveDefault: true,
        boundAccountId: 'codex-acc-1',
        boundAccountEmail: 'one@example.com',
        boundAccountPlan: 'PRO',
        boundIsApiService: false,
        boundUpdatedAt: 1,
        appliedLive: true,
        cliInstalled: true,
        windows: [],
      },
    ],
    runtimeOverrides: {},
    codexAccounts: [
      {
        id: '__api_service__',
        driver: 'codex',
        email: 'Codex API Service',
        planBadge: 'API',
        authMode: 'api_service',
        isApiService: true,
        windows: [],
      },
      {
        id: 'codex-acc-1',
        driver: 'codex',
        email: 'one@example.com',
        planBadge: 'PRO',
        authMode: 'oauth',
        isApiService: false,
        windows: [],
      },
      {
        id: 'codex-acc-2',
        driver: 'codex',
        email: 'two@example.com',
        planBadge: 'PLUS',
        authMode: 'oauth',
        isApiService: false,
        windows: [],
      },
    ],
    codexUnverifiedCount: 0,
    antigravityAccounts: [],
    claudeAccounts: [],
    extraAccounts: {
      codebuddy: [
        {
          id: 'cb-intl-1',
          driver: 'codebuddy',
          email: 'cb@example.com',
          planBadge: 'PRO',
          authMode: 'oauth',
          isApiService: false,
          windows: [],
        },
      ],
    },
  };
}

describe('orcaPlatformRegistry', () => {
  it('exposes only platforms with upstream Orca agent identifiers', () => {
    assert.equal(ORCA_PLATFORM_SPECS.length, 9);
    assert.deepEqual(
      ORCA_PLATFORM_SPECS.map((s) => s.driver),
      [
        'antigravity',
        'codex',
        'claudeAgent',
        'codebuddy',
        'codebuddy_cn',
        'grok',
        'minimaxcode',
        'qoder',
        'qoder_cn',
      ],
    );
    assert.equal(getOrcaPlatformSpec('minimaxcode').orcaAgentId, 'minimax-code');
    assert.equal(getOrcaPlatformSpec('qoder_cn').orcaAgentId, 'qoder-cn');
    assert.equal(getOrcaPlatformSpec('claudeAgent').orcaAgentId, 'claude');
    assert.equal(getOrcaPlatformSpec('codebuddy').sharedSlotGroup, 'codebuddy');
    assert.equal(getOrcaPlatformSpec('codebuddy_cn').sharedSlotGroup, 'codebuddy');
  });

  it('restores saved platform order, ignoring removed platforms and duplicates', () => {
    assert.deepEqual(getOrderedOrcaPlatforms(null), ORCA_PLATFORM_SPECS);
    assert.deepEqual(getOrderedOrcaPlatforms('not-json'), ORCA_PLATFORM_SPECS);

    const custom = getOrderedOrcaPlatforms(
      JSON.stringify(['codex', 'workbuddy', 'qoder_cn', 'workbuddy_ai', 'unknown_legacy', 'codex']),
    );
    assert.equal(custom.length, ORCA_PLATFORM_SPECS.length);
    assert.deepEqual(new Set(custom), new Set(ORCA_PLATFORM_SPECS));
    assert.equal(custom[0].driver, 'codex');
    assert.equal(custom[1].driver, 'qoder_cn');
    assert.equal(custom[2].driver, 'antigravity');
  });

  it('filters already bound accounts while preserving switch target and Codex API Service', () => {
    const workspace = buildStubWorkspace();
    const availableForAdd = getAvailableOrcaAccounts(workspace, 'codex');
    assert.deepEqual(
      availableForAdd.map((a) => a.id),
      ['__api_service__', 'codex-acc-2'],
    );

    const availableForSwitch = getAvailableOrcaAccounts(workspace, 'codex', 'codex-acc-1');
    assert.deepEqual(
      availableForSwitch.map((a) => a.id),
      ['__api_service__', 'codex-acc-1', 'codex-acc-2'],
    );
  });
});
