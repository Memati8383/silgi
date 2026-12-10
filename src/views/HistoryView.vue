<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import type { HistoryEntry } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import { formatBytes, formatDate, statusLabel, statusTone } from "../format";
import Icon from "../components/Icon.vue";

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
      <button class="btn" :disabled="!entries.length" @click="clear">
        <Icon name="trash" /> {{ t("history.clear") }}
      </button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span>{{ error }}</span>
    </div>

    <div v-if="loading" class="list">
      <div v-for="index in 5" :key="index" class="skeleton" style="height: 60px" />
    </div>

    <div v-else-if="!filtered.length" class="empty">
      <div class="empty-icon"><Icon name="history" /></div>
      <div class="empty-title">{{ t("history.empty") }}</div>
      <div class="empty-text">{{ t("history.subtitle") }}</div>
    </div>

    <div v-else class="list">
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
  </div>
</template>
