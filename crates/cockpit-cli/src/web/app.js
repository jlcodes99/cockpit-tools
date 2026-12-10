const $ = (selector) => document.querySelector(selector);
const names = { codex: 'Codex', cursor: 'Cursor', copilot: 'GitHub Copilot' };
const state = { token: '', platform: 'codex', accounts: [], activeAccountId: null, busy: false };
const maxBytes = 1024 * 1024;

function status(message, isError = false) {
  const element = $('#status');
  element.textContent = message;
  element.classList.toggle('error', isError);
  element.hidden = !message;
}

function showCodexCommand(command = '', account = '') {
  $('#codex-command').value = command;
  $('#codex-launch-help').textContent = command ? `Run this command on the Cockpit server to open the Codex instance for ${account}.` : '';
  $('#codex-launch').hidden = !command;
}

function disconnect() {
  state.token = '';
  state.accounts = [];
  state.activeAccountId = null;
  showCodexCommand();
  $('#accounts').replaceChildren();
  $('#workspace').hidden = true;
  $('#disconnect').hidden = true;
  $('#login').hidden = false;
  $('#token').value = '';
  $('#import-json').value = '';
  $('#import-file').value = '';
  $('#token').focus();
}

async function api(path, body) {
  const response = await fetch(`/api/accounts/${state.platform}${path}`, {
    method: body === undefined ? 'GET' : 'POST',
    headers: { Authorization: `Bearer ${state.token}`, ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) },
    body,
    cache: 'no-store',
    credentials: 'omit',
    signal: AbortSignal.timeout(180_000),
  });
  const data = await response.json();
  if (response.status === 401) disconnect();
  if (!response.ok) throw new Error(data.error || `Request failed (${response.status})`);
  return data;
}

async function run(operation) {
  if (state.busy) return;
  state.busy = true;
  document.body.setAttribute('aria-busy', 'true');
  for (const control of document.querySelectorAll('button, input, textarea')) control.disabled = true;
  status('Working…');
  try {
    await operation();
  } catch (error) {
    status(error instanceof Error ? error.message : String(error), true);
  } finally {
    state.busy = false;
    document.body.removeAttribute('aria-busy');
    for (const control of document.querySelectorAll('button, input, textarea')) control.disabled = false;
  }
}

function render() {
  const query = $('#search').value.trim().toLowerCase();
  const visible = state.accounts.filter((a) => `${a.email} ${a.id} ${a.tags.join(' ')}`.toLowerCase().includes(query));
  $('#count').textContent = String(state.accounts.length);
  const list = $('#accounts');
  list.replaceChildren();
  if (!visible.length) {
    const empty = document.createElement('p');
    empty.className = 'empty';
    empty.textContent = query ? 'No accounts match your search.' : `No ${names[state.platform]} accounts yet. Import an account to get started.`;
    list.append(empty);
  }
  for (const account of visible) {
    const row = $('#account-template').content.cloneNode(true);
    const active = account.id === state.activeAccountId;
    row.querySelector('h3').textContent = account.email;
    row.querySelector('.account-id').textContent = account.id;
    row.querySelector('.plan').textContent = account.plan || 'Account';
    row.querySelector('.active-account').hidden = !active;
    row.querySelector('.tags').textContent = account.tags.join(' · ');
    for (const quota of account.quotas) {
      const metric = document.createElement('div');
      const label = document.createElement('span');
      const meter = document.createElement('meter');
      const remaining = Math.round(quota.remaining_percent);
      label.textContent = `${quota.label} · ${remaining}% remaining`;
      meter.min = 0;
      meter.max = 100;
      meter.value = remaining;
      meter.setAttribute('aria-label', label.textContent);
      metric.append(label, meter);
      row.querySelector('.quotas').append(metric);
    }
    row.querySelector('.updated').textContent = account.updated_at
      ? `Updated ${new Date(account.updated_at * 1000).toLocaleString()}`
      : 'Quota has not been refreshed';
    const cliButton = row.querySelector('[data-action="cli-command"]');
    if (state.platform === 'codex') {
      cliButton.hidden = false;
      cliButton.addEventListener('click', () => void run(async () => {
        showCodexCommand();
        const result = await api(`/${encodeURIComponent(account.id)}/cli-command`, '{}');
        showCodexCommand(result.launch_command, account.email);
        $('#codex-launch').scrollIntoView({ block: 'nearest' });
        status('Codex instance is ready.');
      }));
    }
    for (const button of row.querySelectorAll('[data-action="refresh"], [data-action="switch"]')) {
      const action = button.dataset.action;
      const switching = action === 'switch';
      if (switching && (active || state.platform === 'copilot')) {
        button.hidden = true;
        continue;
      }
      button.addEventListener('click', () => {
        if (switching && !window.confirm(`Switch the default ${names[state.platform]} profile on the server to ${account.email}?`)) return;
        void run(async () => {
          await api(`/${encodeURIComponent(account.id)}/${action}`, '{}');
          try {
            await load();
          } catch (error) {
            if (!switching) throw error;
            state.activeAccountId = null;
            render();
            status(state.token
              ? 'Default account updated on the server. Reload the list to verify the active account.'
              : 'Default account updated on the server. Reconnect to verify the active account.');
            return;
          }
          status(switching ? 'Default account updated on the server.' : 'Quota refreshed.');
        });
      });
    }
    list.append(row);
  }
}

async function load() {
  const data = await api('');
  state.accounts = data.accounts;
  state.activeAccountId = data.active_account_id;
  showCodexCommand();
  $('#warning').textContent = data.warning || '';
  $('#warning').hidden = !data.warning;
  render();
}

$('#connect-form').addEventListener('submit', (event) => {
  event.preventDefault();
  void run(async () => {
    state.token = $('#token').value.trim();
    await load();
    $('#token').value = '';
    $('#login').hidden = true;
    $('#workspace').hidden = false;
    $('#disconnect').hidden = false;
    status('Connected to your server.');
  });
});

$('#disconnect').addEventListener('click', () => { disconnect(); status('Disconnected.'); });
$('#copy-command').addEventListener('click', async () => {
  const command = $('#codex-command');
  try {
    await navigator.clipboard.writeText(command.value);
    status('Command copied.');
  } catch {
    command.focus();
    command.select();
    status('Command selected. Use your keyboard shortcut to copy it.');
  }
});
$('#search').addEventListener('input', render);
$('#reload').addEventListener('click', () => void run(async () => { await load(); status('Account list updated.'); }));
for (const button of document.querySelectorAll('[data-platform]')) {
  button.addEventListener('click', () => void run(async () => {
    state.platform = button.dataset.platform;
    state.accounts = [];
    state.activeAccountId = null;
    showCodexCommand();
    $('#search').value = '';
    $('#import-json').value = '';
    $('#import-file').value = '';
    for (const tab of document.querySelectorAll('[data-platform]')) tab.setAttribute('aria-pressed', String(tab === button));
    render();
    await load();
    status('');
  }));
}
$('#import-file').addEventListener('change', () => void run(async () => {
  const file = $('#import-file').files[0];
  if (!file) { status(''); return; }
  if (file.size > maxBytes) throw new Error('File exceeds the 1 MiB limit.');
  $('#import-json').value = await file.text();
  status('File ready to import.');
}));
$('#import-form').addEventListener('submit', (event) => {
  event.preventDefault();
  void run(async () => {
    const body = $('#import-json').value;
    if (new TextEncoder().encode(body).length > maxBytes) throw new Error('Import exceeds the 1 MiB limit.');
    JSON.parse(body);
    const result = await api('/import', body);
    $('#import-json').value = '';
    $('#import-file').value = '';
    await load();
    status(`Imported ${result.imported} account${result.imported === 1 ? '' : 's'}.`);
  });
});
