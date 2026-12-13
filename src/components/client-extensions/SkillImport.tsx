import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { open } from '@tauri-apps/plugin-dialog';
import { Archive, Bookmark, ExternalLink, FolderOpen, Loader2, Search, X } from 'lucide-react';
import { openUrl } from '@tauri-apps/plugin-opener';
import * as api from '../../services/clientExtensionsService';
import type { SharedDialog } from './MatrixDialogs';
import { Dialog, IconButton } from './Elements';

const savedKey = 'cockpit.extensions.skillRepos';
const repoPattern = /^[a-z0-9_.-]+\/[a-z0-9_.-]+$/i;

export function repoName(input: string) {
  const value = input
    .trim()
    .replace(/^https:\/\/github\.com\//i, '')
    .replace(/\/$/, '')
    .replace(/\.git$/i, '');
  return repoPattern.test(value) && !value.split('/').some((s) => s === '.' || s === '..') ? value : '';
}

function favorites(): string[] {
  try {
    const data = JSON.parse(localStorage.getItem(savedKey) ?? 'null');
    if (Array.isArray(data)) return data.filter((r) => typeof r === 'string' && repoName(r) === r);
  } catch {
    /* The two starter repositories are not fetched until selected. */
  }
  return ['anthropics/skills', 'vercel-labs/agent-skills'];
}

type Tab = 'local' | 'market' | 'repos';
export function SkillImport({ busy, error, clearError, save, onClose }: SharedDialog) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>('local');
  const [query, setQuery] = useState('');
  const [repos, setRepos] = useState(favorites);
  const [results, setResults] = useState<api.RemoteSkill[] | null>(null);
  const [message, setMessage] = useState('');
  const [loading, setLoading] = useState(false);
  const seq = useRef(0);
  const field = useRef<HTMLInputElement>(null);
  const repo = tab === 'repos';
  const reset = () => {
    setMessage('');
    clearError();
  };
  const clear = () => {
    reset();
    seq.current++;
    setResults(null);
    setLoading(false);
  };
  const pick = async (folder: boolean) => {
    reset();
    try {
      const path = await open({
        multiple: false,
        directory: folder,
        filters: folder ? undefined : [{ name: 'ZIP', extensions: ['zip'] }],
      });
      if (typeof path === 'string' && (await save(() => api.importSkillPath(path), true))) onClose();
    } catch (e) {
      setMessage(String(e));
    }
  };
  const store = (list: string[]) => {
    reset();
    try {
      localStorage.setItem(savedKey, JSON.stringify(list));
      setRepos(list);
    } catch (e) {
      setMessage(String(e));
    }
  };
  const search = async (raw: string) => {
    clear();
    const value = repo ? repoName(raw) : raw.trim();
    if (!value) {
      field.current?.focus();
      setMessage(
        repo ? t('clientExtensions.matrix.repoHint') : t('clientExtensions.common.searchPlaceholder'),
      );
      return;
    }
    const id = seq.current;
    setLoading(true);
    try {
      const list = await api.searchSkills(value, repo);
      if (seq.current === id) setResults(list);
    } catch (e) {
      if (id === seq.current) setMessage(String(e));
    } finally {
      if (id === seq.current) setLoading(false);
    }
  };
  return (
    <Dialog
      title={t('clientExtensions.matrix.addSkill')}
      onClose={onClose}
      error={message || error}
      busy={busy || loading}
    >
      <div className="cx-tabs">
        {(['local', 'market', 'repos'] as const).map((k) => (
          <button
            key={k}
            type="button"
            aria-pressed={tab === k}
            onClick={() => {
              clear();
              setTab(k);
              setQuery('');
            }}
            disabled={busy}
          >
            {t(
              k === 'local'
                ? 'clientExtensions.matrix.local'
                : k === 'market'
                  ? 'clientExtensions.matrix.market'
                  : 'clientExtensions.matrix.repos',
            )}
          </button>
        ))}
      </div>
      {tab === 'local' ? (
        <>
          <div className="cx-fields">
            <button
              className="btn btn-secondary"
              type="button"
              disabled={busy}
              onClick={() => void pick(true)}
            >
              <FolderOpen size={16} />
              {t('clientExtensions.matrix.folder')}
            </button>
            <button
              className="btn btn-secondary"
              type="button"
              disabled={busy}
              onClick={() => void pick(false)}
            >
              <Archive size={16} />
              {t('clientExtensions.library.importZip')}
            </button>
          </div>
          <p className="cx-note">{t('clientExtensions.matrix.localHint')}</p>
        </>
      ) : (
        <>
          <form
            className="cx-import-row"
            onSubmit={(e) => {
              e.preventDefault();
              void search(query);
            }}
          >
            <input
              ref={field}
              className="cx-input"
              value={query}
              type="search"
              aria-label={t('common.search')}
              placeholder={repo ? 'anthropics/skills' : t('common.search') + ' · skills.sh'}
              onChange={(e) => {
                clear();
                setQuery(e.target.value);
              }}
            />
            {repo && (
              <IconButton
                label={t('common.add')}
                onClick={() => store([...repos, repoName(query)])}
                disabled={!repoName(query) || repos.includes(repoName(query)) || busy}
              >
                <Bookmark size={16} />
              </IconButton>
            )}
            <button type="submit" className="btn btn-primary" disabled={loading || busy}>
              {loading ? <Loader2 size={15} className="cx-spin" /> : <Search size={15} />}
              {t(repo ? 'common.open' : 'common.search')}
            </button>
          </form>
          {repo && (
            <div className="cx-import-row">
              {repos.map((r) => (
                <span className="cx-import-row" key={r}>
                  <button
                    type="button"
                    disabled={busy}
                    className="cx-text"
                    onClick={() => {
                      setQuery(r);
                      void search(r);
                    }}
                  >
                    <span className="cx-truncate" title={r}>
                      {r}
                    </span>
                  </button>
                  <IconButton
                    label={t('clientExtensions.common.remove') + ' · ' + r}
                    disabled={busy}
                    onClick={() => store(repos.filter((v) => v !== r))}
                  >
                    <X size={13} />
                  </IconButton>
                </span>
              ))}
            </div>
          )}
          <p className="cx-note">{t('clientExtensions.matrix.onlineHint')}</p>
          {results && (
            <div className="cx-import-list">
              {results.length === 0 && <p>{t('clientExtensions.common.noMatchingTitle')}</p>}
              {results.map((skill, i) => (
                <div className="cx-import-row" key={i}>
                  <div className="cx-wide">
                    <strong className="cx-truncate" title={skill.name}>
                      {skill.name}
                    </strong>
                    <small
                      className="cx-truncate"
                      title={skill.source + ' / ' + (skill.folder ?? skill.name)}
                    >
                      {skill.source}
                      {skill.folder ? ' · ' + skill.folder : ''}
                    </small>
                  </div>
                  <IconButton
                    label={t('common.open') + ' · GitHub'}
                    onClick={() => {
                      reset();
                      void openUrl('https://github.com/' + skill.source).catch((e) =>
                        setMessage(String(e)),
                      );
                    }}
                  >
                    <ExternalLink size={15} />
                  </IconButton>
                  <button
                    type="button"
                    className="btn btn-secondary"
                    disabled={busy}
                    onClick={async () => {
                      reset();
                      if (await save(() => api.installRemoteSkill(skill), true)) onClose();
                    }}
                  >
                    {t('clientExtensions.library.import')}
                  </button>
                </div>
              ))}
            </div>
          )}
        </>
      )}
      <p className="cx-note">{t('clientExtensions.library.saveOnly')}</p>
    </Dialog>
  );
}
