import { createApp } from 'vue';

import App from './App.vue';
import { startLanguage } from './i18n';
import { start } from './link';
import './styles.css';

if ('serviceWorker' in navigator && import.meta.env.PROD) void navigator.serviceWorker.register('/sw.js');
void startLanguage().finally(() => {
  createApp(App).mount('#app');
  void start();
});
