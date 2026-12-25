import { createApp } from 'vue'
import App from './App.vue'
import router from './router.js'
import './styles/font.css'
import './styles/custom.css'

createApp(App).use(router).mount('#app')
