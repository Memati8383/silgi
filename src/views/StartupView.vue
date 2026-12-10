<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import type { StartupEntry, StartupKind } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import Icon from "../components/Icon.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";

defineProps<{ elevated: boolean }>();
const emit = defineEmits<{ notify: [text: string, error?: boolean] }>();

const entries = ref<StartupEntry[]>([]);
const loading = ref(true);
const error = ref("");
const search = ref("");
const filter = ref<"all" | StartupKind>("all");
const busy = ref<Set<string>>(new Set());

const kinds: Array<"all" | StartupKind> = ["all", "registry", "folder", "service", "task"];

onMounted(load);

async function load(force = false) {
  loading.value = true;
  error.value = "";
  try {
    entries.value = await api.listStartup(force);
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  return entries.value.filter((entry) => {
    if (filter.value !== "all" && entry.kind !== filter.value) return false;
    if (!query) return true;
    return [entry.name, entry.command, entry.location]
      .join(" ")
      .toLowerCase()
      .includes(query);
  });
});

const counts = computed(() => {
  const result: Record<string, number> = { all: entries.value.length };
  for (const kind of ["registry", "folder", "service", "task"]) {
    result[kind] = entries.value.filter((entry) => entry.kind === kind).length;
  }
  return result;
});

async function toggle(entry: StartupEntry) {
  const next = !entry.enabled;
  busy.value = new Set(busy.value).add(entry.id);
  try {
    await api.setStartup(entry.id, next);
    entry.enabled = next;
  } catch (cause) {
    emit("notify", `${t("startup.toggleError")}: ${friendlyError(cause)}`, true);
  } finally {
    const set = new Set(busy.value);
    set.delete(entry.id);
    busy.value = set;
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
      <div class="chips">
        <button
          v-for="kind in kinds"
          :key="kind"
          class="chip"
          :class="{ active: filter === kind }"
          @click="filter = kind"
        >
          {{ kind === "all" ? t("common.all") : t(`startup.kind.${kind}`) }}
          <span class="muted">{{ counts[kind] ?? 0 }}</span>
        </button>
      </div>
      <div class="grow" />
      <button class="btn" :disabled="loading" @click="load(true)">
        <Icon name="refresh" /> {{ t("common.refresh") }}
      </button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span>{{ error }}</span>
    </div>

    <div v-if="loading" class="list">
      <div v-for="index in 6" :key="index" class="skeleton" />
    </div>

    <div v-else-if="!filtered.length" class="empty">
      <div class="empty-icon"><Icon name="startup" /></div>
      <div class="empty-title">{{ t("common.empty") }}</div>
    </div>

    <div v-else class="list">
      <div v-for="entry in filtered" :key="entry.id" class="row">
        <div class="app-icon fallback" style="font-size: 12px">
          <Icon :name="entry.kind === 'service' ? 'settings' : entry.kind === 'task' ? 'updates' : 'startup'" />
        </div>
        <div class="row-main">
          <div class="row-title">{{ entry.name }}</div>
          <div class="row-sub mono">{{ entry.command }}</div>
        </div>
        <div class="row-meta">
          <span class="badge outline">{{ t(`startup.kind.${entry.kind}`) }}</span>
          <span class="badge" :class="entry.enabled ? 'success' : ''">
            {{ entry.enabled ? t("startup.enabled") : t("startup.disabled") }}
          </span>
        </div>
        <div class="row-actions">
          <button
            v-if="entry.kind === 'folder'"
            class="btn ghost icon"
            :title="t('common.openFolder')"
            @click="api.openStartupFolder(entry.command)"
          >
            <Icon name="folder" />
          </button>
          <ToggleSwitch
            v-if="entry.canToggle"
            :model-value="entry.enabled"
            :disabled="busy.has(entry.id)"
            :label="entry.name"
            @update:model-value="toggle(entry)"
          />
        </div>
      </div>
    </div>
  </div>
</template>
