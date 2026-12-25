/* Backend API client. All calls are same-origin (cookie auth). */

async function req(path, options = {}) {
  const res = await fetch(path, {
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json', ...(options.headers || {}) },
    ...options,
  })
  let body = null
  try { body = await res.json() } catch { /* non-JSON */ }
  return { status: res.status, ok: res.ok, body }
}

export const api = {
  authConfig: () => req('/api/auth/config'),
  login: (username, password) =>
    req('/api/auth/login', { method: 'POST', body: JSON.stringify({ username, password }) }),
  signup: (payload) =>
    req('/api/auth/signup', { method: 'POST', body: JSON.stringify(payload) }),
  logout: () => req('/api/auth/logout', { method: 'POST' }),
  me: () => req('/api/auth/me'),
  captcha: () => req('/api/auth/captcha'),
  resetPassword: (email) =>
    req('/api/auth/reset-password', { method: 'POST', body: JSON.stringify({ email }) }),
  setPassword: (payload) =>
    req('/api/auth/set-password', { method: 'POST', body: JSON.stringify(payload) }),
  settings: () => req('/api/settings'),
  settingsAction: (payload) =>
    req('/api/settings/action', { method: 'POST', body: JSON.stringify(payload) }),
  oidcProviders: () => req('/api/auth/oidc/providers'),
  webauthnCredentials: () => req('/api/webauthn/credentials'),
  webauthnDelete: (name) =>
    req('/api/webauthn/credentials/' + encodeURIComponent(name), { method: 'DELETE' }),
  webauthnRegisterBegin: (name) =>
    req('/api/webauthn/register/begin', { method: 'POST', body: JSON.stringify({ name }) }),
  webauthnRegisterFinish: (payload) =>
    req('/api/webauthn/register/finish', { method: 'POST', body: JSON.stringify(payload) }),
  webauthnLoginBegin: (username) =>
    req('/api/webauthn/login/begin', { method: 'POST', body: JSON.stringify({ username }) }),
  webauthnLoginFinish: (payload) =>
    req('/api/webauthn/login/finish', { method: 'POST', body: JSON.stringify(payload) }),
  summary: (params = {}) => req('/api/summary?' + new URLSearchParams(params)),
  projects: (q = '') =>
    req('/api/compat/wakatime/v1/users/current/projects' + (q ? `?q=${encodeURIComponent(q)}` : '')),
  leaders: (params = {}) => req('/api/compat/wakatime/v1/leaders?' + new URLSearchParams(params)),
}

/* Convert Wakapi summary items [{key, total (seconds)}] to sorted [[name, minutes]]. */
export function itemsToRows(items, limit) {
  const rows = (items || [])
    .map(i => [i.key || 'unknown', (i.total || 0) / 60])
    .filter(([, m]) => m > 0)
    .sort((a, b) => b[1] - a[1])
  return limit ? rows.slice(0, limit) : rows
}

export function sumSecondsMinutes(items) {
  return (items || []).reduce((acc, i) => acc + (i.total || 0) / 60, 0)
}
