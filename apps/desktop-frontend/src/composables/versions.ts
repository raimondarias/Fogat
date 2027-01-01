import { ref, type Ref } from 'vue';

import * as api from '../api';

/** The versions of a kind of server, the newest one chosen. */
export function useVersions(kind: Readonly<Ref<string>>) {
  const versions = ref<string[]>([]);
  const version = ref('');
  const loading = ref(false);
  const error = ref('');

  async function load() {
    const wanted = kind.value;
    loading.value = true;
    error.value = '';
    versions.value = [];
    version.value = '';
    try {
      const list = await api.listVersions(wanted);
      if (kind.value !== wanted) return;
      versions.value = list;
      version.value = list[0] ?? '';
    } catch (failure) {
      if (kind.value === wanted) error.value = api.errorMessage(failure);
    } finally {
      if (kind.value === wanted) loading.value = false;
    }
  }

  return { versions, version, loading, error, load };
}
