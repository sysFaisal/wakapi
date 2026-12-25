/* Backend API client. All calls are same-origin (cookie auth) and fall back
   to the deterministic sample data when the backend has no data for the
   user, so every page renders identically in demo mode. */
import { SAMPLE_DATA } from './sample.js'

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
  summary: (params) => req('/api/summary?' + new URLSearchParams(params)),
  projects: (q = '') => req('/api/compat/wakatime/v1/users/current/projects' + (q ? `?q=${encodeURIComponent(q)}` : '')),
  leaders: (params = {}) => req('/api/compat/wakatime/v1/leaders?' + new URLSearchParams(params)),
  heartbeats: (date) => req(`/api/compat/wakatime/v1/users/current/heartbeats?date=${date}`),
}

/* ---- normalization helpers ---- */

// Wakapi summary items: [{key, total (seconds)}]
export function itemsToRows(items, limit) {
  const rows = (items || []).map(i => [i.key, Math.round(i.total / 60)])
  return limit ? rows.slice(0, limit) : rows
}

// Heartbeat list -> pseudo events with estimated minutes (gap to next
// heartbeat within one day, capped by timeout).
export function heartbeatsToEvents(heartbeats, timeoutMin = 15) {
  const sorted = [...(heartbeats || [])].sort((a, b) => a.time - b.time)
  const evs = []
  for (let i = 0; i < sorted.length; i++) {
    const hb = sorted[i]
    const next = sorted[i + 1]
    const gapMin = next ? Math.max(0, (next.time - hb.time) / 60) : timeoutMin
    evs.push({
      id: hb.id,
      startedAt: new Date(hb.time * 1000).toISOString(),
      minutes: Math.min(gapMin, timeoutMin),
      project: hb.project,
      language: hb.language,
      editor: hb.editor,
      os: hb.operating_system,
      label: (hb.labels && hb.labels[0]) || 'default',
      category: 'coding',
    })
  }
  return evs
}

/* Sources: return live events or null (caller falls back to SAMPLE_DATA). */
export async function fetchEventsForDays(days, todayISO) {
  const dates = []
  const end = new Date(todayISO + 'T00:00:00Z')
  for (let i = days - 1; i >= 0; i--) {
    const d = new Date(end - i * 86400000)
    dates.push(d.toISOString().slice(0, 10))
  }
  const results = await Promise.all(dates.map(d => api.heartbeats(d)))
  const ok = results.every(r => r.ok)
  if (!ok) return null
  const events = results.flatMap(r => heartbeatsToEvents(r.body?.data))
  return events.length ? events : null
}

export { SAMPLE_DATA }
