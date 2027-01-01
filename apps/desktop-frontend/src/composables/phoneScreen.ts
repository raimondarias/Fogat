import { phoneBars } from '../api';
import { phone } from './shell';

/** On a phone everything is a size smaller, and nothing goes under the clock. */
export function fitPhoneScreen(): void {
  if (!phone) return;
  const root = document.documentElement;
  root.dataset.phone = '';
  const fit = async () => {
    const [top, bottom] = await phoneBars();
    root.style.setProperty('--safe-top', `${top}px`);
    root.style.setProperty('--safe-bottom', `${bottom}px`);
  };
  const again = () => void fit().catch(() => undefined);
  again();
  // Turned, or with the keyboard open, they are others.
  window.addEventListener('resize', again);
}
