<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import type { FeatureEntry } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import Icon from "../components/Icon.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";

const props = defineProps<{ elevated: boolean }>();
const emit = defineEmits<{ notify: [text: string, error?: boolean]; elevate: [] }>();

const features = ref<FeatureEntry[]>([]);
const loading = ref(true);
const error = ref("");
const search = ref("");
const filter = ref<"all" | "enabled" | "disabled">("all");
const busy = ref<Set<string>>(new Set());

onMounted(load);

async function load(force = false) {
  loading.value = true;
  error.value = "";
  try {
    features.value = await api.listFeatures(force);
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  return features.value.filter((feature) => {
    if (filter.value === "enabled" && !feature.enabled) return false;
    if (filter.value === "disabled" && feature.enabled) return false;
    if (!query) return true;
    return [feature.displayName, feature.name, feature.description]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(query);
  });
});

const enabledCount = computed(() => features.value.filter((feature) => feature.enabled).length);

async function toggle(feature: FeatureEntry) {
  const next = !feature.enabled;
  if (!next && !window.confirm(`${feature.displayName} — ${t("features.disable")}?`)) return;
  busy.value = new Set(busy.value).add(feature.name);
  try {
    const restart = await api.setFeature(feature.name, next);
    feature.enabled = next;
    feature.state = next ? "Enabled" : "Disabled";
    if (restart.trim()) {
      emit("notify", `${t("features.restart")}: ${restart.trim()}`);
    }
  } catch (cause) {
    emit("notify", `${t("features.toggleError")}: ${friendlyError(cause)}`, true);
  } finally {
    const set = new Set(busy.value);
    set.delete(feature.name);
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
        <button class="chip" :class="{ active: filter === 'all' }" @click="filter = 'all'">
          {{ t("common.all") }} <span class="muted">{{ features.length }}</span>
        </button>
        <button class="chip" :class="{ active: filter === 'enabled' }" @click="filter = 'enabled'">
          {{ t("features.enabled") }} <span class="muted">{{ enabledCount }}</span>
        </button>
        <button class="chip" :class="{ active: filter === 'disabled' }" @click="filter = 'disabled'">
          {{ t("features.disabled") }} <span class="muted">{{ features.length - enabledCount }}</span>
        </button>
      </div>
      <div class="grow" />
      <button class="btn" :disabled="loading" @click="load(true)">
        <Icon name="refresh" /> {{ t("common.refresh") }}
      </button>
    </div>

    <div v-if="!props.elevated" class="banner" style="margin-bottom: 12px">
      <Icon name="lock" />
      <span class="grow">{{ t("common.requiresAdmin") }}</span>
      <button class="btn ghost" style="color: inherit; height: 24px" @click="emit('elevate')">
        {{ t("common.elevate") }}
      </button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span>{{ error }}</span>
    </div>

    <div v-if="loading" class="list">
      <div v-for="index in 7" :key="index" class="skeleton" />
    </div>

    <div v-else-if="!filtered.length" class="empty">
      <div class="empty-icon"><Icon name="puzzle" /></div>
      <div class="empty-title">{{ t("common.empty") }}</div>
    </div>

    <div v-else class="list">
      <div v-for="feature in filtered" :key="feature.name" class="row">
        <div class="app-icon fallback" style="font-size: 12px">
          <Icon name="puzzle" />
        </div>
        <div class="row-main">
          <div class="row-title">{{ feature.displayName }}</div>
          <div class="row-sub">
            {{ feature.description || feature.name }}
          </div>
        </div>
        <div class="row-meta">
          <span class="badge mono outline">{{ feature.name }}</span>
          <span class="badge" :class="feature.enabled ? 'success' : ''">
            {{ feature.enabled ? t("features.enabled") : t("features.disabled") }}
          </span>
        </div>
        <div class="row-actions">
          <ToggleSwitch
            :model-value="feature.enabled"
            :disabled="busy.has(feature.name)"
            :label="feature.displayName"
            @update:model-value="toggle(feature)"
          />
        </div>
      </div>
    </div>
  </div>
</template>
