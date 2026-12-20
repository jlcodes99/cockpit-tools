import { invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import {
  isMainWindowContentVisible,
  subscribeMainWindowContentVisibility,
} from '../../utils/mainWindowContentVisibility';

const fields = [
  ['thresholdMib', '开始排队的大小', 'Queue threshold', 8, 128, 'MiB'],
  ['maxParallel', '并发上限', 'Parallel uploads', 1, 6, ''],
  ['waitSeconds', '最长排队时间', 'Queue timeout', 30, 900, 's'],
  ['recoverySeconds', '大请求故障恢复时长', 'Recovery window', 30, 120, 's'],
] as const;

type Key = typeof fields[number][0];
type Settings = { enabled: boolean } & Record<Key, number>;
type Draft = { enabled: boolean } & Record<Key, string>;
interface Status {
  settings: Settings;
  active: number;
  preparing: number;
  waiting: number;
  waitingBytes: number;
  waitingLimitBytes: number;
  waitingLimit: number;
  preOutputBytes: number;
  preOutputWatermark: number;
  rejected: number;
  limit: number;
  admitted: number;
  timedOut: number;
}

function toDraft(settings: Settings): Draft {
  return {
    enabled: settings.enabled,
    thresholdMib: String(settings.thresholdMib),
    maxParallel: String(settings.maxParallel),
    waitSeconds: String(settings.waitSeconds),
    recoverySeconds: String(settings.recoverySeconds),
  };
}

const defaults = toDraft({ enabled: true, thresholdMib: 20, maxParallel: 3, waitSeconds: 300, recoverySeconds: 60 });

export function CodexLargeUploadQueue({ active }: { active: boolean }) {
  const { i18n } = useTranslation();
  const zh = (i18n.resolvedLanguage || i18n.language || 'en').toLowerCase().startsWith('zh');
  const label = (cn: string, en: string) => zh ? cn : en;
  const card = useRef<HTMLDetailsElement>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [readFailed, setReadFailed] = useState(false);
  const [retry, setRetry] = useState(0);
  // Keep a complete edit snapshot separate from live counters and server settings.
  const [draft, setDraft] = useState<Draft | null>(null);
  const [saveState, setSaveState] = useState<'idle' | 'saving' | 'failed' | 'saved'>('idle');
  const saving = saveState === 'saving';
  const revision = useRef(0);

  useEffect(() => {
    if (!active || saving || !card.current || !isTauri()) return;
    let stopped = false;
    let inView = typeof IntersectionObserver === 'undefined';
    let pending = false;
    let timer: number | undefined;
    const version = revision.current;
    const visible = () => !stopped && version === revision.current && inView && isMainWindowContentVisible();

    async function refresh() {
      if (pending || !visible()) return;
      pending = true;
      try {
        const next = await invoke<Status>('codex_large_upload_status');
        if (!next?.settings) throw new Error('Missing queue settings');
        if (visible()) {
          setStatus(next);
          setReadFailed(false);
        }
      } catch {
        if (visible()) setReadFailed(true);
      } finally {
        pending = false;
        if (visible()) timer = window.setTimeout(refresh, 5_000);
      }
    }

    function syncVisibility() {
      window.clearTimeout(timer);
      if (visible()) void refresh();
    }
    const observer = inView ? null : new IntersectionObserver(([entry]) => {
      inView = entry.isIntersecting;
      syncVisibility();
    });
    observer?.observe(card.current);
    const unsubscribe = subscribeMainWindowContentVisibility(syncVisibility);
    syncVisibility();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      observer?.disconnect();
      unsubscribe();
    };
  }, [active, saving, retry]);

  if (!isTauri()) return null;
  const values = draft ?? (status ? toDraft(status.settings) : null);
  const valid = values && fields.every(([key, , , min, max]) =>
    /^\d+$/.test(values[key]) && Number(values[key]) >= min && Number(values[key]) <= max,
  );
  const dirty = draft && status && (draft.enabled !== status.settings.enabled ||
    fields.some(([key]) => Number(draft[key]) !== status.settings[key]));

  function edit(next: Draft | null) {
    setDraft(next);
    setSaveState('idle');
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft || !valid || !dirty || saving || !active) return;
    // A status read that started before the save must never replace its result.
    revision.current++;
    setSaveState('saving');
    const settings: Settings = {
      enabled: draft.enabled,
      thresholdMib: Number(draft.thresholdMib),
      maxParallel: Number(draft.maxParallel),
      waitSeconds: Number(draft.waitSeconds),
      recoverySeconds: Number(draft.recoverySeconds),
    };
    try {
      const next = await invoke<Status>('codex_large_upload_update', { settings });
      if (!next?.settings) throw new Error('Missing queue settings');
      setStatus(next);
      setReadFailed(false);
      setDraft(null);
      setSaveState('saved');
    } catch {
      setSaveState('failed');
    } finally {
      setRetry(n => n + 1);
    }
  }

  return (
    <details ref={card} style={{
      marginTop: 16, padding: 12, border: '1px solid var(--codex-api-border)',
      borderRadius: 'var(--radius-md)', background: 'var(--bg-secondary)', minWidth: 0,
    }}>
      <summary style={{ cursor: 'pointer', fontSize: 13, color: 'var(--text-primary)' }}>
        <strong>{label('本机大请求队列', 'Large uploads on this device')}</strong>
        {status && !readFailed && (
          <strong style={{ marginInlineStart: 8, fontSize: 12, color: status.settings.enabled ? 'var(--primary)' : 'var(--text-muted)' }}>
            {status.settings.enabled ? label('已启用', 'On') : label('已关闭', 'Off')}
          </strong>
        )}
        <span className="codex-api-service-panel-desc" style={{ display: 'block', fontVariantNumeric: 'tabular-nums' }}>
          {readFailed ? label('暂时无法读取本机队列状态', 'Local queue status unavailable')
            : status ? label(
              `准备中 ${status.preparing} · 上传中 ${status.active} · 排队 ${status.waiting} · 当前上传上限 ${status.limit}`,
              `${status.preparing} preparing · ${status.active} uploading · ${status.waiting} queued · Upload limit ${status.limit}`,
            ) : label('正在读取状态…', 'Loading status…')}
        </span>
      </summary>
      {status && !readFailed && (
        <p className="codex-api-service-panel-desc" style={{ marginBlock: 8, fontVariantNumeric: 'tabular-nums' }}>
          {label(
            `排队名额 ${status.waiting}/${status.waitingLimit} · 排队数据预算 ${Math.ceil(status.waitingBytes / 1048576)}/${status.waitingLimitBytes / 1048576} MiB`,
            `Queue slots ${status.waiting}/${status.waitingLimit} · Queued data budget ${Math.ceil(status.waitingBytes / 1048576)}/${status.waitingLimitBytes / 1048576} MiB`,
          )}
          <br />
          {status.waiting > 0 && status.preOutputBytes >= status.preOutputWatermark && (
            <>
              {label(
                '已有多条大请求正在等待输出。为减少内存占用，后面的大请求会稍后继续读取。小请求仍可发送。',
                'Large requests are awaiting output. New large uploads will resume as memory is released. Small requests can still proceed.',
              )}
              <br />
            </>
          )}
          {label(
            `本次启动以来，队满拒绝 ${status.rejected} 次，排队超时 ${status.timedOut} 次。这两项只统计本机排队情况。`,
            `Since startup, this local queue has rejected ${status.rejected} attempts at capacity and timed out ${status.timedOut} attempts.`,
          )}
        </p>
      )}
      <p className="codex-api-service-panel-desc" style={{ marginBlock: 10 }}>
        {label(
          '触发大小指开始排队的门槛。原生 HTTP Responses 请求（含 compact）解压后达到门槛时排队，轮到后继续读取，收到响应头即释放上传名额。单次请求仍受可用内存、超时和上游限制。故障恢复时长适用于达到 20 MiB 的请求，仍遵守更短的总时限和原有重试规则。单独保存后生效，无需重启。',
          'The threshold starts queueing. Native HTTP Responses requests, including compact, pause at the decoded threshold and resume when admitted. Upload slots are released at response headers. Available memory, timeouts and provider limits still apply. The recovery window applies from 20 MiB, subject to shorter deadlines and existing retry rules. Save separately, no restart needed.',
        )}
      </p>
      {readFailed && (
        <button type="button" className="btn btn-secondary btn-sm" disabled={saving} onClick={() => setRetry(n => n + 1)}>
          {label('重新读取', 'Retry')}
        </button>
      )}
      {values && (
        <form className="codex-api-service-config-list" onSubmit={submit}>
          <label>
            <span>{label('启用队列', 'Enable queue')}</span>
            <input type="checkbox" role="switch" disabled={saving} checked={values.enabled}
              onChange={e => edit({ ...values, enabled: e.target.checked })} />
          </label>
          {fields.map(([key, cn, en, min, max, unit]) => (
            <label key={key} style={{ gridTemplateColumns: 'minmax(0, 1fr) minmax(72px, 0.65fr)' }}>
              <span>
                {label(cn, en)}
                <small className="codex-api-service-field-hint" style={{ display: 'block', fontWeight: 400 }}>
                  {min}–{max} {unit === 's' ? label('秒', 's') : unit}
                </small>
              </span>
              <input type="number" required min={min} max={max} step={1} disabled={saving}
                value={values[key]} onChange={e => edit({ ...values, [key]: e.target.value })} />
            </label>
          ))}
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, alignItems: 'center' }}>
            <button type="submit" className="btn btn-primary btn-sm" disabled={!active || saving || !dirty || !valid}>
              {saving ? label('保存中…', 'Saving…') : label('保存队列设置', 'Save queue')}
            </button>
            <button type="button" className="btn btn-secondary btn-sm" disabled={saving} onClick={() => edit(defaults)}>
              {label('恢复默认值', 'Use defaults')}
            </button>
            {draft && <button type="button" className="btn btn-secondary btn-sm" disabled={saving} onClick={() => edit(null)}>
              {label('取消', 'Cancel')}
            </button>}
          </div>
          {!valid && <span role="alert" className="codex-api-service-field-hint">
            {label('请在标注范围内输入整数。', 'Enter whole numbers within the ranges shown.')}
          </span>}
          {saveState === 'failed' && <span role="alert" style={{ color: 'var(--danger)', fontSize: 12 }}>
            {label('保存失败，已保留修改，请重试。', 'Save failed. Your edits are preserved. Try again.')}
          </span>}
          {saveState === 'saved' && <span role="status" className="codex-api-service-field-hint">
            {label('已保存本机队列设置。', 'Local queue settings saved.')}
          </span>}
        </form>
      )}
    </details>
  );
}
