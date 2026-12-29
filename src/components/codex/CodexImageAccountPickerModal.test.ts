import assert from 'node:assert/strict';
import test from 'node:test';
import { isValidElement, type ReactNode } from 'react';
import { loadHookModule, settlePromises } from '../../../tests/helpers/reactHookHarness';
import * as codexImageAccounts from '../../utils/codexImageAccounts';

type AnyProps = Record<string, any> & { children?: ReactNode };

const TagFilter = (_props: AnyProps) => null;
const PlanFilter = (_props: AnyProps) => null;
const SortFilter = (_props: AnyProps) => null;
const AccountModelSelect = (_props: AnyProps) => null;

function account(id: string, extra: Record<string, unknown> = {}) {
  return {
    id,
    email: `${id}@example.com`,
    plan_type: 'plus',
    tags: [] as string[],
    created_at: 1,
    last_used: 1,
    tokens: { id_token: '', access_token: '' },
    ...extra,
  };
}

function allNodes(root: ReactNode): any[] {
  const nodes: any[] = [];
  const walk = (node: ReactNode) => {
    if (Array.isArray(node)) {
      node.forEach(walk);
      return;
    }
    if (!isValidElement(node)) return;
    const element = node as any;
    nodes.push(element);
    walk(element.props.children as ReactNode);
  };
  walk(root);
  return nodes;
}

function textOf(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(textOf).join('');
  if (!isValidElement(node)) return '';
  return textOf((node as any).props.children as ReactNode);
}

async function mount(accounts: any[], selectedIds: string[] = []) {
  const confirmed: Array<{ ids: string[]; models: Record<string, string> }> = [];
  const hooks = loadHookModule(new URL('./CodexImageAccountPickerModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/usePagination': {
      usePagination: ({ items }: { items: any[] }) => ({
        pageItems: items.slice(0, 10),
        currentPage: 1,
        pageSize: 10,
        totalItems: items.length,
        totalPages: 1,
        rangeStart: items.length ? 1 : 0,
        rangeEnd: items.length,
        pageSizeOptions: [10, 20, 50],
        canGoPrevious: false,
        canGoNext: false,
        setPageSize() {},
        goToPreviousPage() {},
        goToNextPage() {},
        setCurrentPage() {},
      }),
    },
    '../ModalErrorMessage': { ModalErrorMessage: () => null },
    '../MultiSelectFilterDropdown': { MultiSelectFilterDropdown: PlanFilter },
    '../AccountTagFilterDropdown': { AccountTagFilterDropdown: TagFilter },
    '../PaginationControls': { PaginationControls: () => null },
    '../SingleSelectDropdown': { SingleSelectDropdown: AccountModelSelect },
    '../SingleSelectFilterDropdown': { SingleSelectFilterDropdown: SortFilter },
    './useCodexImageModelCatalog': {
      useCodexImageModelCatalog: () => ({
        ready: true,
        deleted: [],
        syncError: null,
        retry() {},
      }),
    },
    '../../types/codex': {
      isCodexApiKeyAccount: (item: any) => item.auth_mode === 'apikey',
      getCodexSubscriptionPresentation: () => ({
        tone: '',
        titleText: '',
        valueText: '',
        detailText: '',
      }),
    },
    '../../presentation/platformAccountPresentation': {
      buildCodexAccountPresentation: (item: any) => ({
        displayName: item.email,
        planClass: '',
        planLabel: item.plan_type,
      }),
    },
    '../../utils/privacy': {
      isPrivacyModeEnabledByDefault: () => false,
      maskSensitiveValue: (value: string) => value,
    },
    '../../utils/codexImageAccounts': codexImageAccounts,
    './CodexOverviewAccountName': { CodexPinnedIndicator: () => null },
  });

  hooks.render(() => hooks.exports.CodexImageAccountPickerModal({
    accounts,
    selectedIds,
    selectedModels: {},
    imageGenerationModel: 'gpt-image-2.6',
    onCancel() {},
    onConfirm(ids: string[], models: Record<string, string>) {
      confirmed.push({ ids, models });
    },
  }));
  await settlePromises();
  const tree = () => hooks.flush();
  const rows = () => allNodes(tree())
    .filter((node) => typeof node.props?.['data-image-source-id'] === 'string')
    .map((node) => node.props['data-image-source-id'] as string);
  const tagFilter = () => allNodes(tree()).find((node) => node.type === TagFilter);
  const button = (matches: (props: AnyProps) => boolean) =>
    allNodes(tree()).find((node) => node.type === 'button' && matches(node.props));
  const click = async (node: any) => {
    assert.ok(node, 'expected node to exist');
    node.props.onClick();
    await settlePromises();
    hooks.flush();
  };
  return {
    hooks,
    confirmed,
    tree,
    rows,
    tagFilter,
    filterPlan: (plan: string) => allNodes(tree()).find(node => node.type === PlanFilter).props.onToggleValue(plan),
    search: (value: string) => allNodes(tree()).find(node => node.type === 'input' && node.props.type === 'text').props.onChange({ target: { value } }),
    button,
    click,
  };
}


test('pins sort first but still match the search, plan, tag and model filters', async () => {
  const view = await mount([
    account('a', { tags: ['img'] }),
    account('b', { tags: ['work'], pinned: true, plan_type: 'pro' }),
    account('free', { tags: ['img'], pinned: true, plan_type: 'free' }),
  ]);
  assert.deepEqual(view.rows(), ['b', 'a']);
  view.tagFilter().props.onToggleTag('img');
  assert.deepEqual(view.rows(), ['a']);
  view.tagFilter().props.onClear();
  view.filterPlan('plus');
  assert.deepEqual(view.rows(), ['a']);
  view.filterPlan('plus');
  view.search('IMG');
  assert.deepEqual(view.rows(), ['a']);
  view.hooks.unmount();
});

test('select all and tag toggles affect matching pages only and preserve hidden selections', async () => {
  const targets = Array.from({ length: 13 }, (_, i) => account('target-' + i, { tags: ['image'] }));
  const view = await mount([
    ...targets, account('pinned', { tags: ['image'], pinned: true }), account('old'),
  ], ['old']);
  view.search('target-');
  assert.equal(view.rows().length, 10);
  const tagButton = () => view.button(props => String(props.className).includes('codex-image-source-tag'));
  await view.click(tagButton());
  assert.equal(tagButton().props['aria-pressed'], true);
  const save = () => view.button(props => props.className === 'btn btn-primary');
  await view.click(save());
  const expected = ['old', ...targets.map(item => item.id)];
  assert.deepEqual([...view.confirmed[0].ids], expected);
  await view.click(tagButton());
  await view.click(save());
  assert.deepEqual([...view.confirmed[1].ids], ['old']);
  await view.click(view.button(props => textOf(props.children).startsWith('codex.deepSeek.start.pickerSelectAll')));
  await view.click(save());
  assert.deepEqual([...view.confirmed[2].ids], expected);
  view.hooks.unmount();
});
