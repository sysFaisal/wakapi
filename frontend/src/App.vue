<script setup>
/* Root component. Renders the app shell (sidebar + breadcrumb) for shell
   routes and the bare layout for auth pages. Owns the global toast:
   white on bare auth pages, dark on shell pages — identical to the
   wakapife demo toast on each page type. */
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { auth } from './store/auth.js'
import AppShell from './components/AppShell.vue'

const route = useRoute()
const layout = computed(() => route.meta.layout || 'shell')

const toast = ref({ visible: false, text: '' })
let toastTimer = null
window.__devscope = { toast: (msg) => {
  toast.value = { visible: true, text: msg }
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => { toast.value.visible = false }, 2600)
} }

watch(() => route.meta, (m) => {
  if (m.title) document.title = m.title
  document.body.className = m.layout === 'bare'
    ? 'm-0 flex min-h-screen flex-col bg-[#0A0A0A] font-sans text-[13.5px] leading-[1.45] text-white antialiased'
    : 'm-0 bg-[#0A0A0A] font-sans text-[13.5px] leading-[1.45] text-white antialiased'
}, { immediate: true })

onMounted(() => { auth.refresh() })
</script>

<template>
  <AppShell v-if="layout === 'shell'">
    <router-view />
  </AppShell>
  <router-view v-else />
  <div id="demo-toast" :class="['fixed bottom-5 left-1/2 z-[90] w-max max-w-[92vw] -translate-x-1/2 rounded-full px-4 py-2.5 text-center text-[12.5px] font-semibold', layout === 'bare' ? 'bg-white text-black shadow-[0_10px_28px_rgba(0,0,0,.6)]' : 'bg-[#171715] text-white shadow-[0_10px_28px_rgba(20,20,18,.25)]']" role="status" aria-live="polite" v-show="toast.visible">{{ toast.text }}</div>
</template>
