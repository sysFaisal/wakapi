<script setup>
/* Settings — wired live to GET /api/settings and POST /api/settings/action.
   Fixes template ref unwrapping, surfaces backend error messages, displays
   real badge URLs, and toggles primary API key visibility. */
import { computed, onMounted, reactive, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from '../lib/api.js'
import { auth } from '../store/auth.js'
import { PROJECTS } from '../lib/sample.js'

const route = useRoute()
const router = useRouter()
const tab = ref(String(route.query.tab || 'account'))

const tabs = [
  { id: 'account', label: 'Account' },
  { id: 'data', label: 'Data' },
  { id: 'permissions', label: 'Permissions' },
  { id: 'integrations', label: 'Integrations' },
  { id: 'subscription', label: 'Subscription' },
  { id: 'api_keys', label: 'API Keys' },
  { id: 'danger_zone', label: 'Danger Zone' },
]

const form = reactive({
  timezone: 'UTC',
  start_of_week: '1',
  email: '',
  reports_weekly: 'false',
})

const loaded = ref(false)
const showPrimaryKey = ref(false)
const apiKey = ref('')
const secondaryKeys = ref([])
const aliases = ref([])
const projectLabels = ref([])
const mappings = ref([])
const projects = ref([...PROJECTS])
const firstDataMs = ref(null)
const inviteLink = ref('')
const passkeys = ref([])
const wakatimeConnected = ref(false)
const wakatimeOauth = ref(false)
const wakatimeHasApiKey = ref(false)
const features = reactive({
  mail_enabled: false,
  webauthn_enabled: false,
  wakatime_oauth_enabled: false,
  import_enabled: true,
  invite_codes: true,
  leaderboard_enabled: true,
  data_retention_months: -1,
  support_contact: '',
})

const password_old = ref('')
const password_new = ref('')
const password_repeat2 = ref('')
const authenticator_name = ref('')
const alias_type = ref('0')
const alias_key = ref('')
const alias_value = ref('')
const bulk_label = ref('')
const bulk_project = ref('')
const extension = ref('')
const language = ref('')
const heartbeat_timeout = ref(10)
const vibrant_colors = ref('false')
const exclude_unknown_projects = ref('false')
const public_leaderboard = ref('false')
const share_max_days = ref(0)
const share_projects = ref('false')
const share_languages = ref('false')
const share_editors = ref('false')
const share_oss = ref('false')
const share_machines = ref('false')
const share_labels = ref('false')
const share_activity_chart = ref('false')
const wakatime_api_key = ref('')
const wakatime_api_url = ref('https://api.wakatime.com/api/v1')
const legacy_importer = ref(false)
const grs_base_url = ref('')
const new_userid = ref('')
const api_name = ref('')
const api_readonly = ref(false)

const currentUserId = computed(() => auth.user?.id || 'current')
const badgePath = computed(() => `/api/badge/${encodeURIComponent(currentUserId.value)}/interval:today`)
const oldestDataLabel = computed(() => {
  if (!firstDataMs.value) return 'no data yet'
  return new Date(firstDataMs.value).toUTCString()
})
const aliasTypeName = (t) => ({ 0: 'Project', 1: 'Language', 2: 'Editor', 3: 'OS', 4: 'Machine', 5: 'Label', 6: 'Branch', 7: 'Entity', 8: 'Category' }[t] || `Type ${t}`)

function toast(msg) {
  window.__devscope.toast(msg)
}

async function loadSettings() {
  try {
    const r = await api.settings()
    if (!r.ok || !r.body?.user) return
    const u = r.body.user
    form.timezone = u.location || 'UTC'
    form.start_of_week = String(u.start_of_week ?? 1)
    form.email = u.email || ''
    form.reports_weekly = u.reports_weekly ? 'true' : 'false'
    apiKey.value = u.api_key || ''
    exclude_unknown_projects.value = u.exclude_unknown_projects ? 'true' : 'false'
    heartbeat_timeout.value = u.heartbeats_timeout_min || 10
    public_leaderboard.value = u.public_leaderboard ? 'true' : 'false'
    share_max_days.value = u.share_data_max_days ?? 0
    share_projects.value = u.share_projects ? 'true' : 'false'
    share_languages.value = u.share_languages ? 'true' : 'false'
    share_editors.value = u.share_editors ? 'true' : 'false'
    share_oss.value = u.share_oss ? 'true' : 'false'
    share_machines.value = u.share_machines ? 'true' : 'false'
    share_labels.value = u.share_labels ? 'true' : 'false'
    share_activity_chart.value = u.share_activity_chart ? 'true' : 'false'
    wakatimeConnected.value = !!u.wakatime_connected
    wakatimeOauth.value = !!u.wakatime_oauth
    wakatimeHasApiKey.value = !!u.wakatime_has_api_key
    wakatime_api_url.value = u.wakatime_api_url || 'https://api.wakatime.com/api/v1'
    grs_base_url.value = u.readme_stats_base_url || ''
    secondaryKeys.value = r.body.api_keys || []
    aliases.value = r.body.aliases || []
    projectLabels.value = r.body.labels || []
    mappings.value = r.body.mappings || []
    if (Array.isArray(r.body.projects) && r.body.projects.length) {
      projects.value = r.body.projects
    }
    if (!bulk_project.value && projects.value.length) bulk_project.value = projects.value[0]
    firstDataMs.value = r.body.first_data_ms || null
    Object.assign(features, r.body.features || {})
    if (features.webauthn_enabled) {
      const wr = await api.webauthnCredentials()
      if (wr.ok) passkeys.value = wr.body?.credentials || []
    }
    if (auth.user) {
      auth.user.api_key = u.api_key
      auth.user.email = u.email
      auth.user.location = u.location
      auth.user.public_leaderboard = u.public_leaderboard
    }
    loaded.value = true
  } catch {
    toast('Failed to load settings from server.')
  }
}

onMounted(loadSettings)

async function submitAction(fields, onSuccess) {
  try {
    const r = await api.settingsAction(fields)
    const msg = r.body?.message || (r.ok ? `Saved — ${fields.action}.` : `Failed — ${fields.action} (${r.status}).`)
    toast(msg)
    if (r.ok) {
      if (r.body?.invite_link) inviteLink.value = r.body.invite_link
      if (onSuccess) onSuccess(r.body)
      if (r.body?.logged_out) {
        auth.user = null
        router.push('/login')
        return
      }
      if (r.body?.redirect && /^https?:\/\//.test(r.body.redirect)) {
        window.location.href = r.body.redirect
        return
      }
      await loadSettings()
    }
  } catch {
    toast('Network error — could not save settings.')
  }
}

function b64uToBytes(b64u) {
  const pad = '='.repeat((4 - (b64u.length % 4)) % 4)
  const raw = atob(b64u.replace(/-/g, '+').replace(/_/g, '/') + pad)
  return Uint8Array.from(raw, c => c.charCodeAt(0))
}

function bytesToB64u(buf) {
  const bytes = new Uint8Array(buf)
  let s = ''
  for (const b of bytes) s += String.fromCharCode(b)
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

async function addPasskey() {
  const name = authenticator_name.value.trim()
  if (!name) return toast('Enter an authenticator name first.')
  if (!window.PublicKeyCredential || !navigator.credentials) {
    return toast('WebAuthn passkeys are not supported in this browser.')
  }
  try {
    const begin = await api.webauthnRegisterBegin(name)
    if (!begin.ok) return toast(begin.body?.error || 'Could not start passkey registration.')
    const opts = begin.body
    const cred = await navigator.credentials.create({
      publicKey: {
        ...opts,
        challenge: b64uToBytes(opts.challenge),
        user: { ...opts.user, id: b64uToBytes(opts.user.id) },
        excludeCredentials: (opts.excludeCredentials || []).map(c => ({ ...c, id: b64uToBytes(c.id) })),
      },
    })
    const finish = await api.webauthnRegisterFinish({
      id: cred.id,
      rawId: bytesToB64u(cred.rawId),
      response: {
        clientDataJSON: bytesToB64u(cred.response.clientDataJSON),
        attestationObject: bytesToB64u(cred.response.attestationObject),
      },
    })
    toast(finish.body?.message || finish.body?.error || (finish.ok ? 'Passkey added.' : 'Passkey registration failed.'))
    if (finish.ok) {
      authenticator_name.value = ''
      await loadSettings()
    }
  } catch (e) {
    toast('Passkey registration cancelled or failed.')
  }
}

async function removePasskey(name) {
  const r = await api.webauthnDelete(name)
  toast(r.body?.message || r.body?.error || (r.ok ? 'Passkey removed.' : 'Delete failed.'))
  if (r.ok) await loadSettings()
}

function copyText(id) {
  const src = document.getElementById(id)
  const val = src ? (src.value != null ? src.value : src.textContent) : ''
  if (!val) { toast('Nothing to copy.'); return }
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(val).then(() => toast('Copied to clipboard.'), () => toast('Copy failed — select the text manually.'))
  } else {
    toast('Copy unavailable in this browser.')
  }
}
</script>

<template>
  <div id="view-settings" class="mx-auto max-w-[1240px] scroll-mt-[120px] pt-[26px]">
    <div class="max-[767px]:px-1">
      <h2 class="m-0 mt-1.5 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">Settings</h2>
      <div class="mt-5 flex flex-wrap gap-2" role="tablist" aria-label="Settings sections">
        <button v-for="t in tabs" :key="t.id" type="button" role="tab" :data-stab="t.id" :aria-selected="String(tab === t.id)" :class="['stab cursor-pointer rounded-full border border-[#2E2E2E] bg-[#121212] px-[14px] py-[7px] text-[12.5px] font-semibold text-[#C9C9C9] transition-colors duration-[120ms] hover:border-[#111110]', tab === t.id && 'stab-active']" @click="tab = t.id">{{ t.label }}</button>
      </div>
      <div class="mt-6 max-w-[860px] space-y-4">

        <!-- ACCOUNT -->
        <div data-spanel="account" class="space-y-4" v-show="tab === 'account'">
          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
              <h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Profile</h3>
            </header>
            <div class="px-4 py-4">
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'update_user', email: form.email, location: form.timezone, start_of_week: form.start_of_week, reports_weekly: form.reports_weekly, public_leaderboard: public_leaderboard })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Time Zone</label><select id="select-timezone" v-model="form.timezone" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="UTC">UTC</option><option value="Asia/Jakarta">Asia/Jakarta (UTC+07:00)</option><option value="Asia/Singapore">Asia/Singapore (UTC+08:00)</option><option value="Asia/Tokyo">Asia/Tokyo (UTC+09:00)</option><option value="Europe/London">Europe/London</option><option value="Europe/Berlin">Europe/Berlin</option><option value="America/New_York">America/New_York</option><option value="America/Los_Angeles">America/Los_Angeles</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Start of Week</label><select id="select-start-of-week" v-model="form.start_of_week" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="1">Monday</option><option value="0">Sunday</option><option value="6">Saturday</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">E-Mail Address</label><input v-model="form.email" type="email" id="email" name="email" placeholder="Enter your e-mail address" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]"></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Weekly E-Mail Reports</label><select v-model="form.reports_weekly" id="reports_weekly" name="reports_weekly" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">Disabled</option><option value="true">Weekly</option></select></div>
                <div class="flex justify-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Save</button></div>
              </form>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
              <h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Change password</h3>
            </header>
            <div class="px-4 py-4">
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'change_password', password_old, password_new, password_repeat: password_repeat2 }, () => { password_old = ''; password_new = ''; password_repeat2 = '' })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Current Password</label><input v-model="password_old" type="password" id="password_old" placeholder="Old password" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" minlength="6" required></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">New Password</label><input v-model="password_new" type="password" id="password_new" placeholder="New password" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" minlength="6" required></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Repeat Password</label><input v-model="password_repeat2" type="password" id="password_repeat" placeholder="Repeat password" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" minlength="6" required></div>
                <div class="flex justify-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Update password</button></div>
              </form>
            </div>
          </section>

          <section v-if="features.invite_codes" class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
              <h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Invite friend</h3>
            </header>
            <div class="px-4 py-4">
              <p class="m-0 mb-4 text-[12.5px] leading-[1.55] text-[#9A9A9A]">Generate a 24-hour invite link so a teammate can join this server.</p>
              <div class="grid gap-2 sm:grid-cols-[1fr_auto_auto]">
                <input type="url" id="invite_code_result" :value="inviteLink" placeholder="Click Generate to create an invite link" readonly class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 font-mono text-xs text-white placeholder:text-[#7A7A7A]">
                <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]" @click="submitAction({ action: 'generate_invite' })">Generate</button>
                <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white hover:border-[#444]" @click="copyText('invite_code_result')">Copy</button>
              </div>
            </div>
          </section>

          <section v-if="features.webauthn_enabled" class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
              <h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Security keys (passkeys)</h3>
            </header>
            <div class="px-4 py-4">
              <p v-if="!passkeys.length" class="m-0 mb-3 text-[12.5px] text-[#7A7A7A]">No passkeys registered.</p>
              <div v-for="pk in passkeys" :key="pk.id" class="flex items-center justify-between gap-3 border-b border-[#1F1F1F] py-2 text-[12.5px]">
                <span><span class="font-semibold text-white">{{ pk.name }}</span> <span class="text-[#9A9A9A]">· added {{ new Date(pk.created_at).toLocaleDateString() }}</span></span>
                <button type="button" title="Remove" aria-label="Remove" class="grid h-7 w-7 shrink-0 cursor-pointer place-items-center rounded-full border border-[#2E2E2E] bg-[#121212] text-xs text-[#9A9A9A] hover:border-[#B3261E] hover:text-[#F08080]" @click="removePasskey(pk.name)">✕</button>
              </div>
              <div class="mt-4 grid gap-3 sm:grid-cols-[1fr_auto] sm:items-end">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Authenticator Name</label><input v-model="authenticator_name" type="text" id="authenticator_name" placeholder="Authenticator Name" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]"></div>
                <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white hover:border-[#444]" @click="addPasskey">Add passkey</button>
              </div>
            </div>
          </section>
        </div>

        <!-- DATA -->
        <div data-spanel="data" class="space-y-4" v-show="tab === 'data'">
          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Unknown projects</h3></header>
            <div class="px-4 py-4">
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'update_unknown_projects', exclude_unknown_projects })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Exclude unknown projects</label><select v-model="exclude_unknown_projects" id="exclude_unknown_projects" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select><p class="mt-1.5 text-xs leading-[1.5] text-[#9A9A9A]">Heartbeats without a recognizable project can be dropped from your statistics.</p></div>
                <div class="flex justify-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Save</button></div>
              </form>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Aliases</h3></header>
            <div class="px-4 py-4">
              <p class="m-0 mb-1 font-mono text-[10px] uppercase tracking-[.07em] text-[#9A9A9A]">Rules</p>
              <p v-if="!aliases.length" class="m-0 py-2 text-[12.5px] text-[#7A7A7A]">No aliases configured.</p>
              <div v-for="a in aliases" :key="a.id" class="flex items-center justify-between gap-3 border-b border-[#1F1F1F] py-2 text-[12.5px]">
                <span class="flex flex-wrap items-center gap-2"><span class="rounded bg-[#1E1E1E] px-1.5 py-0.5 font-mono text-[10px] text-[#9A9A9A]">{{ aliasTypeName(a.type) }}</span><span class="font-mono text-white">{{ a.value }}</span><span class="text-[#7A7A7A]">→</span><span class="font-semibold text-white">{{ a.key }}</span></span>
                <button type="button" title="Remove" aria-label="Remove" class="grid h-7 w-7 shrink-0 cursor-pointer place-items-center rounded-full border border-[#2E2E2E] bg-[#121212] text-xs text-[#9A9A9A] hover:border-[#B3261E] hover:text-[#F08080]" @click="submitAction({ action: 'delete_alias', type: a.type, key: a.key })">✕</button>
              </div>
              <form class="mt-5 grid gap-3 sm:grid-cols-2" @submit.prevent="submitAction({ action: 'add_alias', type: alias_type, key: alias_key, value: alias_value }, () => { alias_key = ''; alias_value = '' })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Map</label><select v-model="alias_type" id="alias_type" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="0">Project</option><option value="1">Language</option><option value="2">Editor</option><option value="3">Operating System</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Original name</label><input v-model="alias_value" type="text" id="alias_value" placeholder="Original name" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" required></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Replacement</label><input v-model="alias_key" type="text" id="alias_key" placeholder="Replacement" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" required></div>
                <div class="flex items-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Add Rule</button></div>
              </form>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Project labels</h3></header>
            <div class="px-4 py-4">
              <p class="m-0 mb-2 font-mono text-[10px] uppercase tracking-[.07em] text-[#9A9A9A]">Your labels</p>
              <p v-if="!projectLabels.length" class="m-0 py-1 text-[12.5px] text-[#7A7A7A]">No project labels configured.</p>
              <div v-else class="flex flex-wrap gap-2">
                <span v-for="l in projectLabels" :key="l.id" class="inline-flex items-center gap-2 rounded-full border border-[#2E2E2E] bg-[#141414] px-3 py-1 text-xs font-semibold text-white">{{ l.project_key }} · {{ l.label }} <button type="button" aria-label="Remove label" class="cursor-pointer border-0 bg-transparent p-0 text-[#9A9A9A] hover:text-[#F08080]" @click="submitAction({ action: 'delete_label', key: l.label, value: l.project_key })">✕</button></span>
              </div>
              <form class="mt-5 grid gap-3 sm:grid-cols-2" @submit.prevent="submitAction({ action: 'add_label', key: bulk_project, value: bulk_label }, () => { bulk_label = '' })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Label</label><input v-model="bulk_label" type="text" id="bulk_label" placeholder="e.g. backend" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" required></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Project</label><select v-model="bulk_project" id="bulk_projects" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option v-for="p in projects" :key="p" :value="p">{{ p }}</option></select></div>
                <div class="flex items-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Add Label</button></div>
              </form>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Language mappings</h3></header>
            <div class="px-4 py-4">
              <p class="m-0 mb-1 font-mono text-[10px] uppercase tracking-[.07em] text-[#9A9A9A]">Rules</p>
              <p v-if="!mappings.length" class="m-0 py-2 text-[12.5px] text-[#7A7A7A]">No custom language mappings configured.</p>
              <div v-for="m in mappings" :key="m.id" class="flex items-center justify-between gap-3 border-b border-[#1F1F1F] py-2 text-[12.5px]">
                <span class="flex flex-wrap items-center gap-2"><span class="font-mono text-white">.{{ m.extension }}</span><span class="text-[#7A7A7A]">→</span><span class="font-semibold text-white">{{ m.language }}</span></span>
                <button type="button" title="Remove" aria-label="Remove" class="grid h-7 w-7 shrink-0 cursor-pointer place-items-center rounded-full border border-[#2E2E2E] bg-[#121212] text-xs text-[#9A9A9A] hover:border-[#B3261E] hover:text-[#F08080]" @click="submitAction({ action: 'delete_mapping', mapping_id: m.id })">✕</button>
              </div>
              <form class="mt-5 grid gap-3 sm:grid-cols-2" @submit.prevent="submitAction({ action: 'add_mapping', extension, language }, () => { extension = ''; language = '' })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">When filename ends in</label><input v-model="extension" type="text" id="extension" placeholder=".py" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" required></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Language</label><input v-model="language" type="text" id="language" placeholder="Python" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" required></div>
                <div class="flex items-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Add Rule</button></div>
              </form>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Heartbeat timeout</h3></header>
            <div class="px-4 py-4">
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'update_heartbeats_timeout', heartbeats_timeout: heartbeat_timeout })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Timeout / offset (minutes, 1–60)</label><input v-model="heartbeat_timeout" type="number" id="heartbeat_timeout" min="1" max="60" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white"><p class="mt-1.5 text-xs leading-[1.5] text-[#9A9A9A]">Affects how consecutive heartbeats are aggregated into durations. Regenerate summaries to apply retroactively.</p></div>
                <div class="flex justify-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Save</button></div>
              </form>
            </div>
          </section>
        </div>

        <!-- PERMISSIONS -->
        <div data-spanel="permissions" class="space-y-4" v-show="tab === 'permissions'">
          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Public leaderboard</h3></header>
            <div class="px-4 py-4">
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'update_leaderboard', enable_leaderboard: public_leaderboard })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Participate in leaderboard</label><select v-model="public_leaderboard" id="public_leaderboard" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select><p class="mt-1.5 text-xs leading-[1.5] text-[#9A9A9A]">Your total coding time becomes visible on the <router-link to="/leaderboard" class="font-semibold text-white underline underline-offset-2">leaderboard</router-link>.</p></div>
                <div class="flex justify-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Save</button></div>
              </form>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Public data</h3></header>
            <div class="px-4 py-4">
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'update_sharing', max_days: share_max_days, share_projects, share_languages, share_editors, share_oss, share_machines, share_labels, share_activity_chart })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Time Range (days, 0 = disabled)</label><input v-model="share_max_days" type="number" min="0" id="share_max_days" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white"></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Share Projects</label><select v-model="share_projects" id="share_projects" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Share Languages</label><select v-model="share_languages" id="share_languages" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Share Editors</label><select v-model="share_editors" id="share_editors" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Share OS'</label><select v-model="share_oss" id="share_oss" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Share Machines</label><select v-model="share_machines" id="share_machines" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Share Project Labels</label><select v-model="share_labels" id="share_labels" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Share Activity Chart</label><select v-model="share_activity_chart" id="share_activity_chart" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white cursor-pointer"><option value="false">No</option><option value="true">Yes</option></select></div>
                <div class="flex justify-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Save</button></div>
              </form>
            </div>
          </section>
        </div>

        <!-- INTEGRATIONS -->
        <div data-spanel="integrations" class="space-y-4" v-show="tab === 'integrations'">
          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">WakaTime</h3></header>
            <div class="px-4 py-4">
              <div class="mb-4 flex items-center gap-2">
                <span class="rounded-full border px-2.5 py-1 font-mono text-[10px] font-semibold uppercase tracking-[.06em]" :class="wakatimeConnected ? 'border-[#245A3E] bg-[#102017] text-[#7CE3A6]' : 'border-[#2E2E2E] bg-[#141414] text-[#9A9A9A]'">{{ wakatimeConnected ? (wakatimeOauth ? 'Connected (OAuth)' : 'Connected (API Key)') : 'Not connected' }}</span>
                <span class="text-xs text-[#9A9A9A]">Relay heartbeats or import history from WakaTime.</span>
              </div>
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'toggle_wakatime', api_key: wakatime_api_key, api_url: wakatime_api_url }, () => { wakatime_api_key = '' })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">WakaTime API key</label><input v-model="wakatime_api_key" type="password" id="wakatime_api_key" placeholder="Leave blank to clear API key" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]"></div>
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">WakaTime API URL</label><input v-model="wakatime_api_url" type="text" id="wakatime_api_url" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white"></div>
                <label class="flex items-center gap-2 text-[12.5px] text-[#C9C9C9]"><input v-model="legacy_importer" type="checkbox" id="legacy_importer" class="h-4 w-4 accent-[#171715]">Use legacy importer</label>
                <div class="mt-4 flex flex-wrap gap-2">
                  <button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Save API key</button>
                  <button v-if="features.wakatime_oauth_enabled && !wakatimeOauth" type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white hover:border-[#444]" @click="submitAction({ action: 'connect_wakatime' })">Connect OAuth</button>
                  <button v-if="wakatimeOauth" type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white hover:border-[#444]" @click="submitAction({ action: 'check_wakatime' })">Check connection</button>
                  <button v-if="wakatimeOauth" type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#5A2B28] bg-[#121212] px-4 text-[13px] font-semibold text-[#F08080] hover:bg-[#1E1212]" @click="submitAction({ action: 'disconnect_wakatime' })">Disconnect OAuth</button>
                  <button v-if="wakatimeConnected && features.import_enabled" type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white hover:border-[#444]" @click="submitAction({ action: 'import_wakatime', use_legacy_importer: legacy_importer ? 'true' : 'false' })">Import Data</button>
                </div>
              </form>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Badges</h3></header>
            <div class="px-4 py-4">
              <p class="m-0 mb-4 text-[12.5px] leading-[1.55] text-[#9A9A9A]">Generate badges for README pages or forums. Enable public data access under Permissions first.</p>
              <div class="flex flex-wrap items-center gap-3">
                <img :src="badgePath" alt="coding time badge" class="h-5" />
                <code class="font-mono text-[11.5px] text-[#9A9A9A]">{{ badgePath }}</code>
              </div>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">GitHub Readme Stats</h3></header>
            <div class="px-4 py-4">
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'update_readme_stats_base_url', readme_stats_base_url: grs_base_url })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Custom github-readme-stats base URL</label><input v-model="grs_base_url" type="text" id="grs_base_url" placeholder="https://github-readme-stats.vercel.app" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]"></div>
                <div class="flex justify-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Save</button></div>
              </form>
            </div>
          </section>
        </div>

        <!-- SUBSCRIPTION -->
        <div data-spanel="subscription" class="space-y-4" v-show="tab === 'subscription'">
          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Data Retention</h3></header>
            <div class="px-4 py-4">
              <p class="m-0 text-[12.5px] leading-[1.55] text-[#9A9A9A]">
                Retention policy: <strong class="text-white">{{ features.data_retention_months > 0 ? `${features.data_retention_months} months` : 'Unlimited' }}</strong>.
                Oldest recorded heartbeat: <strong class="text-white">{{ oldestDataLabel }}</strong>.
              </p>
              <p v-if="features.support_contact" class="m-0 mt-2 text-[12.5px] text-[#9A9A9A]">Support: {{ features.support_contact }}</p>
            </div>
          </section>
        </div>

        <!-- API KEYS -->
        <div data-spanel="api_keys" class="space-y-4" v-show="tab === 'api_keys'">
          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Primary API key</h3></header>
            <div class="px-4 py-4">
              <div class="grid gap-2 sm:grid-cols-[1fr_auto] sm:items-center">
                <input :type="showPrimaryKey ? 'text' : 'password'" id="primary_api_key" :value="apiKey" readonly class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 font-mono text-xs text-white">
                <div class="flex gap-2">
                  <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white hover:border-[#444]" @click="showPrimaryKey = !showPrimaryKey">{{ showPrimaryKey ? 'Hide' : 'Show' }}</button>
                  <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white hover:border-[#444]" @click="copyText('primary_api_key')">Copy</button>
                </div>
              </div>
              <div class="mt-4 flex justify-end"><button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#5A2B28] bg-[#121212] px-4 text-[13px] font-semibold text-[#F08080] hover:bg-[#1E1212]" @click="submitAction({ action: 'reset_apikey' })">Reset primary API key</button></div>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Secondary API keys</h3></header>
            <div class="px-4 py-4">
              <div class="overflow-x-auto">
                <table class="w-full text-left text-[12.5px]">
                  <thead><tr class="border-b border-[#262626] font-mono text-[10px] uppercase tracking-[.07em] text-[#9A9A9A]"><th class="py-2 pr-3 font-medium">Name</th><th class="py-2 pr-3 font-medium">Key</th><th class="py-2 pr-3 font-medium">Type</th><th class="py-2 font-medium">Actions</th></tr></thead>
                  <tbody>
                    <tr v-if="!secondaryKeys.length"><td colspan="4" class="py-3 text-[#7A7A7A]">No secondary API keys.</td></tr>
                    <tr v-for="k in secondaryKeys" :key="k.api_key" class="border-b border-[#1F1F1F]">
                      <td class="py-2.5 pr-3 font-semibold text-white">{{ k.label || 'Unnamed' }}</td>
                      <td class="py-2.5 pr-3 font-mono text-[#9A9A9A]">{{ k.api_key }}</td>
                      <td class="py-2.5 pr-3 text-[#C9C9C9]">{{ k.read_only ? 'Read only' : 'Full access' }}</td>
                      <td class="py-2.5"><button type="button" title="Remove" aria-label="Remove" class="grid h-7 w-7 shrink-0 cursor-pointer place-items-center rounded-full border border-[#2E2E2E] bg-[#121212] text-xs text-[#9A9A9A] hover:border-[#B3261E] hover:text-[#F08080]" @click="submitAction({ action: 'delete_api_key', api_key_value: k.api_key })">✕</button></td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <form class="mt-5 grid gap-3 sm:grid-cols-[1fr_auto_auto] sm:items-end" @submit.prevent="submitAction({ action: 'add_api_key', api_name, api_readonly: api_readonly ? 'true' : 'false' }, () => { api_name = ''; api_readonly = false })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">Add API key</label><input v-model="api_name" type="text" id="api_name" placeholder="Key Name" class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]"></div>
                <label class="flex items-center gap-2 pb-2 text-[12.5px] text-[#C9C9C9]"><input v-model="api_readonly" type="checkbox" id="api_readonly" class="h-4 w-4 accent-[#171715]">Read only</label>
                <button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Add</button>
              </form>
            </div>
          </section>
        </div>

        <!-- DANGER ZONE -->
        <div data-spanel="danger_zone" class="space-y-4" v-show="tab === 'danger_zone'">
          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Regenerate summaries</h3></header>
            <div class="px-4 py-4">
              <div class="flex flex-wrap items-center justify-between gap-3">
                <p class="m-0 max-w-[520px] text-[12.5px] leading-[1.55] text-[#9A9A9A]">Recalculate all summaries from your raw heartbeats. This can take a while for large accounts.</p>
                <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#5A2B28] bg-[#121212] px-4 text-[13px] font-semibold text-[#F08080] hover:bg-[#1E1212]" @click="submitAction({ action: 'regenerate_summaries' })">Clear and regenerate</button>
              </div>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Clear data</h3></header>
            <div class="px-4 py-4">
              <div class="flex flex-wrap items-center justify-between gap-3">
                <p class="m-0 max-w-[520px] text-[12.5px] leading-[1.55] text-[#9A9A9A]">Delete all tracked coding activity. This cannot be undone.</p>
                <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#5A2B28] bg-[#121212] px-4 text-[13px] font-semibold text-[#F08080] hover:bg-[#1E1212]" @click="submitAction({ action: 'clear_data' })">Clear data</button>
              </div>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Change username</h3></header>
            <div class="px-4 py-4">
              <form class="space-y-3" @submit.prevent="submitAction({ action: 'change_userid', new_userid })">
                <div><label class="mb-1.5 block text-[12.5px] font-semibold text-white">New username</label><input v-model="new_userid" type="text" id="new_userid" placeholder="Choose new username ..." class="h-[36px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] text-white placeholder:text-[#7A7A7A]" required></div>
                <div class="flex justify-end"><button type="submit" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black hover:bg-[#E5E5E5]">Apply</button></div>
              </form>
            </div>
          </section>

          <section class="overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)]">
            <header class="flex min-h-[44px] items-center border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h3 class="m-0 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Delete account</h3></header>
            <div class="px-4 py-4">
              <div class="flex flex-wrap items-center justify-between gap-3">
                <p class="m-0 max-w-[520px] text-[12.5px] leading-[1.55] text-[#9A9A9A]">Permanently delete your account and all associated data.</p>
                <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] border border-[#5A2B28] bg-[#121212] px-4 text-[13px] font-semibold text-[#F08080] hover:bg-[#1E1212]" @click="submitAction({ action: 'delete_account' })">Delete account</button>
              </div>
            </div>
          </section>
        </div>

      </div>
    </div>
  </div>
</template>
