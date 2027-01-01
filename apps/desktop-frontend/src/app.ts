import { createApp } from 'vue';
import { createRouter, createWebHashHistory } from 'vue-router';

import App from './App.vue';
import { watchKeyboard } from './composables/keyboard';
import CreateServerView from './views/CreateServerView.vue';
import FarServerView from './views/FarServerView.vue';
import ImportServerView from './views/ImportServerView.vue';
import ServerDetailView from './views/ServerDetailView.vue';
import ServersView from './views/ServersView.vue';
import './styles.css';

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'servers', component: ServersView },
    { path: '/create', name: 'create', component: CreateServerView },
    { path: '/import', name: 'import', component: ImportServerView },
    { path: '/server/:id', name: 'server-detail', component: ServerDetailView },
    { path: '/device/:device/:server', name: 'far-server', component: FarServerView },
    { path: '/:rest(.*)*', redirect: '/' },
  ],
});

/** Everything but the loading screen, which is there from before. */
watchKeyboard();
createApp(App).use(router).mount('#app');
