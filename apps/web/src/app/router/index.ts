import { createRouter, createWebHashHistory } from 'vue-router'

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', redirect: '/search' },
    { path: '/login', component: () => import('@/pages/login/index.vue') },
    { path: '/search', component: () => import('@/pages/search/index.vue') },
    { path: '/video/:videoId', component: () => import('@/pages/video-detail/index.vue'), props: true, meta: { motionDepth: 1, mediaEntry: true }, children: [{ path: 'plugins/:pluginId', component: () => import('@/pages/plugin-detail/index.vue'), meta: { pluginMode: 'playback' } }] },
    { path: '/player', component: () => import('@/pages/player/index.vue'), meta: { player: true, motionDepth: 2 }, children: [{path:'plugins/:pluginId',component:()=>import('@/pages/plugin-detail/index.vue'),meta:{pluginMode:'playback'}}] },
    { path: '/favorites', component: () => import('@/pages/favorites/index.vue'), meta: { motionOrder: 1 } },
    {path:'/plugins/:pluginId',component:()=>import('@/pages/plugin-detail/index.vue'),meta:{pluginMode:'settings', motionDepth: 2}},
    { path: '/plugins', component: () => import('@/pages/plugins/index.vue'), meta: { motionDepth: 1 } },
    { path: '/settings', component: () => import('@/pages/settings/index.vue'), meta: { motionOrder: 2 } },
    { path: '/:pathMatch(.*)*', redirect: '/search' },
  ],
})
