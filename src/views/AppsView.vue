<script setup lang="ts">
import { computed, ref } from "vue";
import type { AppEntry, Settings, UninstallResult } from "../api";
import { api } from "../api";
import { t } from "../i18n";
import { appInitial, formatBytes, formatDateShort, sourceLabel, uninstallStatusMessage } from "../format";
import Icon from "../components/Icon.vue";
import ListState from "../components/ListState.vue";
import UninstallDialog from "../components/UninstallDialog.vue";
import BatchDialog from "../components/BatchDialog.vue";
import AppDetailsDialog from "../components/AppDetailsDialog.vue";

const props = defineProps<{
  apps: AppEntry[];
  loading: boolean;
  error: string;
  elevated: boolean;
  settings: Settings;
}>();
const emit = defineEmits<{
  refresh: [];
  elevate: [];
  notify: [text: string, error?: boolean];
  "open-leftovers": [appId: string];
  "open-quarantine": [];
  uninstalled: [];
}>();

const search = defineModel<string>("search", { default: "" });
const filter = ref("all");
const sort = ref("name");
const selected = ref<AppEntry | null>(null);
const selectionMode = ref(false);
const checked = ref<Set<string>>(new Set());
const batchOpen = ref(false);
const detailsFor = ref<AppEntry | null>(null);

const filters = ["all", "desktop", "store", "games", "packages", "portable"] as const;

const gameSources = ["steam", "epic", "ea", "gog", "battle_net", "riot"];
const packageSources = ["scoop", "chocolatey", "winget"];

function matchesFilter(app: AppEntry): boolean {
  if (filter.value === "all") return true;
  if (filter.value === "store") return app.source === "store";
  if (filter.value === "games") return gameSources.includes(app.source);
  if (filter.value === "packages") return packageSources.includes(app.source);
  if (filter.value === "portable") return app.source === "portable" || app.installer === "unknown" && !!app.tags?.includes("portable");
  if (filter.value === "desktop") {
    return (
      !gameSources.includes(app.source) &&
      !packageSources.includes(app.source) &&
      app.source !== "store" &&
      app.source !== "portable"
    );
  }
  return true;
}

const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  const list = props.apps.filter((app) => {
    if (!matchesFilter(app)) return false;
    if (!query) return true;
    return [app.name, app.publisher, app.installLocation, app.version]
      .filter(Boolean)
      .some((value) => String(value).toLowerCase().includes(query));
  });
  return [...list].sort((a, b) => {
    if (sort.value === "size") return (b.sizeBytes ?? 0) - (a.sizeBytes ?? 0);
    if (sort.value === "date") return (b.installDate ?? "").localeCompare(a.installDate ?? "");
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  });
});

const stats = computed(() => {
  const total = props.apps.length;
  const size = props.apps.reduce((sum, app) => sum + (app.sizeBytes ?? 0), 0);
  const store = props.apps.filter((app) => app.source === "store").length;
  const portable = props.apps.filter((app) => app.source === "portable").length;
  return { total, size, store, portable };
});

function iconFor(app: AppEntry): string {
  if (app.source === "store") return "store";
  if (gameSources.includes(app.source)) return "gamepad";
  if (packageSources.includes(app.source)) return "packages";
  return "pc";
}

function toneFor(app: AppEntry): string {
  if (app.isProtected) return "outline";
  if (gameSources.includes(app.source)) return "warning";
  if (app.source === "store") return "accent";
  return "outline";
}

function open(app: AppEntry) {
  if (selectionMode.value) {
    toggleChecked(app);
    return;
  }
  selected.value = app;
}

function toggleChecked(app: AppEntry) {
  const next = new Set(checked.value);
  if (next.has(app.id)) next.delete(app.id);
  else next.add(app.id);
  checked.value = next;
}

function toggleSelectionMode() {
  selectionMode.value = !selectionMode.value;
  checked.value = new Set();
}

function selectAllFiltered() {
  checked.value = new Set(filtered.value.map((app) => app.id));
}

const batchApps = computed(() =>
  props.apps.filter((app) => checked.value.has(app.id)),
);

const batchRemovable = computed(
  () => batchApps.value.filter((app) => !app.isProtected).length,
);

function onDone(result: UninstallResult) {
  emit("uninstalled");
  emit("notify", uninstallStatusMessage(result.status), result.status === "failed");
}

function onBatchDone() {
  emit("uninstalled");
  emit("notify", t("apps.batch.notifyDone"), false);
  checked.value = new Set();
  selectionMode.value = false;
}

function toggleFilter(value: string) {
  filter.value = value;
}
</script>

<template>
  <div>
    <div class="stats">
      <div class="stat">
        <div class="stat-label">{{ t("apps.stat.total") }}</div>
        <div class="stat-value">{{ stats.total }}</div>
      </div>
      <div class="stat">
        <div class="stat-label">{{ t("apps.stat.size") }}</div>
        <div class="stat-value">{{ formatBytes(stats.size) }}</div>
      </div>
      <div class="stat">
        <div class="stat-label">{{ t("apps.stat.store") }}</div>
        <div class="stat-value">{{ stats.store }}</div>
      </div>
      <div class="stat">
        <div class="stat-label">{{ t("apps.stat.portable") }}</div>
        <div class="stat-value">{{ stats.portable }}</div>
      </div>
    </div>

    <div class="toolbar">
      <div class="search-box">
        <Icon name="search" />
        <input
          v-model="search"
          type="search"
          :placeholder="t('apps.search')"
          aria-keyshortcuts="Control+K"
          :aria-label="t('apps.search')"
        />
        <kbd class="search-kbd" aria-hidden="true">Ctrl K</kbd>
      </div>
      <div class="chips">
        <button
          v-for="item in filters"
          :key="item"
          class="chip"
          :class="{ active: filter === item }"
          @click="toggleFilter(item)"
        >
          {{ t(`apps.filter.${item}`) }}
        </button>
      </div>
      <div class="grow" />
      <button
        class="chip"
        :class="{ active: selectionMode }"
        @click="toggleSelectionMode"
      >
        <Icon name="check" :size="12" /> {{ t("apps.batch.selectMode") }}
      </button>
      <select v-model="sort" class="select">
        <option value="name">{{ t("apps.sort.name") }}</option>
        <option value="size">{{ t("apps.sort.size") }}</option>
        <option value="date">{{ t("apps.sort.date") }}</option>
      </select>
      <button class="btn" :disabled="loading" @click="emit('refresh')">
        <Icon name="refresh" /> {{ t("common.refresh") }}
      </button>
    </div>

    <div v-if="selectionMode" class="banner mb-8" style="margin-bottom: 12px">
      <Icon name="check" />
      <span class="grow">
        {{ t("apps.batch.selectionCount", { count: checked.size }) }}
      </span>
      <button class="btn ghost" style="color: inherit; height: 24px" @click="selectAllFiltered">
        {{ t("common.selectAll") }}
      </button>
      <button class="btn ghost" style="color: inherit; height: 24px" @click="checked = new Set()">
        {{ t("common.deselectAll") }}
      </button>
      <button
        class="btn primary"
        style="height: 24px"
        :disabled="batchRemovable === 0"
        @click="batchOpen = true"
      >
        <Icon name="trash" :size="12" />
        {{ t("apps.batch.start", { count: batchRemovable }) }}
      </button>
    </div>

    <div v-if="!elevated" class="banner mb-8" style="margin-bottom: 12px">
      <Icon name="lock" />
      <span class="grow">{{ t("settings.elevationText") }}</span>
      <button class="btn ghost" style="color: inherit; height: 24px" @click="emit('elevate')">
        {{ t("common.elevate") }}
      </button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span class="grow">{{ error }}</span>
      <button class="btn ghost" style="color: inherit; height: 24px" @click="emit('refresh')">
        {{ t("common.retry") }}
      </button>
    </div>

    <ListState
      :loading="loading"
      :count="filtered.length"
      empty-icon="search"
      :empty-title="t('apps.noResults')"
      :skeletons="8"
    >
      <template #empty>
        <div class="empty-text">{{ t("apps.search") }}</div>
      </template>
      <div class="list">
      <div
        v-for="app in filtered"
        :key="app.id"
        class="row interactive"
        :class="{ selected: checked.has(app.id) }"
        @click="open(app)"
      >
        <input
          v-if="selectionMode"
          type="checkbox"
          class="row-check"
          :checked="checked.has(app.id)"
          :aria-label="app.name"
          @click.stop
          @change="toggleChecked(app)"
        />
        <img v-if="app.icon" :src="app.icon" class="app-icon" alt="" loading="lazy" />
        <div v-else class="app-icon fallback">{{ appInitial(app.name) }}</div>

        <div class="row-main">
          <div class="row-title">
            {{ app.name }}
            <span v-if="app.isProtected" class="badge outline" style="margin-left: 6px">
              <Icon name="lock" :size="10" /> {{ t("apps.protected") }}
            </span>
          </div>
          <div class="row-sub">
            {{ app.publisher || sourceLabel(app.source) }}
            <template v-if="app.version"> · {{ app.version }}</template>
            <template v-if="app.installLocation"> · {{ app.installLocation }}</template>
          </div>
        </div>

        <div class="row-meta">
          <span class="badge" :class="toneFor(app)">
            <Icon :name="iconFor(app)" :size="11" /> {{ sourceLabel(app.source) }}
          </span>
          <div class="meta-col">{{ formatBytes(app.sizeBytes) }}</div>
          <div class="meta-col">{{ formatDateShort(app.installDate) }}</div>
        </div>

        <div class="row-actions" @click.stop>
          <button
            class="btn ghost icon"
            :title="t('apps.details')"
            @click="detailsFor = app"
          >
            <Icon name="info" />
          </button>
          <button
            v-if="app.installLocation"
            class="btn ghost icon"
            :title="t('common.openFolder')"
            @click="api.openInExplorer(app.installLocation!)"
          >
            <Icon name="folder" />
          </button>
          <button class="btn" :disabled="app.isProtected" @click="open(app)">
            <Icon name="trash" /> {{ t("apps.uninstall") }}
          </button>
        </div>
      </div>
      </div>
    </ListState>

    <UninstallDialog
      v-if="selected"
      :app="selected"
      :settings="settings"
      @close="selected = null"
      @done="onDone"
      @open-quarantine="emit('open-quarantine')"
    />

    <BatchDialog
      v-if="batchOpen"
      :apps="batchApps"
      :settings="settings"
      @close="batchOpen = false"
      @done="onBatchDone"
      @open-quarantine="emit('open-quarantine')"
    />

    <AppDetailsDialog
      v-if="detailsFor"
      :app="detailsFor"
      @close="detailsFor = null"
      @uninstall="
        selected = detailsFor;
        detailsFor = null;
      "
    />
  </div>
</template>
