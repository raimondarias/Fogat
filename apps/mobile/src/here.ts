/**
 * The Android app can host servers in the phone itself, with the whole of Fogat
 * and not only this panel. It says so in the address it opens.
 */
const KEY = 'fogat-host';
const asked = new URLSearchParams(location.search);
if (asked.has('host')) {
  sessionStorage.setItem(KEY, '1');
  history.replaceState(history.state, '', location.pathname + location.hash);
}
export const canHost = sessionStorage.getItem(KEY) === '1';
export const openHere = (): void => location.assign('intent://here#Intent;scheme=fogat;package=net.xerohost.fogat;end');
