<script setup>
/* Register — creates an account via POST /api/auth/signup using real
   captcha from GET /api/auth/captcha when enabled. No demo fallback. */
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from '../lib/api.js'
import { auth } from '../store/auth.js'

const route = useRoute()
const router = useRouter()
const inviteCode = computed(() => String(route.query.invite || '').trim())
const username = ref(''), email = ref(''), password = ref(''), password_repeat = ref(''), captcha = ref('')
const error = ref('')
const busy = ref(false)
const configLoaded = ref(false)
const allowSignup = ref(false)
const signupCaptcha = ref(false)
const captchaId = ref('')
const captchaImg = ref('')

const canRegister = computed(() => allowSignup.value || !!inviteCode.value)

async function loadCaptcha() {
  try {
    const r = await api.captcha()
    if (r.ok && r.body) {
      captchaId.value = r.body.captcha_id ?? r.body.id ?? ''
      captchaImg.value = r.body.image || (captchaId.value ? `/api/captcha/${captchaId.value}.png` : '')
    }
  } catch { /* ignore when captcha disabled or unavailable */ }
}

onMounted(async () => {
  try {
    const r = await api.authConfig()
    if (r.ok && r.body) {
      allowSignup.value = !!r.body.allow_signup
      signupCaptcha.value = !!r.body.signup_captcha
    }
  } catch { /* keep disabled by default */ }
  configLoaded.value = true
  if (canRegister.value && signupCaptcha.value) await loadCaptcha()
})

function fail(msg) { error.value = msg; error.value && document.getElementById('register-error')?.scrollIntoView({ block: 'nearest' }) }

async function submit() {
  const u = username.value.trim(), em = email.value.trim(), p = password.value, pr = password_repeat.value, cap = captcha.value.trim()
  if (!u) return fail('Choose a username to continue.')
  if (em && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(em)) return fail('That e-mail address does not look valid.')
  if (p.length < 6) return fail('Your password needs at least 6 characters.')
  if (p !== pr) return fail('The passwords do not match. Type them again.')
  if (captchaId.value && !cap) return fail('Enter the verification code to continue.')
  error.value = ''
  busy.value = true
  try {
    const payload = { username: u, password: p, password_repeat: pr }
    if (em) payload.email = em
    if (inviteCode.value) payload.invite_code = inviteCode.value
    if (captchaId.value) {
      payload.captcha_id = captchaId.value
      payload.captcha = cap
    }
    const r = await auth.signup(payload)
    if (r.ok) {
      window.__devscope.toast(`Account created for ${u} — taking you to log in.`)
      router.push('/login')
      return
    }
    fail(r.body?.error || `Signup failed (HTTP ${r.status}).`)
    if (captchaId.value) {
      captcha.value = ''
      await loadCaptcha()
    }
  } catch {
    fail('Cannot reach the server. Please check your connection and try again.')
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <header class="mx-auto flex w-full max-w-[1240px] items-center px-[22px] pt-5 max-[767px]:px-4">
    <router-link to="/" class="flex items-center gap-2 font-disp text-[17px] font-semibold tracking-[-.01em] text-white" aria-label="Wakapi home"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3M16 3h3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3M12 8v8M8.5 11L12 8l3.5 3M8.5 13L12 16l3.5-3" transform="rotate(90 12 12)"/></svg><span>Wakapi</span></router-link>
  </header>

  <main class="flex flex-1 items-start justify-center px-4 pb-16 pt-10 max-[767px]:pt-6">
    <div class="w-full max-w-[460px]">
      <h1 class="m-0 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">Sign up to Wakapi</h1>
      <p class="m-0 mt-2 text-[13.5px] leading-[1.55] text-[#9A9A9A]">Create an account to start tracking coding activity. Afterwards, configure your <a href="https://wakatime.com/plugins" target="_blank" rel="noopener noreferrer" class="font-semibold text-white underline decoration-white/40 underline-offset-4 hover:decoration-white">WakaTime</a> client tools using the <router-link to="/setup-instructions" class="font-semibold text-white underline decoration-white/40 underline-offset-4 hover:decoration-white">setup instructions</router-link>.</p>

      <section class="mt-6 rounded-[18px] border border-[#262626] bg-[#121212] p-5 shadow-[0_1px_2px_rgba(0,0,0,.5)]" aria-labelledby="register-form-title">
        <h2 id="register-form-title" class="sr-only">Create your account</h2>
        <div v-if="configLoaded && !canRegister" class="space-y-4">
          <p class="m-0 rounded-[10px] border border-[#5A2B28] bg-[#1E1212] px-3 py-3 text-[13px] font-semibold text-[#F08080]" role="alert">Registration is disabled on this server.</p>
          <div class="flex justify-end">
            <router-link to="/login" class="inline-flex h-[40px] shrink-0 cursor-pointer items-center justify-center rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5]" role="button">Back to Log in</router-link>
          </div>
        </div>
        <form v-else-if="configLoaded" id="register-form" novalidate @submit.prevent="submit">
          <label class="sr-only" for="username">Username</label>
          <input class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="text" id="username" name="username" placeholder="Choose a username" autocomplete="username" minlength="1" required autofocus v-model="username">
          <label class="sr-only" for="email">E-mail address (optional)</label>
          <input class="mt-3 h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="email" id="email" name="email" placeholder="Your e-mail address" autocomplete="email" v-model="email">
          <p class="m-0 mt-1.5 text-xs leading-[1.5] text-[#7A7A7A]">E-Mail address is optional, but required for weekly reports and password reset.</p>
          <label class="sr-only" for="password">Password</label>
          <input class="mt-4 h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="password" id="password" name="password" placeholder="Choose a password" autocomplete="new-password" minlength="6" required v-model="password">
          <label class="sr-only" for="password_repeat">Repeat password</label>
          <input class="mt-3 h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="password" id="password_repeat" name="password_repeat" placeholder="And again..." autocomplete="new-password" minlength="6" required v-model="password_repeat">

          <div v-if="captchaId" class="mt-4 flex items-center gap-4">
            <img v-if="captchaImg" :src="captchaImg" alt="Captcha verification" class="h-12 w-[132px] shrink-0 rounded-[10px] border border-[#2E2E2E] bg-[#141414] object-contain">
            <div class="min-w-0 flex-1">
              <label class="sr-only" for="captcha">Verification</label>
              <input class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="text" id="captcha" name="captcha" placeholder="Verification" autocomplete="off" required v-model="captcha">
              <p class="m-0 mt-1.5 text-xs text-[#7A7A7A]">
                <button type="button" class="cursor-pointer border-0 bg-transparent p-0 text-xs text-[#7A7A7A] underline underline-offset-2 hover:text-white" @click="loadCaptcha">Reload captcha</button>
              </p>
            </div>
          </div>

          <p id="register-error" class="m-0 mt-3 rounded-[10px] border border-[#5A2B28] bg-[#1E1212] px-3 py-2.5 text-[12.5px] font-semibold text-[#F08080]" role="alert" v-show="error">{{ error }}</p>

          <div class="mt-5 flex flex-wrap items-center justify-end gap-2">
            <router-link to="/login" class="inline-flex h-[40px] shrink-0 cursor-pointer items-center justify-center rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white transition-colors duration-[120ms] hover:border-white" role="button">Log in</router-link>
            <button type="submit" :disabled="busy" class="h-[40px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5] disabled:opacity-50">{{ busy ? 'Creating…' : 'Create Account' }}</button>
          </div>
        </form>
      </section>
    </div>
  </main>
</template>
