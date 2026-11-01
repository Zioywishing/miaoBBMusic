import { createRouter, createWebHashHistory } from 'vue-router'

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', redirect: '/search' },
    { path: '/login', component: () => import('@/pages/login/index.vue') },
    { path: '/search', component: () => import('@/pages/search/index.vue') },
    { path: '/video/:videoId', component: () => import('@/pages/video-detail/index.vue'), props: true },
    { path: '/player', component: () => import('@/pages/player/index.vue'), meta: { player: true }, children: [{path:'plugins/:pluginId',component:()=>import('@/pages/plugin-detail/index.vue'),meta:{pluginMode:'playback'}}] },
    { path: '/favorites', component: () => import('@/pages/favorites/index.vue') },
    {path:'/plugins/:pluginId',component:()=>import('@/pages/plugin-detail/index.vue'),meta:{pluginMode:'settings'}},
    { path: '/plugins', component: () => import('@/pages/plugins/index.vue') },
    { path: '/settings', component: () => import('@/pages/settings/index.vue') },
    { path: '/:pathMatch(.*)*', redirect: '/search' },
  ],
})
