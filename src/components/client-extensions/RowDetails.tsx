import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { BookOpen, ChevronDown, Copy, FileText, FolderInput, Pencil, Send, Trash2 } from 'lucide-react';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import type { McpServerSpec, SkillDetail } from '../../types/clientExtensions';
import { COCKPIT_LIBRARY_SOURCE } from '../../types/clientExtensions';
import * as api from '../../services/clientExtensionsService';
import { defaultSource, sourceSpec, type Column, type Row, type Target } from './matrix';
import { IconButton, SourcePicker } from './Elements';
import type { EditorState } from './McpEditor';
import type { Save } from './useInventory';

function SkillDocument({ id, source, builtin }: { id: string; source: string; builtin: boolean }) {
  const { t } = useTranslation();
  const [detail, setDetail] = useState<SkillDetail | null>(null);
  const [error, setError] = useState('');
  const [refresh, setRefresh] = useState(0);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    let live = true;
    const timeout = setTimeout(() => {
      if (live) {
        setError(t('common.automation.responseTimeout'));
        live = false;
      }
    }, 15000);
    api
      .getSkillDetail(id, builtin && source === COCKPIT_LIBRARY_SOURCE ? null : source)
      .then((next) => {
        if (live) setDetail(next);
      })
      .catch((err) => {
        if (live) setError(String(err));
      })
      .finally(() => clearTimeout(timeout));
    return () => {
      live = false;
      clearTimeout(timeout);
    };
  }, [id, source, builtin, refresh, t]);
  if (error)
    return (
      <div className="cx-error" role="alert">
        <span>{error}</span>
        <button
          className="cx-text"
          onClick={() => {
            setError('');
            setRefresh((n) => n + 1);
          }}
        >
          {t('common.retry')}
        </button>
      </div>
    );
  if (!detail) return <div role="status">{t('common.loading')}</div>;
  return (
    <div className="cx-document">
      <div className="cx-split">
        <strong>SKILL.md</strong>
        <button
          className="cx-text"
          onClick={() =>
            void writeText(detail.skillMdContent)
              .then(() => setCopied(true))
              .catch((e) => setError(String(e)))
          }
        >
          <Copy size={14} />
          {t(copied ? 'common.copied' : 'common.copy')}
        </button>
      </div>
      <pre>{detail.skillMdContent}</pre>
      <details>
        <summary>
          <ChevronDown size={14} />
          {t('clientExtensions.skills.detailFilesLabel')} · {detail.files.length}
        </summary>
        <ul>
          {detail.files.map((file) => (
            <li key={file} title={file} className="cx-truncate">
              {file}
            </li>
          ))}
        </ul>
      </details>
    </div>
  );
}

function McpPreview({ spec }: { spec: McpServerSpec }) {
  const { t } = useTranslation();
  let address = spec.command ?? '';
  if (spec.url) {
    try {
      address = new URL(spec.url).origin;
    } catch {
      address = '••••••••';
    }
  }
  const keys = Array.from(new Set([...Object.keys(spec.env), ...Object.keys(spec.headers)]));
  return (
    <div className="cx-overview">
      <code className="cx-truncate" title={address}>
        {spec.transport.toUpperCase()} · {address}
      </code>
      {keys.length > 0 && (
        <span className="cx-truncate" title={keys.join(', ')}>
          {keys.join(', ')} · ••••
        </span>
      )}
      {spec.args.length > 0 && (
        <small>
          {t('clientExtensions.mcp.fieldArgs')} · {spec.args.length}
        </small>
      )}
    </div>
  );
}

export function RowDetails({
  row,
  columns,
  targets,
  busy,
  save,
  edit,
  sync,
  removeLibrary,
}: {
  row: Row;
  columns: Column[];
  targets: Target[];
  busy: boolean;
  save: Save;
  edit: (editor: EditorState) => void;
  sync: (source: string) => void;
  removeLibrary: () => void;
}) {
  const { t } = useTranslation();
  const [choice, setChoice] = useState('');
  const [showDoc, setShowDoc] = useState(false);
  const source =
    (choice === COCKPIT_LIBRARY_SOURCE && row.entry.inLibrary) || row.sites.has(choice)
      ? choice
      : defaultSource(row);
  const library = source === COCKPIT_LIBRARY_SOURCE;
  const spec = sourceSpec(row, source);
  const site = row.sites.get(source);
  const importSource = () =>
    save(() =>
      spec
        ? api.saveMcpLibrary({ serverId: row.id, spec, create: true })
        : api.importSkill(row.id, source),
    );
  const mcp = 'serverId' in row.entry;
  return (
    <div className="cx-detail">
      <div className="cx-detail-controls">
        <span className="cx-source">{t('clientExtensions.skills.sourceTargetLabel')}</span>
        <SourcePicker
          value={source}
          onChange={setChoice}
          row={row}
          columns={columns}
          targets={targets}
          disabled={busy}
        />
        {spec ? (
          <McpPreview spec={spec} />
        ) : (
          <span className="cx-truncate cx-wide" title={row.entry.description ?? ''}>
            {row.entry.description}
          </span>
        )}
      </div>
      <div className="cx-detail-controls">
        <span
          className="cx-wide cx-path cx-truncate"
          title={site && 'skillPath' in site ? site.skillPath : (row.entry.description ?? '')}
        >
          {library
            ? t(
                row.entry.isBuiltin
                  ? 'clientExtensions.common.builtin'
                  : 'clientExtensions.library.title',
              )
            : site && 'skillPath' in site
              ? site.skillPath
              : targets.find((a) => a.targetId === source)?.mcpConfigPath}
        </span>
        {!mcp && (
          <button className="cx-text" type="button" onClick={() => setShowDoc((v) => !v)}>
            <FileText size={15} />
            {t(showDoc ? 'common.collapse' : 'clientExtensions.skills.viewDetail')}
          </button>
        )}
        {spec && !(library && row.entry.isBuiltin) && (
          <button
            type="button"
            className="cx-text"
            disabled={busy}
            onClick={() =>
              edit({ name: row.id, spec, create: false, targetId: library ? undefined : source })
            }
          >
            <Pencil size={14} />
            {t('common.edit')}
          </button>
        )}
        {!row.entry.inLibrary && (
          <button type="button" className="cx-text" disabled={busy} onClick={() => void importSource()}>
            <FolderInput size={15} />
            {t('clientExtensions.library.import')}
          </button>
        )}
        <button type="button" className="cx-text" disabled={busy} onClick={() => sync(source)}>
          <Send size={14} />
          {t('clientExtensions.common.sync')}
        </button>
        {row.entry.inLibrary && !row.entry.isBuiltin && library && (
          <IconButton
            label={t('clientExtensions.library.remove')}
            disabled={busy}
            onClick={removeLibrary}
          >
            <Trash2 size={15} />
          </IconButton>
        )}
      </div>
      {!mcp && showDoc && (
        <SkillDocument key={source} id={row.id} source={source} builtin={row.entry.isBuiltin} />
      )}
      {row.differs && (
        <p className="cx-note">
          <BookOpen size={13} />
          {t('clientExtensions.mcp.conflictHint')}
        </p>
      )}
    </div>
  );
}
