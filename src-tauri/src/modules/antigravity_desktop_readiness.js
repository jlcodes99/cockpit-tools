async (expectedEmail) => {
  if (document.readyState === 'loading' || !document.querySelector('#root')?.childElementCount) {
    return 'loading';
  }
  try {
    const csrf = window.__APP_CONFIG__?.csrfToken || localStorage.getItem('agy_session_csrf_token');
    if (!csrf) return 'loading';
    const response = await fetch('/exa.language_server_pb.LanguageServerService/GetUserStatus', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'Connect-Protocol-Version': '1',
        'x-codeium-csrf-token': csrf,
      },
      body: '{}',
      signal: AbortSignal.timeout(3000),
    });
    if (response.status === 401 || response.status === 403) return 'unauthorized';
    if (!response.ok) return 'loading';
    const { userStatus } = await response.json();
    const email = userStatus?.email?.trim();
    if (!email) return 'unauthorized';
    return email.toLowerCase() === expectedEmail.trim().toLowerCase() ? 'ready' : 'mismatch';
  } catch {
    return 'loading';
  }
}
