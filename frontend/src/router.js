import { createRouter, createWebHashHistory } from 'vue-router'
import { auth } from './store/auth.js'

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'dashboard', component: () => import('./pages/DashboardView.vue'), meta: { title: 'Wakapi — Activity overview', crumb: 'Dashboard', nav: 'overview', layout: 'shell', requiresAuth: true } },
    { path: '/leaderboard', name: 'leaderboard', component: () => import('./pages/LeaderboardView.vue'), meta: { title: 'Leaderboard — Wakapi', crumb: 'Leaderboard', nav: 'view-leaderboard', layout: 'shell', requiresAuth: true } },
    { path: '/projects', name: 'projects', component: () => import('./pages/ProjectsView.vue'), meta: { title: 'Projects — Wakapi', crumb: 'Projects', nav: 'view-projects', layout: 'shell', requiresAuth: true } },
    { path: '/resources', name: 'resources', component: () => import('./pages/ResourcesView.vue'), meta: { title: 'Resources — Wakapi', crumb: 'Resources', nav: 'view-resources', layout: 'shell' } },
    { path: '/setup-instructions', name: 'setup', component: () => import('./pages/SetupView.vue'), meta: { title: 'Setup — Wakapi', crumb: 'Initial setup', nav: 'view-setup', layout: 'shell' } },
    { path: '/api-docs', name: 'apidocs', component: () => import('./pages/ApiDocsView.vue'), meta: { title: 'API Docs — Wakapi', crumb: 'API Docs', nav: 'view-apidocs', layout: 'shell' } },
    { path: '/settings', name: 'settings', component: () => import('./pages/SettingsView.vue'), meta: { title: 'Settings — Wakapi', crumb: 'Settings', nav: 'view-settings', layout: 'shell', requiresAuth: true } },
    { path: '/login', name: 'login', component: () => import('./pages/LoginView.vue'), meta: { title: 'Log in — Wakapi', layout: 'bare', guestOnly: true } },
    { path: '/register', name: 'register', component: () => import('./pages/RegisterView.vue'), meta: { title: 'Sign up — Wakapi', layout: 'bare', guestOnly: true } },
    { path: '/reset-password', name: 'reset-password', component: () => import('./pages/ResetPasswordView.vue'), meta: { title: 'Reset Password — Wakapi', layout: 'bare' } },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

router.beforeEach(async (to) => {
  await auth.ensureReady()
  if (to.meta.requiresAuth && !auth.user) {
    return { path: '/login', query: to.fullPath !== '/' ? { next: to.fullPath } : undefined }
  }
  if (to.meta.guestOnly && auth.user) {
    return { path: '/' }
  }
  return true
})

export default router
