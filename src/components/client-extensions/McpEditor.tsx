import { useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Eye, EyeOff } from 'lucide-react';
import * as api from '../../services/clientExtensionsService';
import type { McpServerSpec } from '../../types/clientExtensions';
import { Dialog, IconButton } from './Elements';
import { DestinationPicker, type SharedDialog } from './MatrixDialogs';
import { buildSpec, editValues, parseMcpJson, type FormValues } from './mcpForm';

export interface EditorState {
  name?: string;
  spec?: McpServerSpec;
  targetId?: string;
  create: boolean;
}

export function McpEditor({
  columns,
  targets,
  editor,
  busy,
  save,
  onClose,
  error,
  clearError,
}: SharedDialog & { editor: EditorState }) {
  const { t } = useTranslation();
  const form = useRef<HTMLFormElement>(null);
  const [name, setName] = useState(editor.name ?? '');
  const [fields, setFields] = useState(() => editValues(editor.spec));
  const [show, setShow] = useState(!editor.spec);
  const [json, setJson] = useState<string | null>(null);
  const [invalid, setInvalid] = useState<{ key: string; message: string } | null>(null);
  const [ids, setIds] = useState<string[]>([]);
  const [created, setCreated] = useState(false);
  const local = fields.transport === 'stdio';
  const current = targets.find((a) => a.targetId === editor.targetId);
  const reset = () => {
    setInvalid(null);
    clearError();
  };
  const change = (patch: Partial<FormValues>) => {
    reset();
    setFields((prev) => ({ ...prev, ...patch }));
  };
  const fail = (key: string, message: string) => {
    setInvalid({ key, message });
    const field = form.current?.querySelector<HTMLElement>('[name="' + key + '"]');
    field?.focus();
    field?.scrollIntoView({ block: 'nearest' });
  };
  const submit = async () => {
    reset();
    if (json !== null) {
      const result = parseMcpJson(json);
      if (!result) return fail('json', t('clientExtensions.matrix.badJson'));
      setName(result.name || name);
      setFields(editValues(result.spec));
      setJson(null);
      setShow(false);
      return;
    }
    const serverId = name.trim();
    if (!serverId) return fail('name', t('clientExtensions.mcp.errorServerIdRequired'));
    const spec = buildSpec(fields, editor.spec);
    if (typeof spec === 'string')
      return fail(
        spec,
        t(
          spec === 'command'
            ? 'clientExtensions.mcp.errorCommandRequired'
            : spec === 'url'
              ? 'clientExtensions.mcp.errorUrlRequired'
              : 'clientExtensions.mcp.errorKeyValueFormat',
        ),
      );
    const ok = await save(async () => {
      if (editor.targetId) return api.syncMcp([{ serverId, spec, targetIds: [editor.targetId] }]);
      const result = await api.saveMcpLibrary({ serverId, spec, create: editor.create && !created });
      setCreated(true);
      return ids.length
        ? api.syncMcp([{ serverId, spec, fromLibrary: true, targetIds: ids, enableOnly: true }])
        : result;
    }, true);
    if (ok) onClose();
  };
  const hint = (key: string) =>
    invalid?.key === key && (
      <span role="alert" className="cx-field-error">
        {invalid.message}
      </span>
    );
  const input = (
    key: Exclude<keyof FormValues, 'transport'>,
    title: string,
    placeholder = '',
    multi = false,
    secret = false,
  ) => {
    const value = fields[key],
      hidden = secret && !show && !!value;
    const props = {
      name: key,
      placeholder: placeholder || undefined,
      value: hidden ? '••••••••' : value,
      readOnly: hidden,
      onChange: (e: { target: { value: string } }) => change({ [key]: e.target.value }),
      className: 'cx-input',
      spellCheck: false,
      'aria-invalid': invalid?.key === key,
    };
    return (
      <label className="cx-field">
        <span>{title}</span>
        {multi ? <textarea {...props} rows={3} /> : <input {...props} autoComplete="off" />}
        {hint(key)}
      </label>
    );
  };
  const title = editor.name
    ? t('common.edit') + ' · ' + editor.name
    : t('clientExtensions.mcp.addServer');
  return (
    <Dialog
      title={title}
      busy={busy}
      onClose={onClose}
      error={error}
      footer={
        <button form="cx-mcp-form" type="submit" disabled={busy} className="btn btn-primary">
          {json !== null
            ? t('common.preview')
            : editor.targetId
              ? t('common.save')
              : ids.length
                ? t('clientExtensions.matrix.saveEnable')
                : t('clientExtensions.library.save')}
        </button>
      }
    >
      <form
        id="cx-mcp-form"
        ref={form}
        className="cx-form"
        onSubmit={(e) => {
          e.preventDefault();
          if (!busy) void submit();
        }}
      >
        {!editor.name && !created && (
          <div className="cx-tabs">
            <button
              type="button"
              aria-pressed={json === null}
              onClick={() => {
                reset();
                setJson(null);
              }}
            >
              {t('clientExtensions.mcp.configSectionTitle')}
            </button>
            <button
              type="button"
              aria-pressed={json !== null}
              onClick={() => {
                reset();
                setJson('');
              }}
            >
              {t('clientExtensions.matrix.paste')}
            </button>
          </div>
        )}
        {json !== null ? (
          <label className="cx-field">
            <span>{t('clientExtensions.matrix.paste')}</span>
            <textarea
              className="cx-input cx-code"
              name="json"
              rows={10}
              spellCheck={false}
              value={json}
              aria-invalid={invalid?.key === 'json'}
              placeholder={'{"mcpServers":{"context7":{"url":"https://mcp.context7.com/mcp"}}}'}
              onChange={(e) => {
                reset();
                setJson(e.target.value);
              }}
            />
            {hint('json')}
          </label>
        ) : (
          <>
            <div className="cx-fields">
              <label className="cx-field">
                <span>{t('clientExtensions.mcp.fieldServerId')}</span>
                <input
                  name="name"
                  className="cx-input"
                  disabled={!!editor.name || created}
                  placeholder={t('clientExtensions.mcp.fieldServerIdPlaceholder')}
                  value={name}
                  aria-invalid={invalid?.key === 'name'}
                  onChange={(e) => {
                    reset();
                    setName(e.target.value);
                  }}
                />
                {hint('name')}
              </label>
              <div className="cx-field">
                <span>{t('clientExtensions.mcp.fieldTransport')}</span>
                <div className="cx-tabs">
                  {(['stdio', 'http', 'sse'] as const).map((transport) => (
                    <button
                      type="button"
                      key={transport}
                      aria-pressed={fields.transport === transport}
                      onClick={() => change({ transport })}
                    >
                      {transport.toUpperCase()}
                    </button>
                  ))}
                </div>
              </div>
            </div>
            <div className="cx-split">
              <strong>{current?.displayName ?? t('clientExtensions.library.title')}</strong>
              <IconButton
                label={t(
                  show ? 'clientExtensions.matrix.hideValues' : 'clientExtensions.matrix.showValues',
                )}
                onClick={() => setShow(!show)}
              >
                {show ? <EyeOff size={16} /> : <Eye size={16} />}
              </IconButton>
            </div>
            {local ? (
              <div className="cx-fields">
                {input(
                  'command',
                  t('clientExtensions.mcp.fieldCommand'),
                  t('clientExtensions.mcp.fieldCommandPlaceholder'),
                )}
                {input('cwd', t('clientExtensions.matrix.cwd'))}
                {input(
                  'args',
                  t('clientExtensions.mcp.fieldArgs'),
                  t('clientExtensions.mcp.fieldArgsPlaceholder'),
                  true,
                  true,
                )}
                {input(
                  'env',
                  t('clientExtensions.mcp.fieldEnv'),
                  t('clientExtensions.mcp.fieldEnvPlaceholder'),
                  true,
                  true,
                )}
              </div>
            ) : (
              <>
                {input(
                  'url',
                  t('clientExtensions.mcp.fieldUrl'),
                  t('clientExtensions.mcp.fieldUrlPlaceholder'),
                  false,
                  true,
                )}
                <div className="cx-fields">
                  {input(
                    'headers',
                    t('clientExtensions.mcp.fieldHeaders'),
                    t('clientExtensions.mcp.fieldHeadersPlaceholder'),
                    true,
                    true,
                  )}
                  {input(
                    'env',
                    t('clientExtensions.mcp.fieldEnv'),
                    t('clientExtensions.mcp.fieldEnvPlaceholder'),
                    true,
                    true,
                  )}
                </div>
                {fields.bearerTokenEnvVar && input('bearerTokenEnvVar', 'bearer_token_env_var')}
              </>
            )}
            {!editor.name && (
              <DestinationPicker
                kind="mcp"
                columns={columns}
                value={ids}
                onChange={(next) => {
                  reset();
                  setIds(next);
                }}
                disabled={busy}
              />
            )}
            <p className="cx-note">
              {current?.mcpConfigPath ?? t('clientExtensions.matrix.libraryNote')}
            </p>
          </>
        )}
      </form>
    </Dialog>
  );
}
