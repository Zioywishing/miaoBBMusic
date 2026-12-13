import { createRouter, createWebHashHistory } from 'vue-router'

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', redirect: '/home' },
    { path: '/login', component: () => import('@/pages/login/index.vue') },
    { path: '/home', component: () => import('@/pages/home/index.vue'), meta: { motionOrder: 0 } },
    { path: '/ranking', name: 'ranking', component: () => import('@/pages/ranking/index.vue'), meta: { motionOrder: 0.25 } },
    { path: '/live', name: 'live', component: () => import('@/pages/live/index.vue'), meta: { motionOrder: 0.75 } },
    { path: '/live/:roomId', name: 'live-room', component: () => import('@/pages/live/room.vue'), props: true, meta: { motionDepth: 1 } },
    { path: '/following', name: 'following', component: () => import('@/pages/following/index.vue'), meta: { motionOrder: 0.5 } },
    { path: '/search', component: () => import('@/pages/search/index.vue'), meta: { motionOrder: 1 } },
    { path: '/history', component: () => import('@/pages/history/index.vue'), meta: { motionOrder: 2 } },
    { path: '/favorites', component: () => import('@/pages/favorites/index.vue'), meta: { motionOrder: 3 } },
    { path: '/messages', name: 'messages', component: () => import('@/pages/messages/index.vue'), meta: { motionOrder: 3.5 } },
    { path: '/downloads', name: 'downloads', component: () => import('@/pages/downloads/index.vue'), meta: { motionOrder: 3.75 } },
    { path: '/settings', component: () => import('@/pages/settings/index.vue'), meta: { motionOrder: 4 } },
    { path: '/space/:mid', component: () => import('@/pages/space/index.vue'), props: true, meta: { motionDepth: 1 } },
    { path: '/video/:videoId', component: () => import('@/pages/video-detail/index.vue'), props: true, meta: { motionDepth: 1, mediaEntry: true }, children: [{ path: 'plugins/:pluginId', component: () => import('@/pages/plugin-detail/index.vue'), meta: { pluginMode: 'playback' } }] },
    { path: '/player', component: () => import('@/pages/player/index.vue'), meta: { player: true, motionDepth: 2 }, children: [{ path: 'plugins/:pluginId', component: () => import('@/pages/plugin-detail/index.vue'), meta: { pluginMode: 'playback' } }] },
    { path: '/plugins/:pluginId', component: () => import('@/pages/plugin-detail/index.vue'), meta: { pluginMode: 'settings', motionDepth: 2 } },
    { path: '/plugins', component: () => import('@/pages/plugins/index.vue'), meta: { motionDepth: 1 } },
    { path: '/:pathMatch(.*)*', redirect: '/home' },
  ],
})
