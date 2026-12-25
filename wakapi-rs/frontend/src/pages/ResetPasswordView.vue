<script setup>
/* Reset password — requests a reset email via POST /api/auth/reset-password,
   or sets a new password via POST /api/auth/set-password when ?token=... is present. */
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api } from '../lib/api.js'

const route = useRoute()
const router = useRouter()

const token = computed(() => String(route.query.token || '').trim())
const email = ref('')
const password = ref('')
const passwordRepeat = ref('')
const error = ref('')
const success = ref('')
const loading = ref(false)

async function submitRequest() {
  const em = email.value.trim()
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(em)) {
    error.value = 'Enter a valid e-mail address to reset your password.'
    return
  }
  error.value = ''
  success.value = ''
  loading.value = true
  try {
    const r = await api.resetPassword(em)
    if (r.ok) {
      success.value = r.body?.message || 'If an account with that e-mail exists, a reset link has been sent.'
    } else {
      error.value = r.body?.error || 'Could not request password reset.'
    }
  } catch {
    error.value = 'Network error while requesting password reset.'
  } finally {
    loading.value = false
  }
}

async function submitConfirm() {
  if (password.value.length < 6) {
    error.value = 'Password must be at least 6 characters.'
    return
  }
  if (password.value !== passwordRepeat.value) {
    error.value = 'Passwords do not match.'
    return
  }
  error.value = ''
  success.value = ''
  loading.value = true
  try {
    const r = await api.setPassword({
      token: token.value,
      password: password.value,
      password_repeat: passwordRepeat.value,
    })
    if (r.ok) {
      window.__devscope.toast('Password updated — please log in.')
      router.push('/login')
    } else {
      error.value = r.body?.error || 'Invalid or expired reset token.'
    }
  } catch {
    error.value = 'Network error while updating password.'
  } finally {
    loading.value = false
  }
}
</script>

<template>
  <header class="mx-auto flex w-full max-w-[1240px] items-center px-[22px] pt-5 max-[767px]:px-4">
    <router-link to="/" class="flex items-center gap-2 font-disp text-[17px] font-semibold tracking-[-.01em] text-white" aria-label="DevScope home"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3M16 3h3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3M12 8v8M8.5 11L12 8l3.5 3M8.5 13L12 16l3.5-3" transform="rotate(90 12 12)"/></svg><span>DevScope</span></router-link>
  </header>

  <main class="flex flex-1 items-start justify-center px-4 pb-16 pt-10 max-[767px]:pt-6">
    <div class="w-full max-w-[460px]">
      <h1 class="m-0 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">
        {{ token ? 'Choose New Password' : 'Reset Password' }}
      </h1>
      <p class="m-0 mt-2 text-[13.5px] leading-[1.55] text-[#9A9A9A]" v-if="!token">
        If you forgot your password, enter the e-mail address you associated with DevScope to reset it and choose a new one. You will receive an e-mail afterwards. Make sure to check your spam folder.
      </p>
      <p class="m-0 mt-2 text-[13.5px] leading-[1.55] text-[#9A9A9A]" v-else>
        Enter a new password for your account.
      </p>

      <section class="mt-6 rounded-[18px] border border-[#262626] bg-[#121212] p-5 shadow-[0_1px_2px_rgba(0,0,0,.5)]" aria-labelledby="reset-title">
        <h2 id="reset-title" class="sr-only">Reset password form</h2>

        <form v-if="!token" id="reset-form" novalidate @submit.prevent="submitRequest">
          <label class="sr-only" for="email">E-mail address</label>
          <input class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="email" id="email" name="email" placeholder="Enter your e-mail address" autocomplete="email" minlength="1" required autofocus v-model="email">
          <p class="m-0 mt-3 rounded-[10px] border border-[#245A3E] bg-[#102017] px-3 py-2.5 text-[12.5px] font-semibold text-[#7CE3A6]" role="status" v-show="success">{{ success }}</p>
          <p id="reset-error" class="m-0 mt-3 rounded-[10px] border border-[#5A2B28] bg-[#1E1212] px-3 py-2.5 text-[12.5px] font-semibold text-[#F08080]" role="alert" v-show="error">{{ error }}</p>
          <div class="mt-4 flex flex-wrap items-center justify-between gap-3">
            <router-link to="/login" class="text-[13px] text-[#9A9A9A] hover:text-white">Back to Log in</router-link>
            <button type="submit" :disabled="loading" class="h-[40px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5] disabled:opacity-60">{{ loading ? 'Sending…' : 'Reset' }}</button>
          </div>
        </form>

        <form v-else id="set-password-form" novalidate @submit.prevent="submitConfirm">
          <div class="space-y-3">
            <input class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="password" placeholder="New password (min 6 chars)" autocomplete="new-password" required v-model="password">
            <input class="h-[40px] w-full rounded-[10px] border border-[#2E2E2E] bg-[#121212] px-3 text-[13.5px] text-white placeholder:text-[#7A7A7A] focus:border-white focus:outline-none" type="password" placeholder="Repeat new password" autocomplete="new-password" required v-model="passwordRepeat">
          </div>
          <p class="m-0 mt-3 rounded-[10px] border border-[#5A2B28] bg-[#1E1212] px-3 py-2.5 text-[12.5px] font-semibold text-[#F08080]" role="alert" v-show="error">{{ error }}</p>
          <div class="mt-4 flex flex-wrap items-center justify-between gap-3">
            <router-link to="/login" class="text-[13px] text-[#9A9A9A] hover:text-white">Back to Log in</router-link>
            <button type="submit" :disabled="loading" class="h-[40px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5] disabled:opacity-60">{{ loading ? 'Saving…' : 'Update password' }}</button>
          </div>
        </form>
      </section>
    </div>
  </main>

  <footer class="mx-auto flex w-full max-w-[1240px] flex-wrap items-center justify-end gap-x-4 gap-y-2 px-[22px] py-5 font-mono text-[11px] text-[#7A7A7A] max-[767px]:px-4">
    <span class="font-sans"><button type="button" class="cursor-pointer border-0 bg-transparent p-0 font-semibold text-[#9A9A9A] hover:text-white" @click="window.__devscope.toast('Imprint page is not part of this demo.')">Imprint, Cookies &amp; Data Privacy</button></span>
  </footer>
</template>
