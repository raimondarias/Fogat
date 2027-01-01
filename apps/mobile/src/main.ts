import { createApp } from 'vue';

import { startAccount } from './account';
import App from './App.vue';
import { inside } from './here';
import { startLanguage } from './i18n';
import { start } from './link';
import './styles.css';

// The Android app already brings its files with it.
if ('serviceWorker' in navigator && import.meta.env.PROD && !inside) void navigator.serviceWorker.register('/sw.js');
void Promise.allSettled([startLanguage(), startAccount()]).then(() => {
  createApp(App).mount('#app');
  void start();
});
