import { failLoading, loadingAt, startLoading } from './loading';

startLoading();
// Apart, so the loading screen moves while the rest is being read.
import('./app').then(() => loadingAt(45), failLoading);
