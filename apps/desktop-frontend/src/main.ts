import { createApp } from 'vue';
import { createRouter, createWebHashHistory } from 'vue-router';

import App from './App.vue';
import CreateServerView from './views/CreateServerView.vue';
import ServerDetailView from './views/ServerDetailView.vue';
import ServersView from './views/ServersView.vue';
import SettingsView from './views/SettingsView.vue';
import './styles.css';

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'servers', component: ServersView },
    { path: '/create', name: 'create', component: CreateServerView },
    { path: '/server/:id', name: 'server-detail', component: ServerDetailView },
    { path: '/settings', name: 'settings', component: SettingsView },
  ],
});

createApp(App).use(router).mount('#app');
