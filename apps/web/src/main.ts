import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from '@/App.vue'
import { createServices } from '@/app/createServices'
import { router } from '@/app/router/index'
import { SERVICES_KEY } from '@/services/context'

const app = createApp(App)
app.use(createPinia())
app.use(router)
app.provide(SERVICES_KEY, createServices())
app.mount('#app')
