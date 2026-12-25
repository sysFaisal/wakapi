<script setup>
/* Dashboard view — powered directly by GET /api/summary (current + previous
   period) with zero sample/dummy fallback and proper 401 redirect. */
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api, itemsToRows, sumSecondsMinutes } from '../lib/api.js'
import { auth } from '../store/auth.js'
import {
  PAGE_STATE, pageSlice, pagerHtml, fmtMin, fmtPct, esc,
  periodRange, prevRange, deltaHtml, caption,
  projectsMapSvg, donutSvg, treemapSvg, labelsMapSvg, langGreys,
} from '../lib/charts.js'

const router = useRouter()
const periodDays = ref(30)
const loading = ref(true)
const error = ref('')
const todayISO = ref(utcTodayISO())
const curSummary = ref(null)
const prevSummary = ref(null)

function utcTodayISO() {
  const d = new Date()
  return `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, '0')}-${String(d.getUTCDate()).padStart(2, '0')}`
}

function el(id) { return document.getElementById(id) }

function setCommon(card, d, total, prev, extraFoot) {
  const t = el('total-' + card)
  const c = el('caption-' + card)
  const f = el('foot-' + card)
  if (t) t.textContent = fmtMin(total)
  if (c) c.textContent = caption(d, todayISO.value)
  if (f) f.innerHTML = extraFoot !== undefined ? extraFoot : deltaHtml(total, prev)
  const pill = document.querySelector(`[data-pill-label="${card}"]`)
  if (pill) pill.textContent = d === 1 ? 'Today' : `Last ${d} days`
}
function srList(card, rows) {
  const target = el('alt-' + card)
  if (target) target.innerHTML = '<ul>' + rows.map(r => `<li>${esc(r)}</li>`).join('') + '</ul>'
}
function setPager(card, total) {
  const p = el('pager-' + card)
  if (p) p.innerHTML = total > 0 ? pagerHtml(card, total) : ''
}
function bindTips(scopeSel, tipEl) {
  const scope = document.querySelector(scopeSel)
  if (!scope || !tipEl) return
  const show = e => {
    const host = e.closest('[data-tip-host]')
    if (!host) return
    const txt = e.getAttribute('data-tip') || ''
    tipEl.innerHTML = '<b>' + esc(txt.split('·')[0].trim()) + '</b><span>' + esc(txt) + '</span>'
    tipEl.hidden = false
    const hr = host.getBoundingClientRect()
    const er = e.getBoundingClientRect()
    let x = er.left - hr.left + er.width / 2 - 70
    x = Math.max(4, Math.min(x, hr.width - 190))
    tipEl.style.left = x + 'px'
    tipEl.style.top = Math.max(0, er.top - hr.top - 86) + 'px'
  }
  const hide = () => { tipEl.hidden = true }
  scope.querySelectorAll('[data-tip]').forEach(t => {
    t.addEventListener('mouseenter', () => show(t))
    t.addEventListener('mouseleave', hide)
    t.addEventListener('focus', () => show(t))
    t.addEventListener('blur', hide)
  })
}
const tipOf = card => el('tip-' + card)

function summaryTotal(s) {
  if (!s) return 0
  return sumSecondsMinutes(s.projects || s.languages || s.editors || [])
}

function renderProjects(d) {
  const allRows = itemsToRows(curSummary.value?.projects)
  const total = sumSecondsMinutes(curSummary.value?.projects)
  const prev = sumSecondsMinutes(prevSummary.value?.projects)
  const rows = pageSlice('projects', allRows)
  const target = el('chart-projects')
  if (target) target.innerHTML = projectsMapSvg(rows, total)
  setCommon('projects', d, total, prev)
  setPager('projects', allRows.length)
  bindTips('#chart-projects', tipOf('projects'))
  srList('projects', rows.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
}

function renderLanguages(d) {
  const allRows = itemsToRows(curSummary.value?.languages)
  const total = sumSecondsMinutes(curSummary.value?.languages)
  const prev = sumSecondsMinutes(prevSummary.value?.languages)
  const shown = pageSlice('languages', allRows)
  const greys = langGreys()
  const target = el('chart-languages')
  if (target) {
    if (!shown.length) {
      target.innerHTML = `<div class="flex h-[142px] items-center justify-center rounded-[10px] border border-dashed border-[#2E2E2E] text-xs text-[#9A9A9A]">No language activity in this period.</div>`
    } else {
      target.innerHTML = `<div class="flex items-center gap-[18px]">${donutSvg(shown, total)}<div class="min-w-0 flex-1">${shown.map(([n, m], i) => `<div class="flex items-center gap-2 py-1.5 text-[13px] [&:not(:first-child)]:border-t [&:not(:first-child)]:border-[#1F1F1F]"><span class="h-[9px] w-[9px] flex-[0_0_9px] rounded-full" style="background:${greys[i] || '#2E2E2E'}"></span><span class="truncate">${esc(n)}</span><span class="ml-auto whitespace-nowrap text-xs text-[#9A9A9A] tabular-nums">${fmtMin(m)}</span><span class="w-[52px] whitespace-nowrap text-right text-xs font-semibold tabular-nums">${fmtPct(total ? m / total * 100 : 0)}</span></div>`).join('')}</div></div>`
    }
  }
  setCommon('languages', d, total, prev)
  setPager('languages', allRows.length)
  srList('languages', shown.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
}

function renderEditors(d) {
  const allRows = itemsToRows(curSummary.value?.editors)
  const total = sumSecondsMinutes(curSummary.value?.editors)
  const prev = sumSecondsMinutes(prevSummary.value?.editors)
  const shown = pageSlice('editors', allRows)
  const target = el('chart-editors')
  if (target) target.innerHTML = treemapSvg(shown, total, 300, 118, 8)
  setCommon('editors', d, total, prev)
  setPager('editors', allRows.length)
  srList('editors', shown.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
  bindTips('#chart-editors', tipOf('editors'))
}

function renderOS(d) {
  const allRows = itemsToRows(curSummary.value?.operating_systems)
  const total = sumSecondsMinutes(curSummary.value?.operating_systems)
  const prev = sumSecondsMinutes(prevSummary.value?.operating_systems)
  const shown = pageSlice('os', allRows)
  const target = el('chart-os')
  if (target) target.innerHTML = treemapSvg(shown, total, 300, 118, 8)
  setCommon('os', d, total, prev)
  setPager('os', allRows.length)
  srList('os', shown.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
  bindTips('#chart-os', tipOf('os'))
}

function renderLabels(d) {
  const allRows = itemsToRows(curSummary.value?.labels)
  const total = sumSecondsMinutes(curSummary.value?.labels)
  const prev = sumSecondsMinutes(prevSummary.value?.labels)
  const shown = pageSlice('labels', allRows).map(([n, m]) => [n, m, null])
  const target = el('chart-labels')
  if (target) target.innerHTML = labelsMapSvg(shown, total)
  setCommon('labels', d, total, prev)
  setPager('labels', allRows.length)
  srList('labels', shown.map(([n, m]) => `${n}: ${fmtMin(m)}`))
  bindTips('#chart-labels', tipOf('labels'))
}

function renderCategories(d) {
  const curItems = itemsToRows(curSummary.value?.categories)
  const prevMap = new Map(itemsToRows(prevSummary.value?.categories))
  const total = sumSecondsMinutes(curSummary.value?.categories)
  const prev = sumSecondsMinutes(prevSummary.value?.categories)
  const allRows = curItems.map(([n, m]) => [n, m, prevMap.get(n) || 0])
  const shownRows = pageSlice('categories', allRows)
  const LG = langGreys()
  const maxCat = Math.max(1, ...shownRows.map(r => r[1]))
  const target = el('chart-categories')
  if (target) {
    if (!shownRows.length) {
      target.innerHTML = `<div class="flex h-[118px] items-center justify-center rounded-[10px] border border-dashed border-[#2E2E2E] text-xs text-[#9A9A9A]">No category activity in this period.</div>`
    } else {
      target.innerHTML = '<div>' + shownRows.map(([n, m, p], i) => {
        const pct = p > 0 ? ((m - p) / p * 100) : (m > 0 ? 100 : 0)
        const sign = pct >= 0 ? '+' : ''
        const cls = pct >= 0 ? 'font-semibold tabular-nums text-white underline decoration-white/40 underline-offset-4' : 'font-semibold tabular-nums text-[#9A9A9A]'
        const bw = (m / maxCat * 100).toFixed(1)
        return `<div class="grid grid-cols-[120px_1fr_auto_auto] items-center gap-3 py-[7px] [&:not(:first-child)]:border-t [&:not(:first-child)]:border-[#1F1F1F]"><span class="overflow-hidden text-ellipsis whitespace-nowrap text-right text-[13px] font-medium">${esc(n)}</span><span class="relative h-[15px]"><span class="absolute inset-y-0 left-0 rounded" style="width:${bw}%;background:${LG[i] || '#2E2E2E'}"></span></span><span class="m-0 whitespace-nowrap text-xs font-semibold tabular-nums text-white">${fmtMin(m)}</span><span class="${cls} min-w-[52px] text-right text-xs">${sign}${pct.toFixed(1)}%</span></div>`
      }).join('') + '</div>'
    }
  }
  setCommon('categories', d, total, prev)
  setPager('categories', allRows.length)
  srList('categories', shownRows.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
}

function renderMachines(d) {
  const machines = itemsToRows(curSummary.value?.machines)
  const branches = itemsToRows(curSummary.value?.branches)
  const total = summaryTotal(curSummary.value)
  const prev = summaryTotal(prevSummary.value)
  const target = el('chart-machines')
  const LG = langGreys()
  if (target) {
    const sections = []
    if (machines.length) {
      const mMax = Math.max(1, ...machines.map(r => r[1]))
      sections.push(`<div><p class="m-0 mb-2 font-mono text-[10px] uppercase tracking-[.08em] text-[#9A9A9A]">Machines</p>${machines.slice(0, 5).map(([n, m], i) => `<div class="grid grid-cols-[130px_1fr_auto] items-center gap-3 py-1.5 [&:not(:first-child)]:border-t [&:not(:first-child)]:border-[#1F1F1F]"><span class="truncate text-[13px] font-medium text-white">${esc(n)}</span><span class="relative h-[12px]"><span class="absolute inset-y-0 left-0 rounded" style="width:${(m / mMax * 100).toFixed(1)}%;background:${LG[i] || '#2E2E2E'}"></span></span><span class="whitespace-nowrap text-xs font-semibold tabular-nums text-white">${fmtMin(m)}</span></div>`).join('')}</div>`)
    }
    if (branches.length) {
      const bMax = Math.max(1, ...branches.map(r => r[1]))
      sections.push(`<div class="${machines.length ? 'mt-4 pt-3 border-t border-[#262626]' : ''}"><p class="m-0 mb-2 font-mono text-[10px] uppercase tracking-[.08em] text-[#9A9A9A]">Top Branches</p>${branches.slice(0, 5).map(([n, m], i) => `<div class="grid grid-cols-[130px_1fr_auto] items-center gap-3 py-1.5 [&:not(:first-child)]:border-t [&:not(:first-child)]:border-[#1F1F1F]"><span class="truncate font-mono text-[12px] text-white">${esc(n)}</span><span class="relative h-[12px]"><span class="absolute inset-y-0 left-0 rounded" style="width:${(m / bMax * 100).toFixed(1)}%;background:${LG[i] || '#2E2E2E'}"></span></span><span class="whitespace-nowrap text-xs font-semibold tabular-nums text-white">${fmtMin(m)}</span></div>`).join('')}</div>`)
    }
    target.innerHTML = sections.length
      ? sections.join('')
      : `<div class="flex h-[120px] items-center justify-center rounded-[10px] border border-dashed border-[#2E2E2E] text-xs text-[#9A9A9A]">No machine or branch activity in this period.</div>`
  }
  const extra = `<span>${machines.length} machine${machines.length === 1 ? '' : 's'}</span> <span>${branches.length} branch${branches.length === 1 ? '' : 'es'}</span>`
  setCommon('machines', d, total, prev, extra)
}

const RENDER = {
  projects: renderProjects,
  languages: renderLanguages,
  editors: renderEditors,
  os: renderOS,
  labels: renderLabels,
  categories: renderCategories,
  machines: renderMachines,
}

function renderAll() {
  const d = periodDays.value
  Object.keys(RENDER).forEach(k => RENDER[k](d))
}

function intervalParams(d) {
  if (d === 1) return { interval: 'today' }
  if (d === 7) return { interval: 'last_7_days' }
  if (d === 30) return { interval: 'last_30_days' }
  const [from, to] = periodRange(d, todayISO.value)
  return { from, to }
}

function prevIntervalParams(d) {
  if (d === 1) return { interval: 'yesterday' }
  const [from, to] = prevRange(d, todayISO.value)
  return { from, to }
}

async function loadPeriod(d) {
  periodDays.value = d
  for (const k in PAGE_STATE) delete PAGE_STATE[k]
  loading.value = true
  error.value = ''
  todayISO.value = utcTodayISO()
  try {
    // Run sequentially to avoid concurrent heavy SQLite scans on low-I/O hosts.
    const cur = await api.summary(intervalParams(d))
    if (cur.status === 401) {
      auth.clearLocal()
      router.replace({ path: '/login', query: { next: '/' } })
      return
    }
    if (!cur.ok) {
      error.value = cur.body?.error || `Failed to load summary (HTTP ${cur.status}).`
      return
    }
    const prev = await api.summary(prevIntervalParams(d))
    if (prev.status === 401) {
      auth.clearLocal()
      router.replace({ path: '/login', query: { next: '/' } })
      return
    }
    curSummary.value = cur.body || {}
    prevSummary.value = prev.ok ? (prev.body || {}) : null
    renderAll()
  } catch {
    error.value = 'Cannot reach the server to load coding activity.'
  } finally {
    loading.value = false
  }
}

function onPeriodChange(e) {
  loadPeriod(+e.target.value)
}

function onPagerClick(e) {
  const btn = e.target.closest('[data-pager]')
  if (!btn || btn.disabled) return
  const card = btn.getAttribute('data-pager')
  PAGE_STATE[card] = (PAGE_STATE[card] || 0) + (+btn.getAttribute('data-dir'))
  if (RENDER[card]) RENDER[card](periodDays.value)
}

onMounted(() => {
  document.addEventListener('click', onPagerClick)
  loadPeriod(periodDays.value)
})

onBeforeUnmount(() => {
  document.removeEventListener('click', onPagerClick)
})
</script>

<template>
  <div id="view-dashboard" class="mx-auto max-w-[1240px] pt-[18px] max-[767px]:pt-[14px]">
    <p v-if="error" class="m-0 mb-4 rounded-[12px] border border-[#5A2B28] bg-[#1E1212] px-4 py-3 text-[13px] font-semibold text-[#F08080]" role="alert">{{ error }}</p>
    <p v-else-if="loading && !curSummary" class="m-0 mb-4 text-xs font-mono uppercase tracking-[.06em] text-[#9A9A9A]">Loading live activity…</p>
    <div class="grid grid-cols-12 gap-4 [@media(min-width:768px)_and_(max-width:1179px)]:grid-cols-6 max-[767px]:grid-cols-1">
      <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-7 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-6 max-[767px]:col-span-1" id="card-projects" aria-labelledby="t-projects" style="--i:0">
        <header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
          <h2 id="t-projects" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Projects</h2>
          <div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]">
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg>
            <span class="whitespace-nowrap font-medium" data-pill-label="projects">{{ periodDays === 1 ? 'Today' : `Last ${periodDays} days` }}</span>
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg>
            <select id="sel-projects" data-card="projects" aria-label="Period" :value="periodDays" @change="onPeriodChange" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px">
              <option value="1">Today</option>
              <option value="7">Last 7 days</option>
              <option value="30">Last 30 days</option>
              <option value="90">Last 90 days</option>
            </select>
          </div>
        </header>
        <div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] md:pt-[26px]">
          <p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p>
          <p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-projects">—</p>
          <p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-projects"></p>
          <div class="relative" data-tip-host>
            <div class="w-full" id="chart-projects" role="img" aria-label="Projects chart"></div>
            <div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-projects" role="status" hidden></div>
          </div>
          <div id="pager-projects"></div>
          <div class="sr-only" id="alt-projects"></div>
          <p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[12px]" id="foot-projects"></p>
        </div>
      </section>

      <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-5 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-6 max-[767px]:col-span-1" id="card-languages" aria-labelledby="t-languages" style="--i:1">
        <header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
          <h2 id="t-languages" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Languages</h2>
        </header>
        <div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] md:pt-[26px]">
          <p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p>
          <p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-languages">—</p>
          <p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-languages"></p>
          <div class="w-full mt-auto" id="chart-languages" role="img" aria-label="Languages chart"></div>
          <div id="pager-languages"></div>
          <div class="sr-only" id="alt-languages"></div>
          <p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[10px]" id="foot-languages"></p>
        </div>
      </section>

      <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-4 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-3 max-[767px]:col-span-1" id="card-editors" aria-labelledby="t-editors" style="--i:2">
        <header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
          <h2 id="t-editors" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Editors</h2>
        </header>
        <div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px]">
          <p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p>
          <p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-editors">—</p>
          <p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-editors"></p>
          <div class="relative" data-tip-host>
            <div class="w-full" id="chart-editors" role="img" aria-label="Editors chart"></div>
            <div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-editors" role="status" hidden></div>
          </div>
          <div id="pager-editors"></div>
          <div class="sr-only" id="alt-editors"></div>
          <p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[12px]" id="foot-editors"></p>
        </div>
      </section>

      <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-4 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-3 max-[767px]:col-span-1" id="card-os" aria-labelledby="t-os" style="--i:3">
        <header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
          <h2 id="t-os" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Operating Systems</h2>
        </header>
        <div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px]">
          <p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p>
          <p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-os">—</p>
          <p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-os"></p>
          <div class="relative" data-tip-host>
            <div class="w-full" id="chart-os" role="img" aria-label="Operating Systems chart"></div>
            <div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-os" role="status" hidden></div>
          </div>
          <div id="pager-os"></div>
          <div class="sr-only" id="alt-os"></div>
          <p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[12px]" id="foot-os"></p>
        </div>
      </section>

      <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-4 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-3 max-[767px]:col-span-1" id="card-labels" aria-labelledby="t-labels" style="--i:4">
        <header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
          <h2 id="t-labels" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Labels</h2>
        </header>
        <div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px]">
          <p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p>
          <p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-labels">—</p>
          <p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-labels"></p>
          <div class="relative" data-tip-host>
            <div class="w-full" id="chart-labels" role="img" aria-label="Labels chart"></div>
            <div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-labels" role="status" hidden></div>
          </div>
          <div id="pager-labels"></div>
          <div class="sr-only" id="alt-labels"></div>
          <p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[12px]" id="foot-labels"></p>
        </div>
      </section>

      <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-5 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-6 max-[767px]:col-span-1" id="card-categories" aria-labelledby="t-categories" style="--i:5">
        <header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
          <h2 id="t-categories" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Categories</h2>
        </header>
        <div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] md:pt-[22px]">
          <p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p>
          <p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-categories">—</p>
          <p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-categories"></p>
          <div class="w-full mt-auto" id="chart-categories" role="img" aria-label="Categories chart"></div>
          <div id="pager-categories"></div>
          <div class="sr-only" id="alt-categories"></div>
          <p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[10px]" id="foot-categories"></p>
        </div>
      </section>

      <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-7 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-6 max-[767px]:col-span-1" id="card-machines" aria-labelledby="t-machines" style="--i:6">
        <header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]">
          <h2 id="t-machines" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Machines &amp; Branches</h2>
        </header>
        <div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px]">
          <p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p>
          <p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-machines">—</p>
          <p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-machines"></p>
          <div class="w-full flex-1" id="chart-machines" role="img" aria-label="Machines and branches breakdown"></div>
          <p class="m-0 mt-3 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[10px]" id="foot-machines"></p>
        </div>
      </section>
    </div>
  </div>
</template>
