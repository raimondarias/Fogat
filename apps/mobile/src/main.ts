import { createApp } from 'vue';

import { startAccount } from './account';
import App from './App.vue';
import { startLanguage } from './i18n';
import { start } from './link';
import './here';
import './styles.css';

if ('serviceWorker' in navigator && import.meta.env.PROD) void navigator.serviceWorker.register('/sw.js');
void Promise.allSettled([startLanguage(), startAccount()]).then(() => {
  createApp(App).mount('#app');
  void start();
});
