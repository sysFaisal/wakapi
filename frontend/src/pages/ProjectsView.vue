<script setup>
/* Projects page — live data from GET /api/compat/wakatime/v1/users/current/projects
   merged with 90-day duration totals from GET /api/summary. No sample fallback. */
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../lib/api.js'
import { auth } from '../store/auth.js'
import { fmtMin, fmtPct, fmtDT, periodRange } from '../lib/charts.js'

const router = useRouter()
const query = ref('')
const loading = ref(true)
const error = ref('')
const projects = ref([])
const durations90d = ref(new Map())

const RAMP = ['#141414', '#1E1E1E', '#2E2E2E', '#4A4A4A', '#6B6B6B', '#A8A8A3', '#FFFFFF']

function utcTodayISO() {
  const d = new Date()
  return `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, '0')}-${String(d.getUTCDate()).padStart(2, '0')}`
}

async function loadLive() {
  loading.value = true
  error.value = ''
  try {
    const [from, to] = periodRange(90, utcTodayISO())
    // Run sequentially to avoid concurrent heavy SQLite scans on low-I/O hosts.
    const projRes = await api.projects()
    if (projRes.status === 401) {
      auth.clearLocal()
      router.replace({ path: '/login', query: { next: '/projects' } })
      return
    }
    if (!projRes.ok) {
      error.value = projRes.body?.error || `Failed to load projects (HTTP ${projRes.status}).`
      return
    }
    const sumRes = await api.summary({ from, to })
    if (sumRes.status === 401) {
      auth.clearLocal()
      router.replace({ path: '/login', query: { next: '/projects' } })
      return
    }
    const map = new Map()
    if (sumRes.ok && Array.isArray(sumRes.body?.projects)) {
      for (const item of sumRes.body.projects) {
        map.set(item.key, (item.total || 0) / 60)
      }
    }
    durations90d.value = map
    projects.value = Array.isArray(projRes.body?.data) ? projRes.body.data : []
  } catch {
    error.value = 'Cannot reach the server to load projects.'
  } finally {
    loading.value = false
  }
}

const rows = computed(() => {
  const q = query.value.trim().toLowerCase()
  return projects.value
    .map(p => ({
      name: p.name || p.id,
      first: p.created_at || '',
      last: p.last_heartbeat_at || '',
      lastHuman: p.human_readable_last_heartbeat_at || '',
      total: durations90d.value.get(p.name || p.id) || 0,
    }))
    .filter(r => !q || r.name.toLowerCase().includes(q))
    .sort((x, y) => (y.last || '').localeCompare(x.last || ''))
})

const grandTotal = computed(() => rows.value.reduce((s, r) => s + r.total, 0) || 1)
const maxTotal = computed(() => Math.max(1, ...rows.value.map(r => r.total)))

function tile(r) {
  const share = grandTotal.value ? (r.total / grandTotal.value) * 100 : 0
  const lvl = r.total > 0
    ? Math.min(RAMP.length - 1, Math.round((r.total / maxTotal.value) * (RAMP.length - 1)))
    : 0
  return {
    r,
    bg: RAMP[lvl],
    fg: lvl >= 4 ? 'text-black' : 'text-white',
    sub: lvl >= 4 ? 'text-[#3A3A3A]' : 'text-[#9A9A9A]',
    share,
  }
}

function gotoDashboard() {
  router.push('/')
}

onMounted(loadLive)
</script>

<template>
  <div id="view-projects" class="mx-auto max-w-[1240px] scroll-mt-[120px] pt-[26px]">
    <div class="max-[767px]:px-1">
      <h2 class="m-0 mt-1.5 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">Your Projects</h2>
      <p class="m-0 mt-2 max-w-[720px] text-[13.5px] leading-[1.55] text-[#9A9A9A]">Overview of your tracked projects, ordered by recent activity. Color intensity reflects tracked time over the last 90 days.</p>

      <form id="proj-search-form" class="mt-5 flex gap-2" role="search" @submit.prevent>
        <label class="sr-only" for="proj-search">Search projects</label>
        <div class="relative flex-1">
          <svg class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-[#7A7A7A]" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
          <input id="proj-search" v-model="query" type="search" placeholder="Search projects..." autocomplete="off" class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] pl-9 pr-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none">
        </div>
        <button type="submit" class="h-[40px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5]">Search</button>
      </form>

      <p v-if="error" class="m-0 mt-4 rounded-[12px] border border-[#5A2B28] bg-[#1E1212] px-4 py-3 text-[13px] font-semibold text-[#F08080]" role="alert">{{ error }}</p>
      <p v-else-if="loading" class="m-0 mt-4 font-mono text-[10.5px] uppercase tracking-[.08em] text-[#9A9A9A]">Loading projects…</p>
      <p v-else id="proj-count" class="m-0 mt-4 font-mono text-[10.5px] uppercase tracking-[.08em] text-[#9A9A9A]">{{ rows.length }} project{{ rows.length === 1 ? '' : 's' }}{{ query.trim() ? ` · matching "${query.trim()}"` : '' }}</p>

      <div v-if="!loading && !error" id="proj-grid" class="mt-3 grid grid-cols-1 gap-3 min-[640px]:grid-cols-2 min-[1024px]:grid-cols-3">
        <a v-for="t in rows.map(tile)" :key="t.r.name" href="#/" class="proj-tile block rounded-[12px] border border-[#262626] p-4" :style="{ background: t.bg }" :aria-label="`${t.r.name}: ${fmtMin(t.r.total)}`" @click.prevent="gotoDashboard">
          <span class="flex items-baseline justify-between gap-2">
            <span class="truncate text-[15px] font-semibold tracking-[-.01em]" :class="t.fg">{{ t.r.name }}</span>
            <span v-if="t.r.total > 0" class="shrink-0 font-mono text-[10px] uppercase tracking-[.06em]" :class="t.sub">{{ fmtPct(t.share) }}</span>
          </span>
          <span class="mt-1 block font-mono text-[11px]" :class="t.sub">{{ t.r.first ? fmtDT(t.r.first) : '' }}{{ t.r.lastHuman ? ` · last: ${t.r.lastHuman}` : '' }}</span>
          <span class="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs" :class="t.sub">
            <span class="font-semibold tabular-nums" :class="t.fg">{{ fmtMin(t.r.total) }}</span>
            <span>last 90 days</span>
          </span>
        </a>
      </div>

      <p v-if="!loading && !error && !rows.length" id="proj-empty" class="m-0 mt-6 rounded-[12px] border border-dashed border-[#2E2E2E] bg-[#121212] px-4 py-8 text-center text-[13px] text-[#9A9A9A]">
        {{ query.trim() ? 'No projects match that search.' : 'No tracked projects yet.' }}
      </p>
    </div>
  </div>
</template>
