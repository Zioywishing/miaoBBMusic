import { createRouter, createWebHashHistory } from 'vue-router'

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', redirect: '/search' },
    { path: '/login', component: () => import('@/pages/login/index.vue'), meta: { standalone: true } },
    { path: '/search', component: () => import('@/pages/search/index.vue') },
    { path: '/video/:videoId', component: () => import('@/pages/video-detail/index.vue') },
    { path: '/player', component: () => import('@/pages/player/index.vue'), meta: { player: true } },
    { path: '/favorites', component: () => import('@/pages/favorites/index.vue') },
    { path: '/models', component: () => import('@/pages/models/index.vue') },
    { path: '/settings', component: () => import('@/pages/settings/index.vue') },
    { path: '/:pathMatch(.*)*', redirect: '/search' },
  ],
})
