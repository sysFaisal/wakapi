<script setup>
/* Leaderboard — live data from GET /api/compat/wakatime/v1/leaders.
   No dummy/sample fallback. */
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../lib/api.js'
import { fmtMin } from '../lib/charts.js'
import { auth } from '../store/auth.js'

const router = useRouter()
const lbMode = ref('total')
const lbKey = ref('')
const loading = ref(true)
const error = ref('')
const liveRows = ref([])
const rangeText = ref('')
const availableLanguages = ref([])

async function loadLive(lang = '') {
  loading.value = true
  error.value = ''
  try {
    const params = lang ? { language: lang } : {}
    const r = await api.leaders(params)
    if (r.status === 401) {
      auth.clearLocal()
      router.replace({ path: '/login', query: { next: '/leaderboard' } })
      return
    }
    if (!r.ok) {
      error.value = r.body?.error || `Failed to load leaderboard (HTTP ${r.status}).`
      liveRows.value = []
      return
    }
    rangeText.value = r.body?.range?.text || ''
    const data = Array.isArray(r.body?.data) ? r.body.data : []
    const rows = data.map(e => ({
      id: e.user?.id ?? e.user?.display_name ?? '',
      minutes: Math.round((e.running_total?.total_seconds || 0) / 60),
      langs: (e.running_total?.languages || []).slice(0, 3).map(l => l.name),
      me: !!(r.body?.current_user && e.user?.id === r.body.current_user.user?.id),
    })).filter(r => r.minutes > 0)
    liveRows.value = rows
    if (!lang) {
      const langs = new Set()
      for (const row of rows) {
        for (const l of row.langs) if (l) langs.add(l)
      }
      availableLanguages.value = [...langs].sort()
    }
  } catch {
    error.value = 'Cannot reach the server to load the leaderboard.'
    liveRows.value = []
  } finally {
    loading.value = false
  }
}

const rows = computed(() => [...liveRows.value].sort((a, b) => b.minutes - a.minutes))

function setLbMode(m) {
  lbMode.value = m
  if (m === 'language') {
    const first = lbKey.value || availableLanguages.value[0] || ''
    lbKey.value = first
    if (first) loadLive(first)
  } else {
    lbKey.value = ''
    loadLive('')
  }
}

function selectLang(k) {
  lbKey.value = k
  loadLive(k)
}

function initials2(id) {
  return String(id || '?').split(/[.\s_-]+/).map(s => s[0] || '').join('').slice(0, 2).toUpperCase()
}

function gotoSettingsPermissions() {
  router.push({ path: '/settings', query: { tab: 'permissions' } })
}

onMounted(() => loadLive(''))
</script>

<template>
  <div id="view-leaderboard" class="mx-auto max-w-[1240px] scroll-mt-[120px] pt-[26px]">
    <div class="max-[767px]:px-1">
      <div class="flex flex-wrap items-baseline gap-x-2.5 gap-y-1">
        <h2 class="m-0 mt-1.5 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">Leaderboard</h2>
        <span v-if="rangeText" class="font-mono text-[11px] uppercase tracking-[.06em] text-[#9A9A9A]">({{ rangeText }})</span>
      </div>
      <p class="m-0 mt-2 max-w-[720px] text-[13.5px] leading-[1.55] text-[#9A9A9A]">
        Ranking of the most active users who opted in to the public leaderboard. To participate, go to
        <button type="button" class="cursor-pointer border-0 bg-transparent p-0 font-semibold text-white underline decoration-[#CFCdc8] underline-offset-2" @click="gotoSettingsPermissions">Settings → Permissions</button>
        and enable leaderboards.
      </p>

      <div class="mt-6 flex gap-5 border-b border-[#262626]" role="tablist" aria-label="Leaderboard ranking mode">
        <button type="button" role="tab" data-lbtab="total" @click="setLbMode('total')" :aria-selected="String(lbMode === 'total')" :class="['cursor-pointer border-0 border-b-2 border-transparent bg-transparent px-1 py-1.5 font-disp text-[16px] font-semibold text-[#9A9A9A] transition-colors duration-[120ms] hover:text-white', lbMode === 'total' && 'lbtab-active']">Total</button>
        <button v-if="availableLanguages.length" type="button" role="tab" data-lbtab="language" :aria-selected="String(lbMode === 'language')" :class="['cursor-pointer border-0 border-b-2 border-transparent bg-transparent px-1 py-1.5 font-disp text-[16px] font-semibold text-[#9A9A9A] transition-colors duration-[120ms] hover:text-white', lbMode === 'language' && 'lbtab-active']" @click="setLbMode('language')">By Language</button>
      </div>

      <div id="lb-chips" class="mt-4 flex flex-wrap gap-2" v-show="lbMode === 'language' && availableLanguages.length">
        <button v-for="k in availableLanguages" :key="k" type="button" :aria-pressed="String(k === lbKey)" :class="['cursor-pointer rounded-full border px-3 py-1.5 text-xs font-semibold transition-colors duration-[120ms]', k === lbKey ? 'border-white bg-white text-black' : 'border-[#2E2E2E] bg-[#121212] text-[#C9C9C9] hover:border-white']" @click="selectLang(k)">{{ k }}</button>
      </div>

      <div class="mt-4 max-w-[860px]">
        <p v-if="error" class="m-0 rounded-[12px] border border-[#5A2B28] bg-[#1E1212] px-4 py-3 text-[13px] font-semibold text-[#F08080]" role="alert">{{ error }}</p>
        <p v-else-if="loading" class="m-0 font-mono text-[10.5px] uppercase tracking-[.08em] text-[#9A9A9A]">Loading leaderboard…</p>
        <ol v-else id="lb-list" class="m-0 grid list-none gap-2 p-0">
          <li v-for="(r, i) in rows" :key="r.id + i" :class="['flex items-center gap-3 rounded-[12px] border px-4 py-3', r.me ? 'border-white bg-[#121212] shadow-[0_1px_2px_rgba(17,17,17,.06)]' : 'border-[#262626] bg-[#121212]']">
            <span class="w-10 shrink-0 font-mono text-[12px] font-semibold text-[#9A9A9A]"># {{ i + 1 }}</span>
            <span :class="['grid h-8 w-8 shrink-0 place-items-center rounded-full text-[11px] font-bold', r.me ? 'bg-white text-black' : 'bg-[#2E2E2E] text-white']" aria-hidden="true">{{ initials2(r.id) }}</span>
            <span class="min-w-0 flex-1 truncate text-[13.5px] font-semibold text-white"><template v-if="r.me">@{{ r.id }} <span class="ml-1 rounded-full bg-white px-2 py-0.5 font-mono text-[9px] font-semibold uppercase tracking-[.05em] text-black">You</span></template><template v-else>@{{ r.id }}</template></span>
            <span class="hidden shrink-0 truncate text-xs text-[#9A9A9A] sm:block">{{ r.langs.join(', ') }}</span>
            <span class="shrink-0 font-mono text-[12.5px] font-semibold tabular-nums text-white">{{ fmtMin(r.minutes) }}</span>
          </li>
          <li v-if="!rows.length" class="rounded-[12px] border border-dashed border-[#2E2E2E] bg-[#121212] px-4 py-8 text-center text-[13px] text-[#9A9A9A]">No public leaderboard entries yet. Enable leaderboards in Settings → Permissions to appear here.</li>
        </ol>
      </div>
    </div>
  </div>
</template>
