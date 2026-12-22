<script setup>
/* Register — replica of register.html with the same validation messages.
   Tries the real backend signup (captcha fetched from /api/auth/captcha);
   falls back to the demo flow when the backend is unreachable. */
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { api } from '../lib/api.js'
import { auth } from '../store/auth.js'

const router = useRouter()
const username = ref(''), email = ref(''), password = ref(''), password_repeat = ref(''), captcha = ref('')
const error = ref('')
const busy = ref(false)

let captchaId = null
onMounted(async () => {
  try {
    const r = await api.captcha()
    if (r.ok && r.body) captchaId = r.body.captcha_id ?? r.body.id ?? null
  } catch { /* demo mode: static captcha */ }
})

function fail(msg) { error.value = msg; error.value && document.getElementById('register-error')?.scrollIntoView({ block: 'nearest' }) }

async function submit() {
  const u = username.value.trim(), em = email.value.trim(), p = password.value, pr = password_repeat.value, cap = captcha.value.trim()
  if (!u) return fail('Choose a username to continue.')
  if (em && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(em)) return fail('That e-mail address does not look valid.')
  if (p.length < 6) return fail('Your password needs at least 6 characters.')
  if (p !== pr) return fail('The passwords do not match. Type them again.')
  if (!cap) return fail('Enter the verification code to continue.')
  error.value = ''
  busy.value = true
  let handled = false
  try {
    const payload = { username: u, password: p, password_repeat: pr, captcha: cap }
    if (em) payload.email = em
    if (captchaId) { payload.captcha_id = captchaId }
    const r = await auth.signup(payload)
    if (r.ok) {
      window.__devscope.toast(`Account created for ${u} — taking you to log in.`)
      setTimeout(() => router.push('/login'), 900)
      handled = true
    } else if (r.body && r.body.error) {
      fail(r.body.error)
      handled = true
    }
  } catch { /* network error — demo fallback below */ }
  busy.value = false
  if (!handled) {
    window.__devscope.toast(`Account created for ${u} (demo) — taking you to log in.`)
    setTimeout(() => router.push('/login'), 900)
  }
}

function wakatimeToast() { window.__devscope.toast('Opening wakatime.com in a new tab (demo)') }
function whyCaptcha() { window.__devscope.toast('Captcha helps the server tell humans from bots. It is not enforced in this demo.') }
</script>

<template>
  <header class="mx-auto flex w-full max-w-[1240px] items-center px-[22px] pt-5 max-[767px]:px-4">
    <router-link to="/" class="flex items-center gap-2 font-disp text-[17px] font-semibold tracking-[-.01em] text-white" aria-label="DevScope home"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3M16 3h3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3M12 8v8M8.5 11L12 8l3.5 3M8.5 13L12 16l3.5-3" transform="rotate(90 12 12)"/></svg><span>DevScope</span></router-link>
  </header>

  <main class="flex flex-1 items-start justify-center px-4 pb-16 pt-10 max-[767px]:pt-6">
    <div class="w-full max-w-[460px]">
      <h1 class="m-0 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">Sign up to DevScope</h1>
      <p class="m-0 mt-2 text-[13.5px] leading-[1.55] text-[#9A9A9A]">Welcome to DevScope! Your first step is to create an account. Afterwards, make sure to set up the <button type="button" class="cursor-pointer border-0 bg-transparent p-0 font-semibold text-white underline decoration-white/40 underline-offset-4 hover:decoration-white" @click="wakatimeToast">WakaTime</button> client tools. Instructions can be found in our <router-link to="/setup-instructions" class="font-semibold text-white underline decoration-white/40 underline-offset-4 hover:decoration-white">setup instructions</router-link>.</p>

      <section class="mt-6 rounded-[18px] border border-[#262626] bg-[#121212] p-5 shadow-[0_1px_2px_rgba(0,0,0,.5)]" aria-labelledby="register-form-title">
        <h2 id="register-form-title" class="sr-only">Create your account</h2>
        <form id="register-form" novalidate @submit.prevent="submit">
          <label class="sr-only" for="username">Username</label>
          <input class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="text" id="username" name="username" placeholder="Choose a username" autocomplete="username" minlength="1" required autofocus v-model="username">
          <label class="sr-only" for="email">E-mail address (optional)</label>
          <input class="mt-3 h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="email" id="email" name="email" placeholder="Your e-mail address" autocomplete="email" v-model="email">
          <p class="m-0 mt-1.5 text-xs leading-[1.5] text-[#7A7A7A]">E-Mail address is optional, but required for some weekly reports and password reset.</p>
          <label class="sr-only" for="password">Password</label>
          <input class="mt-4 h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="password" id="password" name="password" placeholder="Choose a password" autocomplete="new-password" minlength="6" required v-model="password">
          <label class="sr-only" for="password_repeat">Repeat password</label>
          <input class="mt-3 h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="password" id="password_repeat" name="password_repeat" placeholder="And again..." autocomplete="new-password" minlength="6" required v-model="password_repeat">

          <div class="mt-4 flex items-center gap-4">
            <span class="grid h-12 w-[132px] shrink-0 place-items-center rounded-[10px] border border-[#2E2E2E] bg-[#141414] font-mono text-[15px] font-semibold tracking-[.2em] text-white" aria-hidden="true">X7K2<span class="sr-only">Captcha image (demo)</span></span>
            <div class="min-w-0 flex-1">
              <label class="sr-only" for="captcha">Verification</label>
              <input class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="text" id="captcha" name="captcha" placeholder="Verification" autocomplete="off" required v-model="captcha">
              <p class="m-0 mt-1.5 text-xs text-[#7A7A7A]"><button type="button" class="cursor-pointer border-0 bg-transparent p-0 text-xs text-[#7A7A7A] underline underline-offset-2 hover:text-white" @click="whyCaptcha">Why am I seeing this?</button></p>
            </div>
          </div>

          <p class="m-0 mt-4 rounded-[10px] border border-[#3A3A3A] bg-[#141414] px-3 py-2.5 text-[12.5px] leading-[1.55] text-[#C9C9C9]">Since there are no users registered in the system yet, the first user will have administrative privileges, while additional users won't.</p>

          <p id="register-error" class="m-0 mt-3 rounded-[10px] border border-[#5A2B28] bg-[#1E1212] px-3 py-2.5 text-[12.5px] font-semibold text-[#F08080]" role="alert" v-show="error">{{ error }}</p>

          <div class="mt-5 flex flex-wrap items-center justify-end gap-2">
            <router-link to="/login" class="inline-flex h-[40px] shrink-0 cursor-pointer items-center justify-center rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-4 text-[13px] font-semibold text-white transition-colors duration-[120ms] hover:border-white" role="button">Log in</router-link>
            <button type="submit" class="h-[40px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5]">Create Account</button>
          </div>
        </form>
      </section>
    </div>
  </main>

  <footer class="mx-auto flex w-full max-w-[1240px] flex-wrap items-center justify-end gap-x-4 gap-y-2 px-[22px] py-5 font-mono text-[11px] text-[#7A7A7A] max-[767px]:px-4">
    <span class="font-sans"><button type="button" class="cursor-pointer border-0 bg-transparent p-0 font-semibold text-[#9A9A9A] hover:text-white" @click="window.__devscope.toast('Imprint page is not part of this demo.')">Imprint, Cookies &amp; Data Privacy</button></span>
  </footer>
</template>
