<script setup>
/* Setup instructions — replica of setup.html. The API key in the config
 snippet is live: taken from the signed-in user's key when available. */
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import { auth } from '../store/auth.js'

const router = useRouter()
const apiKey = computed(() => auth.user?.api_key || 'ds_live_9f27c1a4_demo_key')

function copyApiKey() {
  const val = apiKey.value
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(val).then(
      () => window.__devscope.toast('Copied to clipboard.'),
      () => window.__devscope.toast('Copy failed — select the text manually.'))
  } else window.__devscope.toast('Copy unavailable in this browser.')
}
const toast = m => window.__devscope.toast(m)
</script>

<template>
  <div id="view-setup" class="mx-auto max-w-[1240px] scroll-mt-[120px] pt-[26px]">
    <div class="max-[767px]:px-1">
      <button type="button" class="mb-4 inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[#2E2E2E] bg-[#121212] px-3 py-1.5 text-xs font-semibold text-white transition-colors duration-[120ms] hover:border-[#111110]" @click="router.push('/resources')"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 5l-7 7 7 7"/></svg>Resources</button>
      <h2 class="m-0 mt-1.5 font-disp text-[30px] font-semibold leading-tight tracking-[-.02em] text-white">Setup Instructions</h2>
      <p class="m-0 mt-2 max-w-[720px] text-[13.5px] leading-[1.55] text-[#9A9A9A]">Get started tracking your coding time with DevScope in just a few steps – simple and easy!</p>
      <div class="mt-8 max-w-[860px] space-y-10">
        <div class="flex gap-4">
          <span class="grid h-[38px] w-[38px] shrink-0 place-items-center rounded-full bg-[#171715] font-disp text-[15px] font-semibold text-white">1</span>
          <div>
            <h3 class="m-0 text-[15px] font-semibold text-white">Install the WakaTime plugin</h3>
            <p class="m-0 mt-1.5 text-[13px] leading-[1.55] text-[#9A9A9A]">First step is to download and install the WakaTime plugin into your editor or IDE. Available for Visual Studio Code, PyCharm, IntelliJ, Neovim and many more – even Chrome or Firefox are supported.</p>
            <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5] mt-3" @click="toast('Opening the WakaTime plugins page in a new tab (demo)')">Download Plugin ↗</button>
          </div>
        </div>
        <div class="flex gap-4">
          <span class="grid h-[38px] w-[38px] shrink-0 place-items-center rounded-full bg-[#171715] font-disp text-[15px] font-semibold text-white">2</span>
          <div class="min-w-0 flex-1">
            <h3 class="m-0 text-[15px] font-semibold text-white">Update your config</h3>
            <p class="m-0 mt-1.5 text-[13px] leading-[1.55] text-[#9A9A9A]">After having installed one or more IDE plugins, you will have to adapt the WakaTime config file in your home directory.</p>
            <p class="m-0 mt-2 text-[13px] leading-[1.6] text-[#9A9A9A]"><span class="font-semibold text-white">On Linux / macOS:</span> <span class="font-mono text-[12.5px]">~/.wakatime.cfg</span><br><span class="font-semibold text-white">On Windows:</span> <span class="font-mono text-[12.5px]">%USERPROFILE%\.wakatime.cfg</span></p>
            <p class="m-0 mt-2 text-[13px] leading-[1.55] text-[#9A9A9A]">Open the file with your favorite editor and adapt the API URL and key like this:</p>
            <div class="relative mt-3 rounded-[12px] border border-[#2E2E2E] bg-[#141414] px-4 py-3.5 font-mono text-[12px] leading-[1.7] text-white">
              <button type="button" class="absolute right-3 top-3 cursor-pointer rounded-full border border-[#2E2E2E] bg-[#121212] px-2.5 py-1 font-sans text-[11px] font-semibold text-white transition-colors duration-[120ms] hover:border-[#111110]" @click="copyApiKey">Copy</button>
              [settings]<br>api_url = https://devscope.lintaslabs.id/api<br>api_key = <span id="api-key-instruction">{{ apiKey }}</span>
            </div>
            <p class="m-0 mt-2 text-xs text-[#7A7A7A]">Your real key is in Settings → API Keys.</p>
          </div>
        </div>
        <div class="flex gap-4">
          <span class="grid h-[38px] w-[38px] shrink-0 place-items-center rounded-full bg-[#171715] font-disp text-[15px] font-semibold text-white">3</span>
          <div>
            <h3 class="m-0 text-[15px] font-semibold text-white">Start coding!</h3>
            <p class="m-0 mt-1.5 text-[13px] leading-[1.55] text-[#9A9A9A]">You're done! Restart your editor or IDE and jump straight into coding. After a short while, you will see your coding activity appear on the dashboard, providing detailed project insights and statistics about your favorite editor, operating system, programming language and more.</p>
            <button type="button" class="h-[36px] shrink-0 cursor-pointer rounded-[10px] bg-white px-4 text-[13px] font-semibold text-black transition-colors duration-[120ms] hover:bg-[#E5E5E5] mt-3" @click="router.push('/')">Go to Dashboard</button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
