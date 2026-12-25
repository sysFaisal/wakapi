<script setup>
/* App shell: sidebar with Menu heading, mobile drawer, top page bar,
   and bottom user profile chip with click-to-open menu (Settings / Log out). */
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { auth, initials } from '../store/auth.js'

const route = useRoute()
const router = useRouter()

const nav = computed(() => route.meta.nav || 'overview')
const crumb = computed(() => route.meta.crumb || 'Dashboard')

const userName = computed(() => (auth.user ? auth.user.id : 'Guest'))
const userRole = computed(() => (auth.user ? (auth.user.is_admin ? 'Administrator' : 'Member') : 'Not signed in'))
const userInbox = computed(() => initials(userName.value))

/* ---------- drawer ---------- */
const drawerOpen = ref(false)
const sidebar = ref(null)
const menuBtn = ref(null)
const drawerClose = ref(null)
let lastFocus = null

/* ---------- user popover menu ---------- */
const userMenuOpen = ref(false)
const userMenuWrap = ref(null)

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
  if (e.key === 'Escape') {
    if (userMenuOpen.value) userMenuOpen.value = false
    if (drawerOpen.value) closeDrawer()
    return
  }
  if (!drawerOpen.value) return
  if (e.key === 'Tab') {
    const f = focusables(); if (!f.length) return
    const first = f[0], last = f[f.length - 1]
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus() }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus() }
  }
}
function onDocClick(e) {
  if (userMenuOpen.value && userMenuWrap.value && !userMenuWrap.value.contains(e.target)) {
    userMenuOpen.value = false
  }
}

/* Resources submenu — open when a Resources sub-page is active. */
const resOpen = ref(['view-resources', 'view-setup', 'view-apidocs'].includes(nav.value))

async function logout() {
  userMenuOpen.value = false
  closeDrawer()
  await auth.logout()
  router.push('/login')
}

function goSettings() {
  userMenuOpen.value = false
  closeDrawer()
  router.push('/settings')
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown)
  document.addEventListener('click', onDocClick)
})
onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKeydown)
  document.removeEventListener('click', onDocClick)
})

defineExpose({ closeDrawer })
</script>

<template>
  <a class="absolute -left-[9999px] top-0 z-[100] rounded-b-xl border border-[#2E2E2E] bg-[#121212] px-4 py-3 text-sm font-semibold focus:left-[14px]" href="#/">Skip to content</a>
  <h1 class="sr-only">Wakapi activity overview</h1>
  <div class="fixed inset-0 z-[70] bg-[rgba(20,20,18,.38)]" id="scrim" v-show="drawerOpen" @click="closeDrawer()"></div>
  <div class="m-0 flex min-h-screen bg-[#0A0A0A]">
  <aside :class="['sticky top-0 flex h-screen max-h-screen w-[232px] flex-[0_0_232px] flex-col overflow-y-auto overflow-x-visible border-r border-[#262626] bg-[#0A0A0A] p-[18px_12px_12px] max-[767px]:fixed max-[767px]:inset-y-0 max-[767px]:left-0 max-[767px]:z-[80] max-[767px]:h-auto max-[767px]:max-h-none max-[767px]:w-[272px] max-[767px]:-translate-x-[105%] max-[767px]:transition-transform max-[767px]:duration-150 max-[767px]:shadow-[0_20px_50px_rgba(20,20,18,.25)]', drawerOpen ? 'drawer-open' : '']" id="sidebar" ref="sidebar" aria-label="Wakapi navigation">
    <div class="mb-3 flex items-center justify-between [@media(min-width:768px)_and_(max-width:1179px)]:hidden">
      <p class="m-0 px-2 font-disp text-[22px] font-medium leading-none tracking-[-.02em] text-white">Menu</p>
      <button ref="drawerClose" class="hidden h-9 w-9 shrink-0 cursor-pointer place-items-center rounded-xl border border-[#262626] bg-[#121212] text-white max-[767px]:grid" id="drawerClose" type="button" aria-label="Close navigation" @click="closeDrawer()"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
    </div>

    <nav aria-label="Dashboard sections" class="flex flex-col gap-1">
      <router-link class="nav-item flex min-h-[36px] items-center gap-[9px] rounded-[10px] px-[10px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#C9C9C9] hover:bg-[#121212] hover:text-white" to="/" data-nav="overview" :data-active="(nav === 'overview' || nav === undefined || nav === null) ? 'true' : undefined" aria-label="Dashboard" @click="closeDrawer()"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Dashboard</span></router-link>
      <router-link class="nav-item flex min-h-[36px] items-center gap-[9px] rounded-[10px] px-[10px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#C9C9C9] hover:bg-[#121212] hover:text-white" to="/leaderboard" data-nav="view-leaderboard" :data-active="nav === 'view-leaderboard' ? 'true' : undefined" aria-label="Leaderboard" @click="closeDrawer()"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 2h12v6a6 6 0 0 1-12 0zM6 3H4a2 2 0 0 1 0 4h2M18 3h2a2 2 0 0 1 0 4h-2M12 14v3M8 21h8M10.5 17h3l.8 4H9.7z"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Leaderboard</span></router-link>
      <router-link class="nav-item flex min-h-[36px] items-center gap-[9px] rounded-[10px] px-[10px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#C9C9C9] hover:bg-[#121212] hover:text-white" to="/projects" data-nav="view-projects" :data-active="nav === 'view-projects' ? 'true' : undefined" aria-label="Projects" @click="closeDrawer()"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Projects</span></router-link>
      <button type="button" class="nav-item flex min-h-[36px] items-center gap-[9px] rounded-[10px] px-[10px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#A8A8A3] hover:bg-[#1A1A1A] hover:text-white w-full cursor-pointer" id="resToggle" :aria-expanded="String(resOpen)" aria-controls="resSubmenu" aria-label="Resources" @click="resOpen = !resOpen"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5zM3 13l9 5 9-5"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Resources</span><svg class="ml-auto h-3.5 w-3.5 shrink-0 [@media(min-width:768px)_and_(max-width:1179px)]:hidden" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9.5l6 6 6-6"/></svg></button>
      <div id="resSubmenu" :class="['mb-[6px] ml-[27px] mt-0.5 flex-col gap-0.5 border-l border-[#2A2A2A] pl-3 [@media(min-width:768px)_and_(max-width:1179px)]:ml-0 [@media(min-width:768px)_and_(max-width:1179px)]:border-l-0 [@media(min-width:768px)_and_(max-width:1179px)]:pl-0', resOpen ? 'flex' : 'hidden']">
        <router-link class="nav-item flex min-h-[30px] items-center rounded-[8px] px-2 py-[5px] text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white" to="/resources" data-nav="view-resources" :data-active="nav === 'view-resources' ? 'true' : undefined" aria-label="Resources overview" @click="closeDrawer()"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Overview</span></router-link>
        <router-link class="nav-item flex min-h-[30px] items-center rounded-[8px] px-2 py-[5px] text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white" to="/setup-instructions" data-nav="view-setup" :data-active="nav === 'view-setup' ? 'true' : undefined" aria-label="Initial setup" @click="closeDrawer()"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Initial setup</span></router-link>
        <router-link class="nav-item flex min-h-[30px] items-center rounded-[8px] px-2 py-[5px] text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white" to="/api-docs" data-nav="view-apidocs" :data-active="nav === 'view-apidocs' ? 'true' : undefined" aria-label="API Docs" @click="closeDrawer()"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">API Docs</span></router-link>
        <a href="https://github.com/sysFaisal/wakapi-rs" target="_blank" rel="noopener noreferrer" class="flex min-h-[30px] w-full items-center rounded-[8px] px-2 py-[5px] text-left text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">GitHub ↗</span></a>
        <a href="https://wakatime.com/plugins" target="_blank" rel="noopener noreferrer" class="flex min-h-[30px] w-full items-center rounded-[8px] px-2 py-[5px] text-left text-[12.5px] text-[#A8A8A3] transition-colors duration-[120ms] hover:bg-[#1A1A1A] hover:text-white"><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">WakaTime ↗</span></a>
      </div>
      <router-link class="nav-item flex min-h-[36px] items-center gap-[9px] rounded-[10px] px-[10px] py-[7px] text-[13px] transition-colors duration-[120ms] max-[767px]:min-h-[44px] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:px-0 [@media(min-width:768px)_and_(max-width:1179px)]:py-[10px] text-[#C9C9C9] hover:bg-[#121212] hover:text-white" to="/settings" data-nav="view-settings" :data-active="nav === 'view-settings' ? 'true' : undefined" aria-label="Settings" @click="closeDrawer()"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3.2"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5 5l2.1 2.1M16.9 16.9L19 19M19 5l-2.1 2.1M7.1 16.9L5 19"/></svg><span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Settings</span></router-link>
    </nav>

    <div ref="userMenuWrap" class="relative mt-auto pt-3">
      <div
        v-if="auth.user && userMenuOpen"
        class="mb-2 rounded-xl border border-[#2E2E2E] bg-[#141414] p-1.5 shadow-[0_12px_28px_rgba(0,0,0,.65)]"
        role="menu"
        aria-label="Account menu"
      >
        <button type="button" role="menuitem" class="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-2 text-left text-[13px] text-[#C9C9C9] transition-colors duration-[120ms] hover:bg-[#1E1E1E] hover:text-white" @click="goSettings">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3.2"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3"/></svg>
          <span>Settings</span>
        </button>
        <button type="button" role="menuitem" class="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-2 text-left text-[13px] text-[#F08080] transition-colors duration-[120ms] hover:bg-[#2A1818] hover:text-[#FFA3A3]" @click="logout">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg>
          <span>Log out</span>
        </button>
      </div>

      <button
        v-if="auth.user"
        type="button"
        :aria-expanded="String(userMenuOpen)"
        aria-haspopup="menu"
        class="flex w-full cursor-pointer items-center gap-[9px] rounded-xl border border-[#262626] bg-[#121212] px-[10px] py-2 text-left transition-colors duration-[120ms] hover:border-[#4A4A4A] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:p-2"
        @click.stop="userMenuOpen = !userMenuOpen"
      >
        <span class="relative grid h-8 w-8 flex-[0_0_32px] place-items-center rounded-full bg-white text-xs font-semibold tracking-[.02em] text-black" aria-hidden="true">{{ userInbox }}<span class="absolute -bottom-px -right-px h-[10px] w-[10px] rounded-full border-2 border-black bg-white" title="Active"></span></span>
        <span class="flex min-w-0 flex-1 flex-col leading-[1.3] [@media(min-width:768px)_and_(max-width:1179px)]:hidden">
          <span class="truncate text-[12.5px] font-semibold text-white">{{ userName }}</span>
          <span class="truncate text-[11px] text-[#9A9A9A]">{{ userRole }}</span>
        </span>
        <svg class="h-3.5 w-3.5 shrink-0 text-[#9A9A9A] transition-transform duration-150 [@media(min-width:768px)_and_(max-width:1179px)]:hidden" :class="userMenuOpen ? 'rotate-180' : ''" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 15l6-6 6 6"/></svg>
      </button>

      <router-link
        v-else
        to="/login"
        class="flex w-full items-center gap-[9px] rounded-xl border border-[#262626] bg-[#121212] px-[10px] py-2 text-[13px] font-semibold text-white transition-colors duration-[120ms] hover:border-[#4A4A4A] [@media(min-width:768px)_and_(max-width:1179px)]:justify-center [@media(min-width:768px)_and_(max-width:1179px)]:p-2"
        aria-label="Log in"
      >
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/><polyline points="10 17 15 12 10 7"/><line x1="15" y1="12" x2="3" y2="12"/></svg>
        <span class="[@media(min-width:768px)_and_(max-width:1179px)]:hidden">Log in</span>
      </router-link>
    </div>
  </aside>
  <main class="min-w-0 flex-1 px-[22px] pb-5 pt-0 max-[767px]:px-3 max-[767px]:pb-[18px] [@media(min-width:768px)_and_(max-width:1179px)]:px-5 [@media(min-width:768px)_and_(max-width:1179px)]:pb-[22px]" id="overview" tabindex="-1" aria-label="Wakapi activity overview">
    <nav class="sticky top-0 z-40 flex h-[54px] items-center gap-3 border-b border-[#262626] bg-[#0A0A0A] max-[767px]:h-[52px]" aria-label="Page title">
      <button ref="menuBtn" class="hidden shrink-0 cursor-pointer items-center gap-2 border-0 bg-transparent p-0 font-sans text-[13.5px] font-medium text-[#C9C9C9] transition-colors duration-[120ms] hover:text-white max-[767px]:inline-flex" id="menuBtn" type="button" aria-controls="sidebar" aria-expanded="false" @click="openDrawer()"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg><span>Menu</span></button>
      <span class="hidden h-4 w-px shrink-0 bg-[#2E2E2E] max-[767px]:inline-block" aria-hidden="true"></span>
      <span id="crumb-current" class="truncate text-[14px] font-semibold text-white" aria-current="page">{{ crumb }}</span>
    </nav>
    <slot></slot>
  </main>
  </div>
</template>
