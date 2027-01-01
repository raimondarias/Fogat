<script setup lang="ts">
import { ArrowLeft, Check, Download, LoaderCircle } from 'lucide-vue-next';
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';

import ProjectIcon from '../../components/ProjectIcon.vue';
import Sheet from '../../components/Sheet.vue';
import { toast } from '../../feedback';
import { onBack } from '../../here';
import { formatLocale, problem, s, t } from '../../i18n';
import { ask, type ContentKind, type Project, type SearchPage, type Version, type Versions } from '../../link';

/** Looks on Modrinth for something to add: plugins and mods, or datapacks for a world. */
const props = defineProps<{ server: number; kind: ContentKind; world?: string; installed: string[]; locked: boolean; stopText: string; javaBeta?: boolean }>();
const emit = defineEmits<{ close: []; changed: [] }>();

const label = computed(() => s(props.kind === 'datapack' ? 'worlds.searchPacks' : 'content.search'));
const query = ref('');
const hits = ref<Project[]>([]);
const total = ref(0);
/** Where the next page starts. */
const next = ref(0);
const searching = ref(true);
const failed = ref('');
/** Only the latest search counts. */
let round = 0;
async function search(more = false) {
  const mine = ++round;
  [searching.value, failed.value] = [true, ''];
  try {
    const offset = more ? next.value : 0;
    const page = (await ask({ do: 'search', server: props.server, kind: props.kind, query: query.value.trim(), offset })) as SearchPage;
    if (mine !== round) return;
    const before = more ? hits.value : [];
    const known = new Set(before.map((one) => one.projectId));
    hits.value = [...before, ...page.hits.filter((one) => !known.has(one.projectId))];
    next.value = offset + page.hits.length;
    total.value = page.hits.length ? page.total : next.value;
  } catch (error) {
    if (mine !== round) return;
    failed.value = problem(error);
  }
  searching.value = false;
}
let timer: ReturnType<typeof setTimeout> | undefined;
watch(query, () => {
  clearTimeout(timer);
  round++;
  searching.value = true;
  timer = setTimeout(() => void search(), 350);
});
onMounted(() => void search());
onUnmounted(() => clearTimeout(timer));

const top = ref<HTMLElement>();
const back = ref<HTMLButtonElement>();
const chosen = ref<Project | null>(null);
const found = ref<Versions | null>(null);
const problemText = ref('');
/** Why the last installation did not work. */
const refused = ref('');
let scrolled = 0;
let opener: HTMLElement | null = null;
async function open(project: Project, event: Event) {
  const dialog = top.value?.closest('dialog');
  [scrolled, opener] = [dialog?.scrollTop ?? 0, event.currentTarget as HTMLElement];
  [chosen.value, refused.value] = [project, ''];
  void loadVersions();
  await nextTick();
  dialog?.scrollTo(0, 0);
  back.value?.focus();
}
async function close() {
  chosen.value = null;
  await nextTick();
  top.value?.closest('dialog')?.scrollTo(0, scrolled);
  opener?.focus({ preventScroll: true });
}
// Android's "back" goes from a project to the list, and only then closes.
let leaveProject: (() => void) | undefined;
watch(() => !!chosen.value, (is) => {
  leaveProject?.();
  leaveProject = is ? onBack(() => void close()) : undefined;
});
onUnmounted(() => leaveProject?.());
async function loadVersions() {
  const project = chosen.value?.projectId;
  if (!project) return;
  [found.value, problemText.value] = [null, ''];
  try {
    const answer = (await ask({ do: 'versions', server: props.server, kind: props.kind, project })) as Versions;
    if (chosen.value?.projectId === project) found.value = answer;
  } catch (error) {
    if (chosen.value?.projectId === project) problemText.value = problem(error);
  }
}

const fits = (version: Version) => version.gameVersions.includes(found.value?.game ?? '');
const best = computed(() => found.value?.versions.find(fits));
/** The version being installed, or `best` for the newest one that fits. */
const installing = ref<string | null>(null);
async function install(version: string | null) {
  const project = chosen.value;
  const newest = version ?? best.value?.id;
  if (!project || !newest || installing.value) return;
  [installing.value, refused.value] = [version ?? 'best', ''];
  try {
    if (props.kind === 'datapack') await ask({ do: 'installDatapack', server: props.server, world: props.world ?? '', project: project.projectId, version: newest });
    else await ask({ do: 'install', server: props.server, project: project.projectId, version });
    toast('good', s('content.installedOk', { name: project.title }));
    emit('changed');
  } catch (error) {
    // Here and not in a notice: it has to be read next to the button.
    refused.value = problem(error);
  }
  installing.value = null;
}

const short = (value: number) => new Intl.NumberFormat(formatLocale.value, { notation: 'compact', maximumFractionDigits: 1 }).format(value);
const day = (value: string) => new Intl.DateTimeFormat(formatLocale.value, { dateStyle: 'medium' }).format(new Date(value));
const games = (list: string[]) => (list.length > 3 ? `${list[0]} – ${list.at(-1)}` : list.join(', '));
const typeName = (type: string) => (type === 'beta' || type === 'alpha' ? s(`versions.${type}`) : t('browse.release'));
</script>

<template>
  <Sheet :title="label" tall @close="emit('close')">
    <p v-if="locked && !installing" ref="top" class="card small" role="status">{{ stopText }}</p>
    <span v-else ref="top" hidden />
    <p v-if="javaBeta" class="card warn">{{ t('browse.soulshaleJava') }}</p>

    <div v-show="!chosen" class="stack">
      <input v-model="query" class="field" type="search" maxlength="100" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" enterkeyhint="search" :aria-label="label" :placeholder="label" />
      <p class="sr" role="status">{{ searching ? t('common.loading') : failed || s('browse.total', { count: total }) }}</p>
      <ul v-if="hits.length" class="list results" :class="{ stale: searching }" :aria-busy="searching">
        <li v-for="project in hits" :key="project.projectId">
          <button type="button" class="item row hit" @click="open(project, $event)">
            <ProjectIcon :url="project.iconUrl" />
            <span class="grow">
              <span class="title" dir="auto">{{ project.title }}</span>
              <span class="soft small line">{{ s('browse.by', { author: project.author }) }}</span>
              <span class="small about" dir="auto">{{ project.description }}</span>
              <span class="soft small meta">
                <Download :size="14" aria-hidden="true" /><span class="sr">{{ s('browse.sort.downloads') }}</span>{{ short(project.downloads) }}
                <span v-if="installed.includes(project.projectId)" class="tag has"><Check :size="14" aria-hidden="true" />{{ s('content.isInstalled') }}</span>
              </span>
            </span>
          </button>
        </li>
      </ul>
      <div v-if="failed" class="card stack">
        <p>{{ failed }}</p>
        <button type="button" class="button" @click="search(hits.length > 0 && next < total)">{{ t('common.retry') }}</button>
      </div>
      <p v-else-if="searching && !hits.length" class="wait"><LoaderCircle class="spin soft" :size="24" aria-hidden="true" /></p>
      <p v-else-if="!hits.length" class="soft">{{ s('content.noResults') }}</p>
      <button v-else-if="next < total" type="button" class="button wide" :disabled="searching" @click="search(true)">
        <LoaderCircle v-if="searching" class="spin" :size="20" aria-hidden="true" />{{ t('browse.more') }}
      </button>
    </div>

    <div v-if="chosen" class="stack">
      <button ref="back" type="button" class="button start" @click="close"><ArrowLeft class="flip" :size="20" aria-hidden="true" />{{ t('common.back') }}</button>
      <div class="row hit">
        <ProjectIcon :url="chosen.iconUrl" />
        <div class="grow">
          <h3 dir="auto">{{ chosen.title }}</h3>
          <p class="soft small">{{ s('browse.by', { author: chosen.author }) }}</p>
        </div>
      </div>
      <p dir="auto">{{ chosen.description }}</p>
      <p v-if="installed.includes(chosen.projectId)" class="tag has start" role="status"><Check :size="14" aria-hidden="true" />{{ s('content.isInstalled') }}</p>
      <p v-if="refused" class="card wrong" role="alert">{{ refused }}</p>
      <div v-if="problemText" class="card stack">
        <p>{{ problemText }}</p>
        <button type="button" class="button" @click="loadVersions">{{ t('common.retry') }}</button>
      </div>
      <p v-else-if="!found" class="wait" role="status"><LoaderCircle class="spin soft" :size="24" aria-hidden="true" /><span class="sr">{{ t('common.loading') }}</span></p>
      <template v-else>
        <button v-if="best" type="button" class="button main wide" :disabled="locked || installing !== null" @click="install(null)">
          <LoaderCircle v-if="installing === 'best'" class="spin" :size="20" aria-hidden="true" /><Download v-else :size="20" aria-hidden="true" />
          {{ installing === 'best' ? s('content.preparing') : s('content.install') }}
        </button>
        <p v-else class="card">{{ s('content.noVersions') }}</p>
        <ul v-if="found.versions.length" class="list raised">
          <li v-for="version in found.versions" :key="version.id">
            <button type="button" class="item row" :disabled="locked || installing !== null" @click="install(version.id)">
              <span class="grow">
                <span class="title"><span class="sr">{{ s('content.install') }}: </span>{{ version.versionNumber }} <span class="tag">{{ typeName(version.versionType) }}</span></span>
                <span class="small line" :class="fits(version) ? 'soft' : 'other'">Minecraft {{ games(version.gameVersions) }}</span>
                <span v-if="version.datePublished" class="soft small line">{{ day(version.datePublished) }}</span>
              </span>
              <LoaderCircle v-if="installing === version.id" class="spin" :size="20" aria-hidden="true" /><Download v-else :size="20" class="soft" aria-hidden="true" />
            </button>
          </li>
        </ul>
      </template>
    </div>
  </Sheet>
</template>

<style scoped>
.results {
  flex-shrink: 0;
  transition: opacity 0.2s;
}
.stale {
  opacity: 0.6;
}
.hit {
  align-items: flex-start;
}
.title {
  display: block;
  color: var(--strong);
  font-weight: 500;
}
.line {
  display: block;
}
.about {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
}
.meta,
.has {
  display: flex;
  align-items: center;
  gap: 0.25rem;
}
.has {
  color: var(--good);
}
.meta .has {
  margin-inline-start: 0.5rem;
}
.start {
  align-self: flex-start;
}
.wait {
  display: grid;
  place-items: center;
  height: 5rem;
}
.wrong {
  color: var(--bad);
}
.other {
  color: var(--warn);
}
</style>
