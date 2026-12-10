<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import type { AppEntry, JunkItem } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import { confidenceLabel, evidenceReason, formatBytes, kindLabel, sourceLabel } from "../format";
import Icon from "../components/Icon.vue";

const props = defineProps<{ apps: AppEntry[]; elevated: boolean; initialAppId?: string }>();
const emit = defineEmits<{ notify: [text: string, error?: boolean]; elevate: [] }>();

const selectedAppId = ref(props.initialAppId || props.apps[0]?.id || "");
const items = ref<JunkItem[]>([]);
const scanning = ref(false);
const moving = ref(false);
const purging = ref(false);
const error = ref("");
const scanned = ref(false);
const selected = ref<Set<string>>(new Set());

watch(
  () => props.initialAppId,
  (value) => {
    if (value) {
      selectedAppId.value = value;
      scan();
    }
  },
);

watch(
  () => props.apps,
  () => {
    if (!selectedAppId.value || !props.apps.some((app) => app.id === selectedAppId.value)) {
      selectedAppId.value = props.apps[0]?.id || "";
    }
  },
);

const currentApp = computed(() => props.apps.find((app) => app.id === selectedAppId.value));
const selectedItems = computed(() => items.value.filter((item) => selected.value.has(item.id)));
const highCount = computed(() => items.value.filter((item) => item.confidence === "high").length);

async function scan() {
  if (!selectedAppId.value) return;
  scanning.value = true;
  error.value = "";
  scanned.value = true;
  items.value = [];
  selected.value = new Set();
  try {
    const result = await api.scanLeftovers(selectedAppId.value);
    items.value = result;
    selected.value = new Set(
      result.filter((item) => item.selected && !item.protected).map((item) => item.id),
    );
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    scanning.value = false;
  }
}

onMounted(() => {
  if (props.initialAppId) scan();
});

function toggle(id: string) {
  const next = new Set(selected.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  selected.value = next;
}

function toggleAll() {
  if (selected.value.size === selectableCount.value) {
    selected.value = new Set();
  } else {
    selected.value = new Set(items.value.filter((item) => !item.protected).map((item) => item.id));
  }
}

const selectableCount = computed(() => items.value.filter((item) => !item.protected).length);

async function quarantine() {
  if (!currentApp.value || !selectedItems.value.length) return;
  moving.value = true;
  error.value = "";
  try {
    const session = await api.quarantineLeftovers(currentApp.value.id, selectedItems.value);
    const movedIds = new Set(selectedItems.value.map((item) => item.id));
    items.value = items.value.filter((item) => !movedIds.has(item.id));
    selected.value = new Set();
    emit("notify", t("leftovers.quarantined", { count: session.itemCount }));
  } catch (cause) {
    error.value = friendlyError(cause);
    emit("notify", friendlyError(cause), true);
  } finally {
    moving.value = false;
  }
}

async function purge() {
  if (!currentApp.value || !selectedItems.value.length) return;
  if (!window.confirm(t("leftovers.purgeConfirm", { count: selectedItems.value.length }))) return;
  purging.value = true;
  error.value = "";
  try {
    const result = await api.purgeLeftovers(currentApp.value.id, selectedItems.value);
    await scan();
    emit("notify", t("leftovers.purged", { count: result.removed }));
    if (result.failed.length) {
      error.value = result.failed.join("; ");
    }
  } catch (cause) {
    error.value = friendlyError(cause);
    emit("notify", friendlyError(cause), true);
  } finally {
    purging.value = false;
  }
}
</script>

<template>
  <div>
    <div class="toolbar">
      <select v-model="selectedAppId" class="select" style="min-width: 260px; max-width: 380px">
        <option v-if="!apps.length" value="">{{ t("leftovers.selectApp") }}</option>
        <option v-for="app in apps" :key="app.id" :value="app.id">
          {{ app.name }} — {{ sourceLabel(app.source) }}
        </option>
      </select>
      <button class="btn primary" :disabled="!selectedAppId || scanning" @click="scan">
        <Icon name="eraser" /> {{ scanning ? t("leftovers.scanning") : t("leftovers.scan") }}
      </button>
      <div class="grow" />
      <template v-if="items.length">
        <span class="badge success">{{ highCount }} {{ t("leftovers.confidence.high").toLowerCase() }}</span>
        <span class="badge">{{ items.length }} {{ t("common.items") }}</span>
      </template>
    </div>

    <div v-if="!elevated" class="banner" style="margin-bottom: 12px">
      <Icon name="lock" />
      <span class="grow">{{ t("settings.elevationText") }}</span>
      <button class="btn ghost" style="color: inherit; height: 24px" @click="emit('elevate')">
        {{ t("common.elevate") }}
      </button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span>{{ error }}</span>
    </div>

    <div v-if="scanning" class="list">
      <div v-for="index in 5" :key="index" class="skeleton" />
    </div>

    <div v-else-if="items.length" class="section">
      <div class="flex mb-8">
        <button class="btn ghost" @click="toggleAll">
          {{ selected.size === selectableCount ? t("common.deselectAll") : t("common.selectAll") }}
        </button>
        <span class="hint">{{ selected.size }} {{ t("common.selected") }}</span>
        <div class="grow" />
        <button class="btn primary" :disabled="moving || purging || !selected.size" @click="quarantine">
          <Icon name="shield" /> {{ moving ? t("common.loading") : t("leftovers.quarantine") }}
        </button>
        <button class="btn danger" :disabled="moving || purging || !selected.size" @click="purge">
          <Icon name="eraser" /> {{ purging ? t("common.loading") : t("leftovers.purge") }}
        </button>
      </div>

      <div class="list">
        <label
          v-for="item in items"
          :key="item.id"
          class="leftover"
          :style="{ opacity: item.protected ? 0.6 : 1 }"
        >
          <input
            type="checkbox"
            class="check-input"
            style="margin-top: 3px; accent-color: var(--accent)"
            :checked="selected.has(item.id)"
            :disabled="item.protected"
            @change="toggle(item.id)"
          />
          <div class="grow">
            <div class="leftover-head">
              <strong>{{ item.displayName }}</strong>
              <span class="badge outline">{{ kindLabel(item.kind) }}</span>
              <span
                class="badge"
                :class="item.confidence === 'high' ? 'success' : item.confidence === 'medium' ? 'warning' : 'outline'"
              >
                {{ confidenceLabel(item.confidence) }}
              </span>
              <span v-if="item.sizeBytes" class="badge">{{ formatBytes(item.sizeBytes) }}</span>
              <span v-if="item.protected" class="badge danger">{{ t("leftovers.protected") }}</span>
            </div>
            <div class="leftover-path">{{ item.path }}</div>
            <div class="hint" style="margin-top: 2px">
              {{ evidenceReason(item.evidence) }}
            </div>
          </div>
          <button
            v-if="item.kind === 'dir' || item.kind === 'file'"
            class="btn ghost icon"
            :title="t('common.openFolder')"
            @click.prevent="api.openInExplorer(item.path)"
          >
            <Icon name="folder" />
          </button>
        </label>
      </div>
    </div>

    <div v-else-if="scanned && !scanning" class="empty">
      <div class="empty-icon"><Icon name="check" /></div>
      <div class="empty-title">{{ t("leftovers.nothing") }}</div>
      <div class="empty-text">{{ currentApp?.installLocation || "" }}</div>
    </div>

    <div v-else class="empty">
      <div class="empty-icon"><Icon name="eraser" /></div>
      <div class="empty-title">{{ t("leftovers.selectApp") }}</div>
      <div class="empty-text">{{ t("leftovers.subtitle") }}</div>
    </div>
  </div>
</template>
