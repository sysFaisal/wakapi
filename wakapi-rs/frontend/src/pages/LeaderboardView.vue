<script setup>
/* Leaderboard — replica of leaderboard.html. Data: live from the Rust
   /api/compat/wakatime/v1/leaders endpoint when it returns entries,
   otherwise the demo roster (LB_USERS + language shares from app.js). */
import { computed, onMounted, ref } from 'vue'
import { api } from '../lib/api.js'
import { fmtMin } from '../lib/charts.js'
import { SAMPLE_DATA } from '../lib/sample.js'

const LB_USERS = [
  { id: 'raka.mahendra', minutes: 13635, langs: ['TypeScript', 'Go'], me: true },
  { id: 'sinta.rahma', minutes: 11240, langs: ['Python', 'Rust'] },
  { id: 'bimo.prasetya', minutes: 9870, langs: ['Go', 'TypeScript'] },
  { id: 'dewi.lestari', minutes: 8615, langs: ['CSS', 'TypeScript'] },
  { id: 'agus.santoso', minutes: 7240, langs: ['Rust', 'Go'] },
  { id: 'rina.wijaya', minutes: 5985, langs: ['Python'] },
  { id: 'farhan.aldila', minutes: 4810, langs: ['TypeScript'] },
  { id: 'maya.putri', minutes: 3525, langs: ['CSS'] },
]
const LB_LANG_TOP = ['TypeScript', 'Python', 'Go', 'Rust', 'CSS']
const LB_LANG_SHARE = { TypeScript: [.72, .55, .61, .44, .38, .51, .66, .29], Python: [.18, .38, .12, .21, .17, .44, .14, .08], Go: [.06, .04, .24, .09, .31, .03, .11, .07], Rust: [.02, .02, .02, .18, .11, .01, .05, .31], CSS: [.02, .01, .01, .08, .03, .01, .04, .25] }

const lbMode = ref('total')
const lbKey = ref('')
const liveRows = ref(null) // rows from the backend, null = demo data

async function loadLive() {
  try {
    const r = await api.leaders()
    if (!r.ok || !r.body?.data?.length) return
    const rows = r.body.data.map(e => ({
      id: e.user?.id ?? e.user?.display_name ?? '',
      minutes: Math.round((e.running_total?.total_seconds || 0) / 60),
      langs: (e.running_total?.languages || []).slice(0, 2).map(l => l.name),
      me: r.body.current_user && e.user?.id === r.body.current_user.user?.id,
    })).filter(r => r.minutes > 0)
    if (rows.length) liveRows.value = rows
  } catch { /* demo fallback */ }
}

const rows = computed(() => {
  if (liveRows.value) {
    if (lbMode.value === 'language') {
      return liveRows.value
    }
    return [...liveRows.value].sort((a, b) => b.minutes - a.minutes)
  }
  if (lbMode.value === 'language') {
    const share = LB_LANG_SHARE[lbKey.value] || []
    return LB_USERS.map((u, i) => ({ id: u.id, me: !!u.me, minutes: Math.round(u.minutes * (share[i] || 0)), langs: u.langs }))
      .filter(r => r.minutes > 0).sort((x, y) => y.minutes - x.minutes)
  }
  return [...LB_USERS].map(u => ({ id: u.id, me: !!u.me, minutes: u.minutes, langs: u.langs })).sort((x, y) => y.minutes - x.minutes)
})

const chipsVisible = computed(() => lbMode.value === 'language' && !liveRows.value)
const chipKeys = LB_LANG_TOP

function setLbMode(m) { lbMode.value = m; if (m === 'language' && !lbKey.value) lbKey.value = 'TypeScript' }
function initials2(id) { return id.split('.').map(s => s[0] || '').join('').slice(0, 2).toUpperCase() }

function gotoSettingsPermissions() {
  window.__devscope.toast('Opening Settings → Permissions')
  window.location.hash = '#/settings?tab=permissions'
}

const lastUpdated = computed(() => {
  const d = new Date()
  const days = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
  const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
  return `${days[d.getDay()]}, ${d.getDate()} ${months[d.getMonth()]} ${d.getFullYear()} 19:00 UTC`
})

onMounted(loadLive)
</script>

<template>
  <div id="view-leaderboard" class="mx-auto max-w-[1240px] scroll-mt-[120px] pt-[26px]">
  <div class="max-[767px]:px-1">
    <div class="flex flex-wrap items-baseline gap-x-2.5 gap-y-1">
      <h2 class="m-0 mt-1.5 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">Leaderboard</h2>
      <span class="font-mono text-[11px] uppercase tracking-[.06em] text-[#9A9A9A]">(Last 30 days)</span>
    </div>
    <p class="m-0 mt-2 max-w-[720px] text-[13.5px] leading-[1.55] text-[#9A9A9A]">DevScope's leaderboard shows a ranking of the most active users on this server, given they opted in to get listed on the public leaderboard. Statistics are updated at least every 12 hours and are based on the users' total coding time in a pre-defined interval. To participate, go to <button type="button" class="cursor-pointer border-0 bg-transparent p-0 font-semibold text-white underline decoration-[#CFCdc8] underline-offset-2" @click="gotoSettingsPermissions">Settings → Permissions</button> and enable leaderboards.</p>

    <div class="mt-6 flex gap-5 border-b border-[#262626]" role="tablist" aria-label="Leaderboard ranking mode">
      <button type="button" role="tab" data-lbtab="total" @click="lbMode = 'total'" :aria-selected="String(lbMode === 'total')" :class="['cursor-pointer border-0 border-b-2 border-transparent bg-transparent px-1 py-1.5 font-disp text-[16px] font-semibold text-[#9A9A9A] transition-colors duration-[120ms] hover:text-white', lbMode === 'total' && 'lbtab-active']">Total</button>
      <button type="button" role="tab" data-lbtab="language" :aria-selected="String(lbMode === 'language')" :class="['cursor-pointer border-0 border-b-2 border-transparent bg-transparent px-1 py-1.5 font-disp text-[16px] font-semibold text-[#9A9A9A] transition-colors duration-[120ms] hover:text-white', lbMode === 'language' && 'lbtab-active']" @click="setLbMode('language')">By Language</button>
    </div>
    <div id="lb-chips" class="mt-4 flex flex-wrap gap-2" v-show="chipsVisible">
      <button v-for="k in chipKeys" :key="k" type="button" :aria-pressed="String(k === lbKey)" :class="['cursor-pointer rounded-full border px-3 py-1.5 text-xs font-semibold transition-colors duration-[120ms]', k === lbKey ? 'border-white bg-white text-black' : 'border-[#2E2E2E] bg-[#121212] text-[#C9C9C9] hover:border-white']" @click="lbKey = k">{{ k }}</button>
    </div>

    <div class="mt-4 max-w-[860px]">
      <ol id="lb-list" class="m-0 grid list-none gap-2 p-0">
        <li v-for="(r, i) in rows" :key="r.id + i" :class="['flex items-center gap-3 rounded-[12px] border px-4 py-3', r.me ? 'border-white bg-[#121212] shadow-[0_1px_2px_rgba(17,17,17,.06)]' : 'border-[#262626] bg-[#121212]']">
          <span class="w-10 shrink-0 font-mono text-[12px] font-semibold text-[#9A9A9A]"># {{ i + 1 }}</span>
          <span :class="['grid h-8 w-8 shrink-0 place-items-center rounded-full text-[11px] font-bold', r.me ? 'bg-white text-black' : 'bg-[#2E2E2E] text-white']" aria-hidden="true">{{ initials2(r.id) }}</span>
          <span class="min-w-0 flex-1 truncate text-[13.5px] font-semibold text-white"><template v-if="r.me">@{{ r.id }} <span class="ml-1 rounded-full bg-white px-2 py-0.5 font-mono text-[9px] font-semibold uppercase tracking-[.05em] text-black">You</span></template><template v-else>@{{ r.id }}</template></span>
          <span class="hidden shrink-0 truncate text-xs text-[#9A9A9A] sm:block">{{ r.langs.join(', ') }}</span>
          <span class="shrink-0 font-mono text-[12.5px] font-semibold tabular-nums text-white">{{ fmtMin(r.minutes) }}</span>
        </li>
        <li v-if="!rows.length" class="rounded-[12px] border border-dashed border-[#2E2E2E] bg-[#121212] px-4 py-8 text-center text-[13px] text-[#9A9A9A]">No ranked users for this view yet.</li>
      </ol>
      <p class="m-0 mt-4 font-mono text-[10.5px] uppercase tracking-[.06em] text-[#7A7A7A]">Last updated: {{ lastUpdated }} · demo data</p>
    </div>
  </div>
</div>
</template>
