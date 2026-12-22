<script setup>
/* Dashboard view — 1:1 replica of wakapife/dashboard/index.html grid plus a
   port of the render functions from app.js. All numbers are computed from a
   single event list: live backend heartbeats when available, otherwise the
   deterministic SAMPLE_DATA so the rendered result is identical to the demo. */
import { onMounted, ref, watch } from 'vue'
import { SAMPLE_DATA, ANCHOR } from '../lib/sample.js'
import { fetchEventsForDays } from '../lib/api.js'
import {
  PAGE_STATE, pageSlice, pagerHtml, fmtMin, fmtPct, esc, group, groupCount,
  periodRange, prevRange, inRange, sumMin, deltaHtml, caption,
  projectsMapSvg, donutSvg, treemapSvg, labelsMapSvg, timelineHtml, hourlySvg,
  langGreys, daysList,
} from '../lib/charts.js'
import { OSES, LABELS, CATEGORIES } from '../lib/sample.js'

const live = ref(false)        // true when dashboard renders live backend data
const DATA = ref(SAMPLE_DATA)  // active event list
const todayISO = ref(ANCHOR)   // "today" anchor for period math

const days = ref({ projects: 30, languages: 30, editors: 7, os: 7, labels: 30, categories: 30, timeline: 30, hourly: 1 })

function toast(msg) { window.__devscope.toast(msg) }

function el(id) { return document.getElementById(id) }

/* ---------- setCommon (app.js) ---------- */
function prevTotal(daysN) {
  return sumMin(DATA.value.filter(e => inRange(e, prevRange(daysN, todayISO.value))))
}
function setCommon(card, d, total, extraFoot) {
  el('total-' + card).textContent = fmtMin(total)
  el('caption-' + card).textContent = caption(d, todayISO.value)
  const prev = prevTotal(d)
  const foot = el('foot-' + card)
  foot.innerHTML = extraFoot !== undefined ? extraFoot : deltaHtml(total, prev)
  const pill = document.querySelector(`[data-pill-label="${card}"]`)
  if (pill) pill.textContent = d === 1 ? 'Today' : `Last ${d} days`
}
function srList(card, rows) { el('alt-' + card).innerHTML = '<ul>' + rows.map(r => `<li>${esc(r)}</li>`).join('') + '</ul>' }
function setPager(card, total) { const p = el('pager-' + card); if (p) p.innerHTML = pagerHtml(card, total) }
function bindTips(scopeSel, tipEl) {
  const scope = document.querySelector(scopeSel); if (!scope) return
  const show = e => {
    const host = e.closest('[data-tip-host]'); if (!host) return
    tipEl.textContent = ''
    tipEl.innerHTML = '<b>' + esc(e.getAttribute('data-tip').split('·')[0].trim()) + '</b><span>' + esc(e.getAttribute('data-tip')) + '</span>'
    tipEl.hidden = false
    const hr = host.getBoundingClientRect(), er = e.getBoundingClientRect()
    let x = er.left - hr.left + er.width / 2 - 70; x = Math.max(4, Math.min(x, hr.width - 190))
    tipEl.style.left = x + 'px'
    tipEl.style.top = '0px'
    tipEl.style.top = Math.max(0, er.top - hr.top - 86) + 'px'
  }
  const hide = () => { tipEl.hidden = true }
  scope.querySelectorAll('[data-tip]').forEach(t => {
    t.addEventListener('mouseenter', () => show(t)); t.addEventListener('mouseleave', hide)
    t.addEventListener('focus', () => show(t)); t.addEventListener('blur', hide)
  })
}
const tipOf = card => el('tip-' + card)
const filterDays = d => DATA.value.filter(e => inRange(e, periodRange(d, todayISO.value)))

/* ---------- per-card renderers (app.js port) ---------- */
function renderProjects(d) {
  const list = filterDays(d), total = sumMin(list)
  const allRows = group(list, 'project'); const rows = pageSlice('projects', allRows.slice(0, 6))
  el('chart-projects').innerHTML = projectsMapSvg(rows, total)
  setCommon('projects', d, total); setPager('projects', allRows.length)
  bindTips('#chart-projects', tipOf('projects'))
  srList('projects', rows.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
}
function renderLanguages(d) {
  const list = filterDays(d), total = sumMin(list)
  const rows = group(list, 'language').slice(0, 5)
  const shown = pageSlice('languages', rows)
  const greys = langGreys()
  el('chart-languages').innerHTML = `<div class="flex items-center gap-[18px]">${donutSvg(shown, total)}<div class="min-w-0 flex-1">${shown.map(([n, m], i) => `<div class="flex items-center gap-2 py-1.5 text-[13px] [&:not(:first-child)]:border-t [&:not(:first-child)]:border-[#1F1F1F]"><span class="h-[9px] w-[9px] flex-[0_0_9px] rounded-full" style="background:${greys[i] || '#2E2E2E'}"></span><span>${esc(n)}</span><span class="ml-auto whitespace-nowrap text-xs text-[#9A9A9A] tabular-nums">${fmtMin(m)}</span><span class="w-[52px] whitespace-nowrap text-right text-xs font-semibold tabular-nums">${fmtPct(total ? m / total * 100 : 0)}</span></div>`).join('')}</div></div>`
  setCommon('languages', d, total); setPager('languages', rows.length)
  srList('languages', rows.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
}
function renderEditors(d) {
  const list = filterDays(d), total = sumMin(list)
  const rows = group(list, 'editor').slice(0, 4)
  el('chart-editors').innerHTML = treemapSvg(pageSlice('editors', rows), total, 300, 118, 8)
  setCommon('editors', d, total); setPager('editors', rows.length)
  srList('editors', rows.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
  bindTips('#chart-editors', tipOf('editors'))
}
function renderOS(d) {
  const list = filterDays(d), total = sumMin(list)
  const map = new Map(group(list, 'os'))
  const rows = OSES.map(n => [n, map.get(n) || 0]).sort((a, b) => b[1] - a[1]).slice(0, 3)
  el('chart-os').innerHTML = treemapSvg(pageSlice('os', rows), total, 300, 118, 8)
  setCommon('os', d, total); setPager('os', rows.length)
  srList('os', rows.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
  bindTips('#chart-os', tipOf('os'))
}
function renderLabels(d) {
  const list = filterDays(d), total = sumMin(list)
  const mins = new Map(group(list, 'label')); const counts = new Map(groupCount(list, 'label'))
  const allRows = [...LABELS.map(n => [n, mins.get(n) || 0, counts.get(n) || 0])].sort((a, b) => b[1] - a[1])
  const rows = pageSlice('labels', allRows)
  el('chart-labels').innerHTML = labelsMapSvg(rows, total)
  setCommon('labels', d, total); setPager('labels', allRows.length)
  srList('labels', rows.map(([n, m, c]) => `${n}: ${c} events, ${fmtMin(m)}`))
  bindTips('#chart-labels', tipOf('labels'))
}
function renderCategories(d) {
  const list = filterDays(d), total = sumMin(list)
  const prevList = DATA.value.filter(e => inRange(e, prevRange(d, todayISO.value)))
  const cur = new Map(group(list, 'category')), prev = new Map(group(prevList, 'category'))
  const rows = CATEGORIES.map(n => [n, cur.get(n) || 0, prev.get(n) || 0]).sort((a, b) => b[1] - a[1])
  const catTotal = rows.length
  const shownRows = pageSlice('categories', rows)
  const ED_GREYS = ['#FFFFFF', '#9A9A9A', '#5A5A5A', '#2E2E2E']
  const LG = langGreys()
  const maxCat = Math.max(1, ...shownRows.map(r => r[1]))
  el('chart-categories').innerHTML = '<div>' + shownRows.map(([n, m, p], i) => {
    const pct = p > 0 ? ((m - p) / p * 100) : (m > 0 ? 100 : 0); const sign = pct >= 0 ? '+' : ''
    const cls = pct >= 0 ? 'font-semibold tabular-nums text-white underline decoration-white/40 underline-offset-4' : 'font-semibold tabular-nums text-[#9A9A9A]'
    const bw = (m / maxCat * 100).toFixed(1)
    const inside = m / maxCat > 0.42
    return `<div class="grid grid-cols-[108px_1fr_auto_auto] items-center gap-3 py-[7px] [&:not(:first-child)]:border-t [&:not(:first-child)]:border-[#1F1F1F]"><span class="overflow-hidden text-ellipsis whitespace-nowrap text-right text-[13px] font-medium">${esc(n)}</span><span class="relative h-[15px]"><span class="absolute inset-y-0 left-0 rounded" style="width:${bw}%;background:${LG[i] || ED_GREYS[0]}"></span></span><span class="m-0 whitespace-nowrap text-xs font-semibold tabular-nums text-white">${fmtMin(m)}</span><span class="${cls} min-w-[52px] text-right text-xs">${sign}${pct.toFixed(1)}%</span></div>`
  }).join('') + '</div>'
  setCommon('categories', d, total); setPager('categories', catTotal)
  srList('categories', rows.map(([n, m]) => `${n}: ${fmtMin(m)}, ${fmtPct(total ? m / total * 100 : 0)}`))
}
function renderTimeline(d) {
  const list = filterDays(d), total = sumMin(list)
  const { html } = timelineHtml(d, list, todayISO.value)
  el('chart-timeline').innerHTML = html
  setCommon('timeline', d, total)
  const ds = daysList(d, todayISO.value)
  const dayTotal = new Map(); const dayTop = new Map()
  for (const e of list) {
    const day = e.startedAt.slice(0, 10)
    dayTotal.set(day, (dayTotal.get(day) || 0) + e.minutes)
    if (!dayTop.has(day)) dayTop.set(day, new Map())
    const t = dayTop.get(day); t.set(e.project, (t.get(e.project) || 0) + e.minutes)
  }
  srList('timeline', ds.map(day => { const t = [...(dayTop.get(day) || new Map()).entries()].sort((a, b) => b[1] - a[1])[0]; return `${day}: ${fmtMin(dayTotal.get(day) || 0)}${t ? `, top project ${t[0]}` : ''}` }))
  bindTips('#chart-timeline', tipOf('timeline'))
}
function renderHourly(d) {
  const list = filterDays(d), total = sumMin(list)
  const { svg, peakH, byHour } = hourlySvg(list)
  el('chart-hourly').innerHTML = svg
  const peakRange = `${String(peakH).padStart(2, '0')}:00–${String(peakH + 1).padStart(2, '0')}:00`
  setCommon('hourly', d, total, `<span>Peak: <strong>${peakRange} · ${fmtMin(byHour[peakH])}</strong></span> <span>Period total ${fmtMin(total)}</span>`)
  srList('hourly', byHour.map((v, h) => `${String(h).padStart(2, '0')}:00: ${fmtMin(v)}`))
  bindTips('#chart-hourly', tipOf('hourly'))
}

const RENDER = { projects: renderProjects, languages: renderLanguages, editors: renderEditors, os: renderOS, labels: renderLabels, categories: renderCategories, timeline: renderTimeline, hourly: renderHourly }

/* ---------- single global period control (app.js syncAllPeriods) ---------- */
function syncAllPeriods(v) {
  for (const k in PAGE_STATE) delete PAGE_STATE[k]
  const sel = document.querySelectorAll('select[data-card]')
  const mapFor = (s) => {
    const opts = [...s.options].map(o => +o.value)
    if (opts.includes(v)) return v
    return v < 7 ? opts[0] : (v > 30 ? opts[opts.length - 1] : [...opts].sort((a, b) => Math.abs(a - v) - Math.abs(b - v))[0])
  }
  sel.forEach(s => {
    const card = s.getAttribute('data-card')
    const mapped = mapFor(s)
    s.value = String(mapped)
    days.value[card] = mapped
    RENDER[card](mapped)
  })
}
function onSelect(e) {
  const card = e.target.getAttribute('data-card')
  const v = +e.target.value
  if (card === 'projects') syncAllPeriods(v)
  else { days.value[card] = v; RENDER[card](v) }
}
function onPagerClick(e) {
  const btn = e.target.closest('[data-pager]'); if (!btn || btn.disabled) return
  const card = btn.getAttribute('data-pager')
  PAGE_STATE[card] = (PAGE_STATE[card] || 0) + (+btn.getAttribute('data-dir'))
  RENDER[card](days.value[card])
}

/* ---------- live data ---------- */
async function loadLive() {
  const today = new Date()
  const iso = `${today.getUTCFullYear()}-${String(today.getUTCMonth() + 1).padStart(2, '0')}-${String(today.getUTCDate()).padStart(2, '0')}`
  try {
    const events = await fetchEventsForDays(90, iso)
    if (events) {
      DATA.value = events
      todayISO.value = iso
      live.value = true
      renderAll()
    }
  } catch { /* fallback: sample data */ }
}

function renderAll() { syncAllPeriods(days.value.projects) }

onMounted(() => {
  renderAll()
  document.addEventListener('change', onSelect)
  document.addEventListener('click', onPagerClick)
  loadLive().then(() => { /* renderAll() inside loadLive when live */ })
})
</script>

<template>
  <!-- identical structure to wakapife/dashboard/index.html #view-dashboard -->
  <div id="view-dashboard" class="mx-auto max-w-[1240px] pt-[18px] max-[767px]:pt-[14px]"><div class="grid grid-cols-12 gap-4 [@media(min-width:768px)_and_(max-width:1179px)]:grid-cols-6 max-[767px]:grid-cols-1">
  <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-7 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-6 max-[767px]:col-span-1" id="card-projects" aria-labelledby="t-projects" style="--i:0"><header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h2 id="t-projects" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]"><svg class="flex-[0_0_12px] text-[#9A9A9A]" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/></svg>Projects</h2><div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg><span class="whitespace-nowrap font-medium" data-pill-label="projects">Last 30 days</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg><select id="sel-projects" data-card="projects" aria-label="Projects period" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px"><option value="1">Today</option><option value="7">Last 7 days</option><option value="30" selected>Last 30 days</option><option value="90">Last 90 days</option></select></div></header><div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] md:pt-[26px]"><p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p><p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-projects">—</p><p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-projects"></p><div class="relative" data-tip-host><div class="w-full " id="chart-projects" role="img" aria-label="Projects chart"></div><div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-projects" role="status" hidden></div></div><div id="pager-projects"></div><div class="sr-only" id="alt-projects"></div><p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[12px]" id="foot-projects"></p></div></section>
  <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-5 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-6 max-[767px]:col-span-1" id="card-languages" aria-labelledby="t-languages" style="--i:1"><header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h2 id="t-languages" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]"><svg class="flex-[0_0_12px] text-[#9A9A9A]" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/></svg>Languages</h2><div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]" style="display:none"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg><span class="whitespace-nowrap font-medium" data-pill-label="languages">Last 30 days</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg><select id="sel-languages" data-card="languages" aria-label="Languages period" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px"><option value="1">Today</option><option value="7">Last 7 days</option><option value="30" selected>Last 30 days</option><option value="90">Last 90 days</option></select></div></header><div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] md:pt-[26px]"><p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p><p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-languages">—</p><p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-languages"></p><div class="w-full mt-auto" id="chart-languages" role="img" aria-label="Languages chart"></div><div id="pager-languages"></div><div class="sr-only" id="alt-languages"></div><p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[10px]" id="foot-languages"></p></div></section>
  <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-4 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-3 max-[767px]:col-span-1" id="card-editors" aria-labelledby="t-editors" style="--i:2"><header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h2 id="t-editors" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]"><svg class="flex-[0_0_12px] text-[#9A9A9A]" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/></svg>Editors</h2><div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]" style="display:none"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg><span class="whitespace-nowrap font-medium" data-pill-label="editors">Last 7 days</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg><select id="sel-editors" data-card="editors" aria-label="Editors period" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px"><option value="1">Today</option><option value="7" selected>Last 7 days</option><option value="30">Last 30 days</option><option value="90">Last 90 days</option></select></div></header><div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] "><p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p><p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-editors">—</p><p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-editors"></p><div class="relative" data-tip-host><div class="w-full " id="chart-editors" role="img" aria-label="Editors chart"></div><div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-editors" role="status" hidden></div></div><div id="pager-editors"></div><div class="sr-only" id="alt-editors"></div><p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[12px]" id="foot-editors"></p></div></section>
  <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-4 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-3 max-[767px]:col-span-1" id="card-os" aria-labelledby="t-os" style="--i:3"><header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h2 id="t-os" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]"><svg class="flex-[0_0_12px] text-[#9A9A9A]" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/></svg>Operating Systems</h2><div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]" style="display:none"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg><span class="whitespace-nowrap font-medium" data-pill-label="os">Last 7 days</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg><select id="sel-os" data-card="os" aria-label="Os period" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px"><option value="1">Today</option><option value="7" selected>Last 7 days</option><option value="30">Last 30 days</option><option value="90">Last 90 days</option></select></div></header><div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] "><p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p><p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-os">—</p><p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-os"></p><div class="relative" data-tip-host><div class="w-full " id="chart-os" role="img" aria-label="Operating Systems chart"></div><div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-os" role="status" hidden></div></div><div id="pager-os"></div><div class="sr-only" id="alt-os"></div><p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[12px]" id="foot-os"></p></div></section>
  <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-4 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-3 max-[767px]:col-span-1" id="card-labels" aria-labelledby="t-labels" style="--i:4"><header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h2 id="t-labels" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]"><svg class="flex-[0_0_12px] text-[#9A9A9A]" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/></svg>Labels</h2><div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]" style="display:none"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg><span class="whitespace-nowrap font-medium" data-pill-label="labels">Last 30 days</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg><select id="sel-labels" data-card="labels" aria-label="Labels period" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px"><option value="1">Today</option><option value="7">Last 7 days</option><option value="30" selected>Last 30 days</option><option value="90">Last 90 days</option></select></div></header><div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] "><p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p><p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-labels">—</p><p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-labels"></p><div class="relative" data-tip-host><div class="w-full " id="chart-labels" role="img" aria-label="Labels chart"></div><div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-labels" role="status" hidden></div></div><div id="pager-labels"></div><div class="sr-only" id="alt-labels"></div><p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[12px]" id="foot-labels"></p></div></section>
  <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-5 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-6 max-[767px]:col-span-1" id="card-categories" aria-labelledby="t-categories" style="--i:5"><header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h2 id="t-categories" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]"><svg class="flex-[0_0_12px] text-[#9A9A9A]" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/></svg>Categories</h2><div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]" style="display:none"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg><span class="whitespace-nowrap font-medium" data-pill-label="categories">Last 30 days</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg><select id="sel-categories" data-card="categories" aria-label="Categories period" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px"><option value="1">Today</option><option value="7">Last 7 days</option><option value="30" selected>Last 30 days</option><option value="90">Last 90 days</option></select></div></header><div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] md:pt-[22px]"><p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p><p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-categories">—</p><p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-categories"></p><div class="w-full mt-auto" id="chart-categories" role="img" aria-label="Categories chart"></div><div id="pager-categories"></div><div class="sr-only" id="alt-categories"></div><p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[10px]" id="foot-categories"></p></div></section>
  <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-7 [@media(min-width:768px)_and_(max-width:1179px)]:col-span-6 max-[767px]:col-span-1" id="card-timeline" aria-labelledby="t-timeline" style="--i:6"><header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h2 id="t-timeline" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]"><svg class="flex-[0_0_12px] text-[#9A9A9A]" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/></svg>Timeline</h2><div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]" style="display:none"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg><span class="whitespace-nowrap font-medium" data-pill-label="timeline">Last 30 days</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg><select id="sel-timeline" data-card="timeline" aria-label="Timeline period" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px"><option value="7">Last 7 days</option><option value="14">Last 14 days</option><option value="30" selected>Last 30 days</option></select></div></header><div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] "><p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p><p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-timeline">—</p><p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-timeline"></p><div class="relative" data-tip-host><div class="w-full " id="chart-timeline" role="img" aria-label="Timeline chart"></div><div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-timeline" role="status" hidden></div></div><div class="sr-only" id="alt-timeline"></div><p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[10px]" id="foot-timeline"></p></div></section>
  <section class="card-enter flex flex-col overflow-hidden rounded-[18px] border border-[#262626] bg-[#121212] shadow-[0_1px_2px_rgba(0,0,0,.5)] transition-[border-color,box-shadow,background-color] duration-[120ms] hover:border-[#3A3A3A] hover:shadow-[0_2px_6px_rgba(0,0,0,.6)] col-span-12 hidden" id="card-hourly" aria-labelledby="t-hourly" style="--i:7"><header class="flex min-h-[44px] items-center justify-between gap-3 border-b border-[#262626] bg-[#141414] px-[14px] py-[9px]"><h2 id="t-hourly" class="m-0 flex items-center gap-[7px] font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]"><svg class="flex-[0_0_12px] text-[#9A9A9A]" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/></svg>Hourly Breakdown</h2><div class="relative inline-flex h-[29px] flex-[0_0_auto] cursor-pointer items-center gap-[6px] rounded-full border border-[#2E2E2E] bg-[#121212] px-[10px] text-xs text-white transition-colors duration-[120ms] hover:border-[#4A4A4A]" style="display:none"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="3.5" y="5" width="17" height="16" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/></svg><span class="whitespace-nowrap font-medium" data-pill-label="hourly">Today</span><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg><select id="sel-hourly" data-card="hourly" aria-label="Hourly period" class="absolute inset-0 h-full w-full cursor-pointer opacity-0" style="font-size:16px"><option value="1" selected>Today</option><option value="7">Last 7 days</option><option value="30">Last 30 days</option></select></div></header><div class="flex flex-1 flex-col px-4 pb-4 pt-[14px] max-[767px]:px-[14px] max-[767px]:pb-[15px] max-[767px]:pt-[13px] "><p class="m-0 text-[12.5px] text-[#9A9A9A]">Total tracked time</p><p class="mx-0 mb-[1px] mt-[3px] font-disp text-[26px] font-semibold leading-[1.15] tracking-[-.02em] tabular-nums max-[767px]:text-[23px]" id="total-hourly">—</p><p class="m-0 mb-[10px] text-xs text-[#9A9A9A]" id="caption-hourly"></p><div class="relative" data-tip-host><div class="w-full " id="chart-hourly" role="img" aria-label="Hourly Breakdown chart"></div><div class="pointer-events-none absolute z-[5] max-w-[230px] rounded-xl border border-[#262626] bg-[#121212] px-3 py-[10px] text-[12.5px] shadow-[0_10px_28px_rgba(0,0,0,.6)] [&>b]:block [&>b]:mb-0.5 [&>span]:text-[#9A9A9A]" id="tip-hourly" role="status" hidden></div></div><div class="sr-only" id="alt-hourly"></div><p class="m-0 flex flex-wrap items-baseline gap-x-[14px] gap-y-1 border-t border-[#262626] text-[12.5px] text-[#9A9A9A] pt-[10px]" id="foot-hourly"></p></div></section>
  </div></div>
</template>
