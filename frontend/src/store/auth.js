import { reactive } from 'vue'
import { api } from '../lib/api.js'

let pendingRefresh = null

export const auth = reactive({
  user: null,
  ready: false,

  async refresh() {
    if (pendingRefresh) return pendingRefresh
    pendingRefresh = (async () => {
      try {
        const r = await api.me()
        if (r.ok && r.body?.user) {
          this.user = r.body.user
          localStorage.setItem('devscope.user', JSON.stringify(this.user))
        } else {
          this.user = null
          localStorage.removeItem('devscope.user')
        }
      } catch {
        this.user = null
        localStorage.removeItem('devscope.user')
      } finally {
        this.ready = true
        pendingRefresh = null
      }
      return this.user
    })()
    return pendingRefresh
  },

  async ensureReady() {
    if (this.ready) return this.user
    return this.refresh()
  },

  async login(username, password) {
    const r = await api.login(username, password)
    if (r.ok && r.body?.user) {
      this.user = r.body.user
      this.ready = true
      localStorage.setItem('devscope.user', JSON.stringify(this.user))
    }
    return r
  },

  async signup(payload) {
    return api.signup(payload)
  },

  async logout() {
    try { await api.logout() } catch { /* ignore */ }
    this.user = null
    this.ready = true
    localStorage.removeItem('devscope.user')
  },

  clearLocal() {
    this.user = null
    this.ready = true
    localStorage.removeItem('devscope.user')
  },
})

export function initials(name) {
  if (!name) return '??'
  return name.replace(/[^a-zA-Z0-9. -]/g, '').split(/[.\s_-]+/).filter(Boolean)
    .map(s => s[0]).join('').slice(0, 2).toUpperCase()
}
