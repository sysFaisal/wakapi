<script setup>
/* Login — replica of login.html. Tries the real backend JSON auth first;
   falls back to the demo behaviour (toast + redirect) when unreachable. */
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../lib/api.js'
import { auth } from '../store/auth.js'

const router = useRouter()
const username = ref('')
const password = ref('')
const error = ref('')
const busy = ref(false)
const oidcProviders = ref([])

onMounted(async () => {
  try {
    const r = await api.oidcProviders()
    if (r.ok && Array.isArray(r.body?.providers)) oidcProviders.value = r.body.providers
  } catch { /* ignore */ }
})

function b64uToBytes(b64u) {
  const pad = '='.repeat((4 - (b64u.length % 4)) % 4)
  return Uint8Array.from(atob(b64u.replace(/-/g, '+').replace(/_/g, '/') + pad), c => c.charCodeAt(0))
}
function bytesToB64u(buf) {
  let s = ''
  for (const b of new Uint8Array(buf)) s += String.fromCharCode(b)
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

async function loginWithPasskey() {
  const u = username.value.trim()
  if (!u) return showError('Enter your username first to sign in with a passkey.')
  if (!window.PublicKeyCredential || !navigator.credentials) {
    return showError('Passkeys are not supported in this browser.')
  }
  error.value = ''
  busy.value = true
  try {
    const begin = await api.webauthnLoginBegin(u)
    if (!begin.ok) { showError(begin.body?.error || 'Could not start passkey login.'); busy.value = false; return }
    const opts = begin.body
    const assertion = await navigator.credentials.get({
      publicKey: {
        ...opts,
        challenge: b64uToBytes(opts.challenge),
        allowCredentials: (opts.allowCredentials || []).map(c => ({ ...c, id: b64uToBytes(c.id) })),
      },
    })
    const finish = await api.webauthnLoginFinish({
      username: u,
      id: assertion.id,
      rawId: bytesToB64u(assertion.rawId),
      response: {
        clientDataJSON: bytesToB64u(assertion.response.clientDataJSON),
        authenticatorData: bytesToB64u(assertion.response.authenticatorData),
        signature: bytesToB64u(assertion.response.signature),
      },
    })
    if (finish.ok) {
      auth.user = finish.body?.user || auth.user
      window.__devscope.toast(`Logged in as ${u} via passkey.`)
      router.push('/')
    } else {
      showError(finish.body?.error || 'Passkey verification failed.')
    }
  } catch {
    showError('Passkey login cancelled or failed.')
  } finally {
    busy.value = false
  }
}

function showError(msg) { error.value = msg }

async function submit() {
  const u = username.value.trim(), p = password.value
  if (!u || p.length < 6) return showError('Enter your username and a password of at least 6 characters.')
  error.value = ''
  busy.value = true
  let handled = false
  try {
    const r = await auth.login(u, p)
    if (r.ok) {
      window.__devscope.toast(`Logged in as ${u} — taking you to the dashboard.`)
      setTimeout(() => router.push('/'), 900)
      handled = true
    } else if (r.body && r.body.error) {
      showError(r.body.error)
      handled = true
    }
  } catch { /* network error — demo fallback below */ }
  busy.value = false
  if (!handled) {
    window.__devscope.toast(`Logged in as ${u} (demo) — taking you to the dashboard.`)
    setTimeout(() => router.push('/'), 900)
  }
}

function imprint() { window.__devscope.toast('Imprint page is not part of this demo.') }
</script>

<template>
  <header class="mx-auto flex w-full max-w-[1240px] items-center px-[22px] pt-5 max-[767px]:px-4">
    <router-link to="/" class="flex items-center gap-2 font-disp text-[17px] font-semibold tracking-[-.01em] text-white" aria-label="DevScope home"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3M16 3h3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3M12 8v8M8.5 11L12 8l3.5 3M8.5 13L12 16l3.5-3" transform="rotate(90 12 12)"/></svg><span>DevScope</span></router-link>
  </header>

  <main class="flex flex-1 items-start justify-center px-4 pb-16 pt-10 max-[767px]:pt-6">
    <div class="w-full max-w-[460px]">
      <h1 class="m-0 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">Welcome!</h1>
      <p class="m-0 mt-2 text-[13.5px] leading-[1.55] text-[#9A9A9A]">Log in to continue using DevScope. First time? Check out the <router-link to="/setup-instructions" class="font-semibold text-white underline decoration-white/40 underline-offset-4 hover:decoration-white">setup instructions</router-link>.</p>

      <section class="mt-6 rounded-[18px] border border-[#262626] bg-[#121212] p-5 shadow-[0_1px_2px_rgba(0,0,0,.5)]" aria-labelledby="login-local">
        <h2 id="login-local" class="sr-only">Local Sign-On</h2>
        <p class="m-0 mb-2.5 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Local Sign-On</p>
        <form id="login-form" novalidate @submit.prevent="submit">
          <label class="sr-only" for="username">Username</label>
          <input class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="text" id="username" name="username" placeholder="Username" autocomplete="username" minlength="1" required autofocus v-model="username">
          <label class="sr-only" for="password">Password</label>
          <input class="mt-3 h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="password" id="password" name="password" placeholder="Password" autocomplete="current-password" minlength="6" required v-model="password">
          <p id="login-error" class="m-0 mt-3 rounded-[10px] border border-[#5A2B28] bg-[#1E1212] px-3 py-2.5 text-[12.5px] font-semibold text-[#F08080]" role="alert" v-show="error">{{ error }}</p>
          <div class="mt-4 flex flex-wrap items-center justify-between gap-3">
            <router-link to="/reset-password" class="text-[13px] text-[#9A9A9A] hover:text-white">Forgot password?</router-link>
            <div class="flex gap-2">
              <button type="button" class="inline-flex h-[40px] shrink-0 cursor-pointer items-center justify-center rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13px] font-semibold text-white transition-colors duration-[120ms] hover:border-white" @click="loginWithPasskey">Passkey</button>
              <router-link to="/register" class="inline-flex h-[40px] shrink-0 cursor-pointer items-center justify-center rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white transition-colors duration-[120ms] hover:border-white" role="button">Sign up</router-link>
              <button type="submit" class="h-[40px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5]">Log in</button>
            </div>
          </div>
        </form>
        <div v-if="oidcProviders.length" class="mt-5 border-t border-[#262626] pt-4">
          <p class="m-0 mb-2.5 font-mono text-[10.5px] font-medium uppercase tracking-[.08em] text-[#9A9A9A]">Single Sign-On</p>
          <div class="flex flex-col gap-2">
            <a v-for="p in oidcProviders" :key="p.name" :href="p.login_url" class="inline-flex h-[40px] items-center justify-center rounded-[10px] border border-[#2E2E2E] bg-[#141414] px-4 text-[13px] font-semibold text-white hover:border-white">Continue with {{ p.display_name }}</a>
          </div>
        </div>
      </section>
    </div>
  </main>

  <footer class="mx-auto flex w-full max-w-[1240px] flex-wrap items-center justify-end gap-x-4 gap-y-2 px-[22px] py-5 font-mono text-[11px] text-[#7A7A7A] max-[767px]:px-4">
    <span class="font-sans"><button type="button" class="cursor-pointer border-0 bg-transparent p-0 font-semibold text-[#9A9A9A] hover:text-white" @click="imprint">Imprint, Cookies &amp; Data Privacy</button></span>
  </footer>
</template>
