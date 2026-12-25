import { computed, type Ref } from 'vue';

import type { PublicOverview } from '../api';
import { t } from '../i18n';

/** Fogat's own network: every public address ends in this. */
export const DOMAIN = 'xero.lol';
/** Region chosen by ping rather than by name. */
export const NEAREST = 'nearest';

/** The places an address can be in, with how far each one is. */
export function useRegions(overview: Ref<PublicOverview | null>, pings: Ref<[string, number][]>) {
  const cityOf = (id: string) => overview.value?.regions.find((r) => r.id === id)?.city ?? id;
  const nearest = computed(() => pings.value[0]?.[0] ?? overview.value?.regions[0]?.id ?? '');
  const regionOptions = computed(() => [
    { value: NEAREST, label: t('public.nearest', { city: cityOf(nearest.value) }) },
    ...(overview.value?.regions ?? []).map((r) => {
      const ms = pings.value.find((p) => p[0] === r.id)?.[1];
      return { value: r.id, label: ms === undefined ? r.city : `${r.city} · ${ms} ms` };
    }),
  ]);
  return { cityOf, nearest, regionOptions };
}
