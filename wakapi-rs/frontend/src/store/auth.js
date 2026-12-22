import { reactive } from 'vue'
import { api } from '../lib/api.js'

export const auth = reactive({
  user: JSON.parse(localStorage.getItem('devscope.user') || 'null'),
  ready: false,

  async refresh() {
    const r = await api.me()
    if (r.ok) {
      this.user = r.body.user
    } else {
      this.user = null
      localStorage.removeItem('devscope.user')
    }
    this.ready = true
    return this.user
  },

  async login(username, password) {
    const r = await api.login(username, password)
    if (r.ok) {
      this.user = r.body.user
      localStorage.setItem('devscope.user', JSON.stringify(this.user))
    }
    return r
  },

  async signup(payload) {
    return api.signup(payload)
  },

  async logout() {
    await api.logout()
    this.user = null
    localStorage.removeItem('devscope.user')
  },
})

export function initials(name) {
  if (!name) return '??'
  return name.replace(/[^a-zA-Z0-9. -]/g, '').split(/[.\s_-]+/).filter(Boolean)
    .map(s => s[0]).join('').slice(0, 2).toUpperCase()
}
