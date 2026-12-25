<script setup>
/* App shell: sidebar, mobile drawer, breadcrumb. User chip reflects the
   signed-in account from /api/auth/me. */
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { auth, initials } from '../store/auth.js'

const route = useRoute()
const router = useRouter()

const nav = computed(() => route.meta.nav || 'overview')
const crumb = computed(() => route.meta.crumb || 'DevScope')

const userName = computed(() => (auth.user ? auth.user.id : 'Guest'))
const userRole = computed(() => (auth.user ? (auth.user.is_admin ? 'Administrator' : 'Member') : 'Not signed in'))
const userInbox = computed(() => initials(userName.value))

/* ---------- drawer ---------- */
const drawerOpen = ref(false)
const sidebar = ref(null)
const menuBtn = ref(null)
const drawerClose = ref(null)
let lastFocus = null

function focusables() {
  return [...sidebar.value.querySelectorAll('a,button,[tabindex]:not([tabindex="-1"])')]
    .filter(el => !el.disabled && el.offsetParent !== null)
}
function openDrawer() {
  lastFocus = document.activeElement
  drawerOpen.value = true
  menuBtn.value.setAttribute('aria-expanded', 'true')
  document.body.style.overflow = 'hidden'
  nextTick(() => { (drawerClose.value || sidebar.value.querySelector('a')).focus() })
}
function closeDrawer() {
  if (!drawerOpen.value) return
  drawerOpen.value = false
  menuBtn.value.setAttribute('aria-expanded', 'false')
  document.body.style.overflow = ''
  if (lastFocus) lastFocus.focus()
}
function onKeydown(e) {
  if (!drawerOpen.value) return
  if (e.key === 'Escape') { closeDrawer(); return }
  if (e.key === 'Tab') {
    const f = focusables(); if (!f.length) return
    const first = f[0], last = f[f.length - 1]
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus() }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus() }
  }
}
function toast(msg) { window.__devscope.toast(msg) }

/* Resources submenu — open when a Resources sub-page is active. */
const resOpen = ref(['view-resources', 'view-setup', 'view-apidocs'].includes(nav.value))
watchNav()
function watchNav() {
  if (['view-resources', 'view-setup', 'view-apidocs'].includes(nav.value)) resOpen.value = true
}

async function logout() {
  await auth.logout()
  router.push('/login')
}

onMounted(() => document.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => document.removeEventListener('keydown', onKeydown))

defineExpose({ closeDrawer })
</script>

<template>
  <a class="absolute -left-[9999px] top-0 z-[100] rounded-b-xl border border-[#2E2E2E] bg-[#121212] px-4 py-3 text-sm font-semibold focus:left-[14px]" href="#/">Skip to content</a>
  <h1 class="sr-only">DevScope activity overview</h1>
  <button ref="menuBtn" class="sticky top-0 z-[60] hidden h-[52px] w-full items-center gap-2 border-0 border-b border-[#262626] bg-[#0A0A0A] px-4 text-left font-sans text-sm font-semibold cursor-pointer max-[767px]:flex" id="menuBtn" type="button" aria-controls="sidebar" aria-expanded="false" @click="openDrawer()"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg><span>Menu</span></button>
  <div class="fixed inset-0 z-[70] bg-[rgba(20,20,18,.38)]" id="scrim" v-show="drawerOpen" @click="closeDrawer()"></div>
  <div class="m-0 flex min-h-screen bg-[#0A0A0A]">
  <aside :class="['sticky top-0 flex h-screen max-h-screen w-[232px] flex-[0_0_232px] flex-col overflow-auto border-r border-[#262626] bg-[#0A0A0A] p-[16px_12px_12px] max-[767px]:fixed max-[767px]:inset-y-0 max-[767px]:left-0 max-[767px]:z-[80] max-[767px]:h-auto max-[767px]:max-h-none max-[767px]:w-[272px] max-[767px]:-translate-x-[105%] max-[767px]:transition-transform max-[767px]:duration-150 max-[767px]:shadow-[0_20px_50px_rgba(20,20,18,.25)]', drawerOpen ? 'drawer-open' : '']" id="sidebar" ref="sidebar" aria-label="DevScope navigation">
  <button ref="drawerClose" class="ml-auto hidden h-11 w-11 cursor-pointer place-items-center rounded-xl border border-[#262626] bg-[#121212] max-[767px]:grid" id="drawerClose" type="button" aria-label="Close navigation" @click="closeDrawer()"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
  <div class="mb-4 flex items-center gap-[9px] rounded-xl border border-[#262626] bg-[#121212] px-[10px] py-2 [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:p-2"><span class="relative grid h-8 w-8 flex-[0_0_32px] place-items-center rounded-full bg-white text-xs font-semibold tracking-[.02em] text-black" aria-hidden="true">{{ userInbox }}<span class="absolute -bottom-px -right-px h-[10px] w-[10px] rounded-full border-2 border-black bg-white" title="Active"></span></span><span class="flex min-w-0 flex-col leading-[1.3] [@media(min-width:768px)_and_(max-width:1179px)]:hidden"><span class="text-[12.5px] font-semibold">{{ userName }}</span><span class="text-[11px] text-[#9A9A9A]">{{ userRole }}</span></span></div>
  <nav class="mt-4" aria-label="Dashboard sections">
    <p class="mx-2 mb-1.5 mt-4 font-mono text-[10px] uppercase tracking-[.08em] text-[#9A9A9A] first:mt-0 [@media(min-width:768px)_and_(max-width:1179px)]:hidden">Dashboard</p>
    <router-link class="nav-item flex min-h-[34px] items-center gap-[9px] rounded-[10px] px-[9px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#C9C9C9] hover:bg-[#121212] hover:text-white" to="/" data-nav="overview" :data-active="(nav === 'overview' || nav === undefined || nav === null) ? 'true' : undefined" aria-label="Dashboard"><svg class="" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Dashboard</span></router-link>
    <router-link class="nav-item flex min-h-[34px] items-center gap-[9px] rounded-[10px] px-[9px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#C9C9C9] hover:bg-[#121212] hover:text-white" to="/leaderboard" data-nav="view-leaderboard" :data-active="nav === 'view-leaderboard' ? 'true' : undefined" aria-label="Leaderboard"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 2h12v6a6 6 0 0 1-12 0zM6 3H4a2 2 0 0 1 0 4h2M18 3h2a2 2 0 0 1 0 4h-2M12 14v3M8 21h8M10.5 17h3l.8 4H9.7z"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Leaderboard</span></router-link>
    <router-link class="nav-item flex min-h-[34px] items-center gap-[9px] rounded-[10px] px-[9px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#C9C9C9] hover:bg-[#121212] hover:text-white" to="/projects" data-nav="view-projects" :data-active="nav === 'view-projects' ? 'true' : undefined" aria-label="Projects"><svg class="" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Projects</span></router-link>
    <button type="button" class="nav-item flex min-h-[34px] items-center gap-[9px] rounded-[10px] px-[9px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#A8A8A3] hover:bg-[#1A1A1A] hover:text-white w-full cursor-pointer" id="resToggle" :aria-expanded="String(resOpen)" aria-controls="resSubmenu" aria-label="Resources" @click="resOpen = !resOpen"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Resources</span><svg class="ml-auto h-3.5 w-3.5 shrink-0 [@media(min-width:768px)_and_(max-width:1179px)]:hidden" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg></button>
    <div id="resSubmenu" :class="['mb-[10px] ml-[27px] mt-1 flex-col gap-0.5 border-l border-[#2A2A2A] pl-3 [@media(min-width:768px)_and_(max-width:1179px)]:ml-0 [@media(min-width:768px)_and_(max-width:1179px)]:border-l-0 [@media(min-width:768px)_and_(max-width:1179px)]:pl-0', resOpen ? 'flex' : 'hidden']"><router-link class="nav-item flex min-h-[30px] items-center rounded-[8px] px-2 py-[5px] text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white" to="/resources" data-nav="view-resources" :data-active="nav === 'view-resources' ? 'true' : undefined" aria-label="Resources overview"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Overview</span></router-link><router-link class="nav-item flex min-h-[30px] items-center rounded-[8px] px-2 py-[5px] text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white" to="/setup-instructions" data-nav="view-setup" :data-active="nav === 'view-setup' ? 'true' : undefined" aria-label="Initial setup"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Initial setup</span></router-link><router-link class="nav-item flex min-h-[30px] items-center rounded-[8px] px-2 py-[5px] text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white" to="/api-docs" data-nav="view-apidocs" :data-active="nav === 'view-apidocs' ? 'true' : undefined" aria-label="API Docs"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">API Docs</span></router-link>
    <a href="https://github.com/sysFaisal/wakapi-rs" target="_blank" rel="noopener noreferrer" class="flex min-h-[30px] w-full items-center rounded-[8px] px-2 py-[5px] text-left text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">GitHub ↗</span></a>
    <a href="https://wakatime.com/plugins" target="_blank" rel="noopener noreferrer" class="flex min-h-[30px] w-full items-center rounded-[8px] px-2 py-[5px] text-left text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">WakaTime ↗</span></a>
    </div>
    <router-link class="nav-item flex min-h-[34px] items-center gap-[9px] rounded-[10px] px-[9px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#C9C9C9] hover:bg-[#121212] hover:text-white" to="/settings" data-nav="view-settings" :data-active="nav === 'view-settings' ? 'true' : undefined" aria-label="Settings"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3.2"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5 5l2.1 2.1M16.9 16.9L19 19M19 5l-2.1 2.1M7.1 16.9L5 19"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Settings</span></router-link>
  </nav>
  <div class="mt-auto border-t border-[#262626] pt-3">
    <button v-if="auth.user" type="button" class="nav-item flex min-h-[34px] w-full cursor-pointer items-center gap-[9px] rounded-[10px] border-0 bg-transparent px-[9px] py-[7px] text-left text-[13px] text-[#C9C9C9] transition-colors duration-[120ms] hover:bg-[#121212] hover:text-white max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px]" aria-label="Log out" @click="logout"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Log out</span></button>
    <router-link v-else to="/login" class="nav-item flex min-h-[34px] w-full items-center gap-[9px] rounded-[10px] px-[9px] py-[7px] text-[13px] text-[#C9C9C9] transition-colors duration-[120ms] hover:bg-[#121212] hover:text-white max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px]" aria-label="Log in"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/><polyline points="10 17 15 12 10 7"/><line x1="15" y1="12" x2="3" y2="12"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Log in</span></router-link>
  </div>
  </aside>
  <main class="min-w-0 flex-1 px-[22px] pb-5 pt-0 max-[767px]:px-3 max-[767px]:pb-[18px] [@media(min-width:768px)_and_(max-width:1179px)]:px-5 [@media(min-width:768px)_and_(max-width:1179px)]:pb-[22px]" id="overview" tabindex="-1" aria-label="DevScope activity overview">
  <nav class="sticky top-0 z-40 flex h-[54px] items-center border-b border-[#262626] bg-[#0A0A0A] max-[767px]:top-[52px] max-[767px]:h-[50px]" aria-label="Breadcrumb"><ol class="m-0 flex list-none items-center gap-2 p-0 text-[13px] text-[#9A9A9A]"><li class="flex items-center gap-[7px]"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true"><path d="M5 21v-8a7 7 0 0 1 14 0v8"/><path d="M3 21h18M12 6v3"/></svg><router-link class="text-[#9A9A9A] hover:text-white" to="/">Lintas Labs</router-link></li><li class="flex items-center gap-[7px] text-[#7A7A7A]" aria-hidden="true"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 5l7 7-7 7"/></svg></li><li class="flex items-center gap-[7px]"><span id="crumb-current" class="font-semibold text-white" aria-current="page">{{ crumb }}</span></li></ol></nav>
  <slot></slot>
  </main>
  </div>
</template>
