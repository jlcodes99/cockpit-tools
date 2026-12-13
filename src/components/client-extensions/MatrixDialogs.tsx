import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pin, PinOff, Trash2 } from 'lucide-react';
import * as api from '../../services/clientExtensionsService';
import {
  CheckBox,
  Dialog,
  IconButton,
  PlatformIcon,
  SourcePicker,
  targetName,
  targetPath,
} from './Elements';
import {
  buildPlan,
  defaultSource,
  expandImpact,
  needsSource,
  physicalGroups,
  type Column,
  type ColumnsLayout,
  type Kind,
  type Row,
  type Target,
} from './matrix';
import type { Save } from './useInventory';

export interface SharedDialog {
  kind: Kind;
  columns: Column[];
  targets: Target[];
  onClose: () => void;
  save: Save;
  busy: boolean;
  error: string;
  clearError: () => void;
}

export function PlatformLayout({
  columns,
  layout,
  onSave,
  onClose,
}: {
  columns: Column[];
  layout: ColumnsLayout;
  onSave: (config: ColumnsLayout) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [hidden, setHidden] = useState(layout.hidden);
  const [pinned, setPinned] = useState(layout.pinned);
  const [error, setError] = useState('');
  const toggle = (items: string[], key: string) =>
    items.includes(key) ? items.filter((id) => id !== key) : [...items, key];
  return (
    <Dialog
      title={t('clientExtensions.matrix.columns')}
      onClose={onClose}
      small
      error={error}
      footer={
        <button
          className="btn btn-primary"
          onClick={() => {
            try {
              onSave({ hidden, pinned });
            } catch (e) {
              setError(String(e));
            }
          }}
        >
          {t('common.save')}
        </button>
      }
    >
      <p className="cx-note">{t('clientExtensions.matrix.sidebarOrder')}</p>
      <div className="cx-list">
        {columns.map((col) => {
          const isPinned = pinned.includes(col.key),
            visible = !hidden.includes(col.key);
          return (
            <div key={col.key} className="cx-config-line">
              <CheckBox
                checked={visible}
                title={col.title}
                onClick={() => {
                  setError('');
                  setHidden(toggle(hidden, col.key));
                  if (isPinned) setPinned(toggle(pinned, col.key));
                }}
              />
              <PlatformIcon name={col.key} />
              <span className="cx-wide cx-truncate" title={col.title}>
                {col.title}
              </span>
              {!col.detected && <small>{t('clientExtensions.common.notDetected')}</small>}
              <IconButton
                label={t(isPinned ? 'clientExtensions.matrix.unpin' : 'clientExtensions.matrix.pin')}
                pressed={isPinned}
                onClick={() => {
                  setError('');
                  const next = toggle(pinned, col.key);
                  setPinned(next);
                  setHidden(hidden.filter((k) => k !== col.key));
                }}
              >
                {isPinned ? <PinOff size={15} /> : <Pin size={15} />}
              </IconButton>
            </div>
          );
        })}
      </div>
    </Dialog>
  );
}

export function DestinationPicker({
  columns,
  kind,
  value,
  onChange,
  disabled,
}: {
  columns: Column[];
  kind: Kind;
  value: string[];
  onChange: (ids: string[]) => void;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  const items = columns
    .flatMap((c) => c.targets)
    .filter((a) => (kind === 'mcp' ? !a.mcpReadOnly : !a.skillsReadOnly));
  const groups = physicalGroups(items, kind);
  const [query, setQuery] = useState('');
  return (
    <div className="cx-field">
      <div className="cx-split">
        <span>
          {t('clientExtensions.mcp.syncTargets')} · {value.length}
        </span>
        <button
          className="cx-text"
          type="button"
          disabled={disabled}
          onClick={() =>
            onChange(
              value.length
                ? []
                : groups
                    .filter((g) => g.some((a) => a.detected) && !g[0].readError)
                    .map((g) => g[0].targetId),
            )
          }
        >
          {t(value.length ? 'common.clearAll' : 'clientExtensions.common.selectAllDetected')}
        </button>
      </div>
      {groups.length > 6 && (
        <input
          type="search"
          className="cx-input"
          aria-label={t('common.search')}
          placeholder={t('common.search')}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      )}
      <div className="cx-targets">
        {groups.map((group) => {
          const item = group[0];
          const name = group.map((t) => targetName(t, columns)).join(' / ');
          const path = targetPath(item, kind);
          if (query.trim() && !name.toLowerCase().includes(query.trim().toLowerCase())) return null;
          const checked = group.some((s) => value.includes(s.targetId));
          return (
            <button
              type="button"
              key={item.targetId}
              className="cx-target"
              role="checkbox"
              aria-checked={checked}
              title={name + ' · ' + (item.readError || path)}
              disabled={disabled || !!item.readError}
              onClick={() =>
                onChange(
                  checked
                    ? value.filter((id) => !group.some((a) => a.targetId === id))
                    : [...value, item.targetId],
                )
              }
            >
              <PlatformIcon name={item.platformKey} />
              <span className="cx-wide">
                <span className="cx-truncate">{name}</span>
                <small className="cx-truncate">
                  {item.readError
                    ? t('common.failed')
                    : group.length > 1
                      ? t('clientExtensions.skills.sharedGroupBadge', { count: group.length })
                      : item.detected
                        ? path
                        : t('clientExtensions.common.notDetected')}
                </small>
              </span>
              <span className="cx-choice-mark" aria-hidden="true" />
            </button>
          );
        })}
      </div>
    </div>
  );
}

export interface DeployState {
  rows: Row[];
  initial: Target[];
  replace: boolean;
  source?: string;
}
export function DeployDialog({
  kind,
  columns,
  targets,
  onClose,
  busy,
  save,
  error,
  clearError,
  plan,
  onApplied,
}: SharedDialog & { plan: DeployState; onApplied: () => void }) {
  const { t } = useTranslation();
  const { rows, replace } = plan;
  const [ids, setIds] = useState(plan.initial.map((t) => t.targetId));
  const [choices, setChoices] = useState(() => new Map(plan.source ? [[rows[0].id, plan.source]] : []));
  const destination = targets.filter((t) => ids.includes(t.targetId));
  const action = replace
    ? t('clientExtensions.common.sync')
    : kind === 'mcp'
      ? t('common.enable')
      : t('clientExtensions.matrix.install');
  const batch = buildPlan(rows, destination, choices, replace);
  const submit = async () => {
    if (await save(() => (kind === 'mcp' ? api.syncMcp(batch.mcp) : api.syncSkill(batch.skills)), true))
      onApplied();
  };
  const sources = rows.filter(
    (r) => (replace || r.differs) && (replace || needsSource(r, destination, false)),
  );
  return (
    <Dialog
      title={
        action +
        ' · ' +
        (rows.length === 1
          ? rows[0].title
          : t('clientExtensions.matrix.selected', { count: rows.length }))
      }
      onClose={onClose}
      busy={busy}
      error={error}
      footer={
        <button
          className="btn btn-primary"
          type="button"
          disabled={busy || !batch.changes || batch.missing.length > 0}
          onClick={() => void submit()}
        >
          {action} · {batch.changes}
        </button>
      }
    >
      {rows.length > 1 && <div className="cx-list-summary">{rows.map((r) => r.title).join(' · ')}</div>}
      {!!sources.length && (
        <div className="cx-fields">
          {sources.map((r) => (
            <div key={r.id} className="cx-field">
              <span title={r.title} className="cx-truncate">
                {r.title} · {t('clientExtensions.skills.sourceTargetLabel')}
              </span>
              <SourcePicker
                row={r}
                columns={columns}
                targets={targets}
                disabled={busy}
                value={choices.get(r.id) ?? (r.differs ? '' : defaultSource(r))}
                onChange={(id) => {
                  clearError();
                  setChoices(new Map(choices).set(r.id, id));
                }}
              />
            </div>
          ))}
        </div>
      )}
      {batch.unavailable && (
        <div className="cx-amber">{t('clientExtensions.mcp.builtinUnavailableHint')}</div>
      )}
      <DestinationPicker
        kind={kind}
        columns={columns}
        value={ids}
        disabled={busy}
        onChange={(ids) => {
          clearError();
          setIds(ids);
        }}
      />
      {batch.shared.map((target) => (
        <div className="cx-amber" key={target.targetId}>
          {t('clientExtensions.skills.sharedImpactHint', {
            targets: expandImpact(target, targets, kind)
              .map((t) => targetName(t, columns))
              .join(' / '),
          })}
        </div>
      ))}
      {!!batch.overwrites && (
        <div className="cx-amber">
          {t('clientExtensions.matrix.replace', { count: batch.overwrites })}
        </div>
      )}
      {!batch.unavailable && !batch.changes && ids.length > 0 && (
        <p className="cx-note">{t('clientExtensions.matrix.applied')}</p>
      )}
      {kind === 'mcp' && <p className="cx-note">{t('clientExtensions.matrix.syncNote')}</p>}
    </Dialog>
  );
}

export function RemoveDialog({
  kind,
  columns,
  targets,
  busy,
  onClose,
  save,
  error,
  row,
  site,
}: SharedDialog & { row: Row; site: Target | null }) {
  const { t } = useTranslation();
  const affected = useMemo(() => (site ? expandImpact(site, targets, kind) : []), [site, targets, kind]);
  const title = t(
    !site
      ? 'clientExtensions.library.remove'
      : kind === 'mcp'
        ? 'clientExtensions.mcp.removeModalTitle'
        : 'clientExtensions.skills.removeModalTitle',
  );
  const submit = async () => {
    const run = () =>
      kind === 'mcp'
        ? site
          ? api.removeMcp({ serverId: row.id, targetIds: [site.targetId] })
          : api.removeMcpLibrary(row.id)
        : site
          ? api.removeSkill({ skillId: row.id, targetIds: [site.targetId] })
          : api.removeSkillLibrary(row.id);
    if (await save(run, true)) onClose();
  };
  return (
    <Dialog
      title={title}
      small
      onClose={onClose}
      error={error}
      busy={busy}
      footer={
        <button className="btn btn-danger" disabled={busy} type="button" onClick={() => void submit()}>
          <Trash2 size={15} />
          {t('clientExtensions.common.confirmRemove')}
        </button>
      }
    >
      {site ? (
        <>
          <strong>{row.title}</strong>
          <p>
            {t(
              kind === 'mcp'
                ? 'clientExtensions.mcp.removeModalDesc'
                : 'clientExtensions.skills.removeModalDesc',
            )}
          </p>
          {affected.map((a) => (
            <div className="cx-config-line" key={a.targetId}>
              <PlatformIcon name={a.platformKey} />
              <span className="cx-wide">{targetName(a, columns)}</span>
            </div>
          ))}
          <p className="cx-path">{targetPath(site, kind)}</p>
          {affected.length > 1 && (
            <p className="cx-amber">{t('clientExtensions.skills.sharedBoundaryNote')}</p>
          )}
        </>
      ) : (
        <p>{t('clientExtensions.library.removeDescription', { name: row.title })}</p>
      )}
    </Dialog>
  );
}
