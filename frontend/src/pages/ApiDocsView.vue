<script setup>
/* API Docs — replica of api-docs.html. Fully static reference of the
   backend's real endpoints. */
import { useRouter } from 'vue-router'

const router = useRouter()

const groups = [
  { title: 'Heartbeats', items: [
    { method: 'POST', path: '/api/heartbeat', desc: 'Push a new heartbeat' },
    { method: 'POST', path: '/api/heartbeats', desc: 'Push new heartbeats' },
    { method: 'POST', path: '/api/users/{user}/heartbeats', desc: 'Push a new heartbeat (WakaTime-compatible)' },
    { method: 'POST', path: '/api/users/{user}/heartbeats.bulk', desc: 'Push new heartbeats in bulk' },
  ]},
  { title: 'Users & summaries', items: [
    { method: 'GET', path: '/api/compat/wakatime/v1/users/{user}', desc: 'Retrieve the given user' },
    { method: 'GET', path: '/api/compat/wakatime/v1/users/{user}/summaries', desc: 'Retrieve WakaTime-compatible summaries' },
    { method: 'GET', path: '/api/compat/wakatime/v1/users/{user}/stats/{range}', desc: 'Retrieve statistics for a given user' },
    { method: 'GET', path: '/api/compat/wakatime/v1/users/{user}/all_time_since_today', desc: 'Retrieve summary for all time' },
    { method: 'GET', path: '/api/compat/wakatime/v1/users/{user}/user_agents', desc: 'List of unique user agents for given user' },
    { method: 'GET', path: '/api/compat/wakatime/v1/users/{user}/statusbar/{range}', desc: 'Retrieve summary for the status bar' },
    { method: 'GET', path: '/api/summary', desc: 'Retrieve a summary' },
  ]},
  { title: 'Projects', items: [
    { method: 'GET', path: '/api/compat/wakatime/v1/users/{user}/projects', desc: "Retrieve and filter the user's projects" },
    { method: 'GET', path: '/api/compat/wakatime/v1/users/{user}/projects/{id}', desc: 'Retrieve a single project' },
  ]},
  { title: 'Compat & badges', items: [
    { method: 'GET', path: '/api/compat/wakatime/v1/leaders', desc: 'Users ranked by coding activity, descending' },
    { method: 'GET', path: '/api/compat/shields/v1/{user}/{filter}/today', desc: 'Get badge data for shields.io' },
    { method: 'GET', path: '/api/badge/{user}/interval:today', desc: 'Render SVG coding time badge' },
    { method: 'GET', path: '/api/activity/chart/{user}.svg', desc: 'Render GitHub-style activity heatmap SVG' },
  ]},
  { title: 'Auth & settings', items: [
    { method: 'POST', path: '/api/auth/login', desc: 'Authenticate with username/email and password' },
    { method: 'POST', path: '/api/auth/signup', desc: 'Register a new user account' },
    { method: 'POST', path: '/api/auth/logout', desc: 'Clear auth session cookies' },
    { method: 'GET', path: '/api/auth/me', desc: 'Return current authenticated user' },
    { method: 'GET', path: '/api/auth/oidc/providers', desc: 'List configured OIDC providers' },
    { method: 'POST', path: '/api/auth/reset-password', desc: 'Request a password reset email' },
    { method: 'POST', path: '/api/auth/set-password', desc: 'Set a new password using a reset token' },
    { method: 'GET', path: '/api/settings', desc: 'Read user settings, keys, aliases, labels, and mappings' },
    { method: 'POST', path: '/api/settings/action', desc: 'Execute a settings mutation action (JSON)' },
  ]},
  { title: 'System', items: [
    { method: 'GET', path: '/api/health', desc: "Check the application's health status" },
    { method: 'GET', path: '/api/metrics', desc: 'Prometheus metrics (requires security.expose_metrics=true)' },
    { method: 'GET', path: '/api/avatar/{user}.svg', desc: "Serve a user's identicon avatar SVG" },
  ]},
]
</script>

<template>
  <div id="view-apidocs" class="mx-auto max-w-[1240px] scroll-mt-[120px] pt-[26px]">
    <div class="max-[767px]:px-1">
      <button type="button" class="mb-4 inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[#2E2E2E] bg-[#121212] px-3 py-1.5 text-xs font-semibold text-white transition-colors duration-[120ms] hover:border-[#111110]" @click="router.push('/resources')"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7"/></svg>Resources</button>
      <h2 class="m-0 mt-1.5 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">API Docs</h2>
      <p class="m-0 mt-2 max-w-[720px] text-[13.5px] leading-[1.55] text-[#9A9A9A]">OpenAPI reference for the DevScope HTTP API — heartbeats in, summaries and statistics out. Compatible with the WakaTime API surface plus native DevScope endpoints.</p>
      <div class="mt-5 flex flex-wrap items-center gap-2">
        <span class="rounded-full border border-[#2E2E2E] bg-[#121212] px-3 py-1.5 font-mono text-[11.5px] text-white">Base URL · https://devscope.lintaslabs.id/api</span>
        <span class="rounded-full border border-[#2E2E2E] bg-[#121212] px-3 py-1.5 font-mono text-[11.5px] text-white">Auth · API key (Settings → API Keys)</span>
      </div>
      <div class="max-w-[860px]">
        <template v-for="g in groups" :key="g.title">
          <h3 class="m-0 mt-6 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">{{ g.title }}</h3>
          <div class="mt-2.5 grid gap-2">
            <details v-for="it in g.items" :key="it.path" class="rounded-[12px] border border-[#262626] bg-[#121212] px-4 py-3 shadow-[0_1px_2px_rgba(0,0,0,.5)]">
              <summary class="flex flex-wrap items-center gap-x-3 gap-y-1"><span class="rounded-full px-2 py-0.5 font-mono text-[10px] font-semibold" :class="it.method === 'POST' ? 'bg-white text-black' : 'bg-[#1E1E1E] text-white'">{{ it.method }}</span><code class="font-mono text-[12.5px] text-white">{{ it.path }}</code><span class="text-xs text-[#9A9A9A]">{{ it.desc }}</span></summary>
              <p class="m-0 mt-2 text-[12.5px] leading-[1.55] text-[#9A9A9A]">{{ it.desc }}. Authenticate with your API key (Settings → API Keys). Responses are JSON; heartbeats accept the standard WakaTime payload.</p>
            </details>
          </div>
        </template>
      </div>
      <p class="m-0 mt-6 max-w-[720px] text-xs leading-[1.55] text-[#7A7A7A]">Full machine-readable spec: <span class="font-mono">GET /swagger.json</span> · Interactive UI is served by the backend at <span class="font-mono">/swagger-ui</span>.</p>
    </div>
  </div>
</template>
