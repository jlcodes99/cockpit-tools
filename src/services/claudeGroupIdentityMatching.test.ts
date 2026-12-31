import assert from 'node:assert/strict';
import test from 'node:test';
import {
  buildAccountRef,
  buildAccountRegistry,
  resolveAccountRef,
  scoreAccountRef,
} from './dataTransferService';

test('claude_manager group identity distinguishes two members in the same organization', () => {
  const memberA = {
    id: 'claude_a',
    email: 'alice@example.invalid',
    account_uuid: 'uuid-alice',
    organization_uuid: 'org-shared',
  };
  const memberB = {
    id: 'claude_b',
    email: 'bob@example.invalid',
    account_uuid: 'uuid-bob',
    organization_uuid: 'org-shared',
  };

  const refA = buildAccountRef('claude_manager', memberA)!;
  const refB = buildAccountRef('claude_manager', memberB)!;
  assert.ok(refA && refB);

  const both = buildAccountRegistry([['claude_manager', [memberA, memberB]]]);
  assert.equal(resolveAccountRef(refA, both), 'claude_a');
  assert.equal(resolveAccountRef(refB, both), 'claude_b');

  // If member A is missing locally, member B in the same org must NOT be matched.
  const onlyB = buildAccountRegistry([['claude_manager', [memberB]]]);
  assert.equal(scoreAccountRef(refA, memberB), 0);
  assert.equal(resolveAccountRef(refA, onlyB), null);

  // A shared organization alone can never identify an account.
  const orgOnlyRef = { platform: 'claude_manager' as const, organizationId: 'org-shared' };
  assert.equal(scoreAccountRef(orgOnlyRef, memberA), 0);
  assert.equal(scoreAccountRef(orgOnlyRef, memberB), 0);
  assert.equal(resolveAccountRef(orgOnlyRef, both), null);
  assert.equal(resolveAccountRef(orgOnlyRef, onlyB), null);

  // Email-only ref within a shared org still identifies the right member without matching the peer.
  const emailOnlyA = {
    platform: 'claude_manager' as const,
    email: 'alice@example.invalid',
    organizationId: 'org-shared',
  };
  assert.equal(resolveAccountRef(emailOnlyA, both), 'claude_a');
  assert.equal(resolveAccountRef(emailOnlyA, onlyB), null);
});
