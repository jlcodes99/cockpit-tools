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
  const pinWrites: Array<[string, boolean]> = [];
  const confirmed: Array<{ ids: string[]; models: Record<string, string> }> = [];
  const hooks = loadHookModule(new URL('./CodexImageAccountPickerModal.tsx', import.meta.url), {
    'react-i18next': { useTranslation: () => ({ t: (key: string) => key }) },
    '../../hooks/useModalFocusTrap': { useModalFocusTrap() {} },
    '../../hooks/useEscClose': { useEscCloseTopmost() {} },
    '../../hooks/usePagination': {
      usePagination: ({ items }: { items: any[] }) => ({
        pageItems: items,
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
    '../../stores/useCodexAccountStore': {
      useCodexAccountStore: (selector: (state: any) => any) => selector({
        updateAccountPinned: async (id: string, pinned: boolean) => {
          pinWrites.push([id, pinned]);
          return { id, pinned };
        },
      }),
    },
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
  const pinButton = (accountId: string) => {
    const row = allNodes(tree()).find(
      (node) => node.props?.['data-image-source-id'] === accountId,
    );
    return allNodes(row).find(
      (node) => node.type === 'button' && String(node.props.className).includes('codex-image-account-pin-btn'),
    );
  };
  const click = async (node: any) => {
    assert.ok(node, 'expected node to exist');
    node.props.onClick();
    await settlePromises();
    hooks.flush();
  };
  return {
    hooks,
    pinWrites,
    confirmed,
    tree,
    rows,
    tagFilter,
    button,
    pinButton,
    click,
  };
}

test('pinned image accounts stay visible across tag filters while others are filtered', async () => {
  const view = await mount([
    account('a', { tags: ['生图'], pinned: true }),
    account('b', { tags: ['生图'] }),
    account('c', { tags: ['常用'] }),
  ]);
  assert.deepEqual(view.rows(), ['a', 'b', 'c']);

  view.tagFilter().props.onToggleTag('生图');
  view.hooks.flush();
  assert.deepEqual(view.rows(), ['a', 'b']);

  view.tagFilter().props.onClear();
  view.tagFilter().props.onToggleTag('常用');
  view.hooks.flush();
  // Pinned account a stays visible even though it does not carry the 常用 tag.
  assert.deepEqual(view.rows(), ['a', 'c']);
});

test('select-all selects only accounts matching the active filters, including pinned matches', async () => {
  const view = await mount([
    account('a', { tags: ['生图'], pinned: true }),
    account('b', { tags: ['生图'] }),
    account('c', { tags: ['常用'] }),
  ]);
  view.tagFilter().props.onToggleTag('生图');
  view.hooks.flush();

  const selectAll = view.button((props) =>
    textOf(props.children) === 'codex.deepSeek.start.pickerSelectAll');
  assert.ok(selectAll);
  await view.click(selectAll);
  const save = view.button((props) =>
    String(props.className).includes('btn-primary'));
  await view.click(save);
  assert.deepEqual(view.confirmed[view.confirmed.length - 1]?.ids, ['a', 'b']);
});

test('quick tag selection toggles every eligible account carrying that tag', async () => {
  const view = await mount([
    account('a', { tags: ['生图'] }),
    account('b', { tags: ['生图'] }),
    account('c', { tags: ['常用'] }),
  ]);
  const tagPick = view.button((props) =>
    String(props.className).includes('codex-image-account-tag-pick')
    && textOf(props.children).includes('生图'));
  await view.click(tagPick);
  const save = view.button((props) =>
    String(props.className).includes('btn-primary'));
  await view.click(save);
  assert.deepEqual(view.confirmed[view.confirmed.length - 1]?.ids, ['a', 'b']);
});

test('pin toggle moves an account into the pinned section immediately and sends the desired value', async () => {
  const view = await mount([
    account('a', { last_used: 3 }),
    account('b', { last_used: 2 }),
    account('c', { last_used: 1 }),
  ]);
  await view.hooks.flush();
  await view.click(view.pinButton('c'));
  assert.deepEqual(view.pinWrites, [['c', true]]);
  assert.deepEqual(view.rows(), ['c', 'a', 'b']);
});
