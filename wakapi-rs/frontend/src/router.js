import { createRouter, createWebHashHistory } from 'vue-router'

export default createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'dashboard', component: () => import('./pages/DashboardView.vue'), meta: { title: 'DevScope — Lintas Labs engineering activity', crumb: 'DevScope', nav: 'overview', layout: 'shell' } },
    { path: '/leaderboard', name: 'leaderboard', component: () => import('./pages/LeaderboardView.vue'), meta: { title: 'Leaderboard — DevScope', crumb: 'Leaderboard', nav: 'view-leaderboard', layout: 'shell' } },
    { path: '/projects', name: 'projects', component: () => import('./pages/ProjectsView.vue'), meta: { title: 'Projects — DevScope', crumb: 'Projects', nav: 'view-projects', layout: 'shell' } },
    { path: '/resources', name: 'resources', component: () => import('./pages/ResourcesView.vue'), meta: { title: 'Resources — DevScope', crumb: 'Resources', nav: 'view-resources', layout: 'shell' } },
    { path: '/setup-instructions', name: 'setup', component: () => import('./pages/SetupView.vue'), meta: { title: 'Setup — DevScope', crumb: 'Initial setup', nav: 'view-setup', layout: 'shell' } },
    { path: '/api-docs', name: 'apidocs', component: () => import('./pages/ApiDocsView.vue'), meta: { title: 'API Docs — DevScope', crumb: 'API Docs', nav: 'view-apidocs', layout: 'shell' } },
    { path: '/settings', name: 'settings', component: () => import('./pages/SettingsView.vue'), meta: { title: 'Settings — DevScope', crumb: 'Settings', nav: 'view-settings', layout: 'shell' } },
    { path: '/login', name: 'login', component: () => import('./pages/LoginView.vue'), meta: { title: 'Log in — DevScope', layout: 'bare' } },
    { path: '/register', name: 'register', component: () => import('./pages/RegisterView.vue'), meta: { title: 'Sign up — DevScope', layout: 'bare' } },
    { path: '/reset-password', name: 'reset-password', component: () => import('./pages/ResetPasswordView.vue'), meta: { title: 'Reset Password — DevScope', layout: 'bare' } },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})
