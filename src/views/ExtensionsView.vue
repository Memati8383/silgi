<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import type { ExtensionEntry } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import Icon from "../components/Icon.vue";
import ListState from "../components/ListState.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";

const emit = defineEmits<{ notify: [text: string, error?: boolean] }>();

const extensions = ref<ExtensionEntry[]>([]);
const loading = ref(true);
const error = ref("");
const search = ref("");
const browserFilter = ref("all");
const busy = ref<Set<string>>(new Set());

onMounted(load);

async function load(force = false) {
  loading.value = true;
  error.value = "";
  try {
    extensions.value = await api.listExtensions(force);
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const browsers = computed(() => {
  return Array.from(new Set(extensions.value.map((extension) => extension.browser))).sort();
});

const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  return extensions.value.filter((extension) => {
    if (browserFilter.value !== "all" && extension.browser !== browserFilter.value) return false;
    if (!query) return true;
    return [extension.name, extension.description, extension.profile, extension.browser]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(query);
  });
});

async function toggle(extension: ExtensionEntry) {
  const next = !extension.enabled;
  busy.value = new Set(busy.value).add(extension.id);
  try {
    await api.setExtension(extension.id, next);
    extension.enabled = next;
  } catch (cause) {
    emit("notify", `${t("extensions.toggleError")}: ${friendlyError(cause)}`, true);
  } finally {
    const set = new Set(busy.value);
    set.delete(extension.id);
    busy.value = set;
  }
}

async function remove(extension: ExtensionEntry) {
  busy.value = new Set(busy.value).add(extension.id);
  try {
    await api.removeExtension(extension.id);
    extensions.value = extensions.value.filter((item) => item.id !== extension.id);
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  } finally {
    const set = new Set(busy.value);
    set.delete(extension.id);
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
        <button class="chip" :class="{ active: browserFilter === 'all' }" @click="browserFilter = 'all'">
          {{ t("common.all") }}
        </button>
        <button
          v-for="browser in browsers"
          :key="browser"
          class="chip"
          :class="{ active: browserFilter === browser }"
          @click="browserFilter = browser"
        >
          {{ browser }}
        </button>
      </div>
      <div class="grow" />
      <button class="btn" :disabled="loading" @click="load(true)">
        <Icon name="refresh" /> {{ t("common.refresh") }}
      </button>
    </div>

    <div class="banner info" style="margin-bottom: 12px">
      <Icon name="info" />
      <span>{{ t("extensions.closeBrowser") }}</span>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span>{{ error }}</span>
    </div>

    <ListState
      :loading="loading"
      :count="filtered.length"
      empty-icon="extensions"
      :empty-title="t('common.empty')"
      :skeletons="6"
    >
      <template #empty>
        <div class="empty-text">{{ t("extensions.subtitle") }}</div>
      </template>
      <div class="list">
      <div v-for="extension in filtered" :key="extension.id" class="row">
        <div class="app-icon fallback" style="font-size: 12px">
          <Icon name="extensions" />
        </div>
        <div class="row-main">
          <div class="row-title">{{ extension.name }}</div>
          <div class="row-sub">
            {{ extension.description || extension.path }}
          </div>
        </div>
        <div class="row-meta">
          <span class="badge accent">{{ extension.browser }}</span>
          <span class="badge outline">{{ extension.profile }}</span>
          <div class="meta-col">{{ extension.version || "" }}</div>
        </div>
        <div class="row-actions">
          <button class="btn ghost icon" :title="t('common.openFolder')" @click="api.openInExplorer(extension.path)">
            <Icon name="folder" />
          </button>
          <button
            class="btn ghost icon danger"
            :title="t('common.remove')"
            :disabled="busy.has(extension.id)"
            @click="remove(extension)"
          >
            <Icon name="trash" />
          </button>
          <ToggleSwitch
            :model-value="extension.enabled"
            :disabled="busy.has(extension.id)"
            :label="extension.name"
            @update:model-value="toggle(extension)"
          />
        </div>
      </div>
      </div>
    </ListState>
  </div>
</template>
