<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { HistoryEntry } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import { formatBytes, formatDate, statusLabel, statusTone } from "../format";
import Icon from "../components/Icon.vue";
import ListState from "../components/ListState.vue";

const emit = defineEmits<{ notify: [text: string, error?: boolean] }>();

const entries = ref<HistoryEntry[]>([]);
const loading = ref(true);
const error = ref("");
const search = ref("");
const expanded = ref<Set<string>>(new Set());

onMounted(load);

async function load() {
  loading.value = true;
  error.value = "";
  try {
    entries.value = await api.listHistory();
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  if (!query) return entries.value;
  return entries.value.filter((entry) =>
    [entry.appName, entry.publisher, entry.status, entry.log]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(query),
  );
});

function toggle(id: string) {
  const next = new Set(expanded.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  expanded.value = next;
}

async function clear() {
  if (!window.confirm(t("history.confirmClear"))) return;
  try {
    await api.clearHistory();
    entries.value = [];
    emit("notify", t("history.clear"));
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  }
}

/// Ask where to save, then write the report the backend rendered. The file
/// never leaves the machine unless the user moves it.
async function exportReport(kind: "md" | "json") {
  try {
    const content = await api.exportReport(kind === "json" ? "json" : "md");
    const picked = await invoke<string | null>("plugin:dialog|save", {
      defaultPath:
        kind === "json" ? "silgi-report.json" : "silgi-report.md",
      filters:
        kind === "json"
          ? [{ name: "JSON", extensions: ["json"] }]
          : [{ name: "Markdown", extensions: ["md"] }],
    });
    if (!picked) return;
    await writeFile(picked, content);
    emit("notify", t("history.exported"), false);
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  }
}

async function writeFile(path: string, content: string) {
  await api.writeTextFile(path, content);
}
</script>

<template>
  <div>
    <div class="toolbar">
      <div class="search-box">
        <Icon name="search" />
        <input v-model="search" type="search" :placeholder="t('common.searchPlaceholder')" />
      </div>
      <div class="grow" />
      <span class="badge">{{ entries.length }}</span>
      <button class="btn" :disabled="!entries.length" @click="exportReport('md')">
        <Icon name="updates" /> {{ t("history.exportMd") }}
      </button>
      <button class="btn" :disabled="!entries.length" @click="exportReport('json')">
        <Icon name="packages" /> {{ t("history.exportJson") }}
      </button>
      <button class="btn" :disabled="!entries.length" @click="clear">
        <Icon name="trash" /> {{ t("history.clear") }}
      </button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span>{{ error }}</span>
    </div>

    <ListState
      :loading="loading"
      :count="filtered.length"
      empty-icon="history"
      :empty-title="t('history.empty')"
      :skeletons="5"
      :skeleton-height="60"
    >
      <template #empty>
        <div class="empty-text">{{ t("history.subtitle") }}</div>
      </template>
      <div class="list">
      <div v-for="entry in filtered" :key="entry.id" class="card" style="padding: 0">
        <div class="row interactive" style="box-shadow: none; background: transparent" @click="toggle(entry.id)">
          <div class="app-icon fallback" style="font-size: 12px"><Icon name="history" /></div>
          <div class="row-main">
            <div class="row-title">{{ entry.appName }}</div>
            <div class="row-sub">
              {{ formatDate(entry.createdAt) }}
              <template v-if="entry.publisher"> · {{ entry.publisher }}</template>
              <template v-if="entry.itemCount"> · {{ entry.itemCount }} {{ t("common.items") }}</template>
              <template v-if="entry.sizeBytes"> · {{ formatBytes(entry.sizeBytes) }}</template>
            </div>
          </div>
          <div class="row-meta">
            <span class="badge" :class="statusTone(entry.status)">{{ statusLabel(entry.status) }}</span>
          </div>
          <div class="row-actions">
            <button v-if="entry.log" class="btn ghost icon"><Icon name="chevron" /></button>
          </div>
        </div>
        <div v-if="expanded.has(entry.id) && entry.log" style="border-top: 1px solid var(--border); padding: 12px 14px">
          <pre class="log">{{ entry.log }}</pre>
        </div>
      </div>
      </div>
    </ListState>
  </div>
</template>
