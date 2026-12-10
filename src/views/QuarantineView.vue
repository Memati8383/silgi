<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import type { QuarantineSession } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import { formatBytes, formatDate, kindLabel } from "../format";
import Icon from "../components/Icon.vue";
import ListState from "../components/ListState.vue";

const props = defineProps<{ quarantineDays: number }>();
const emit = defineEmits<{ notify: [text: string, error?: boolean] }>();

const sessions = ref<QuarantineSession[]>([]);
const loading = ref(true);
const error = ref("");
const search = ref("");
const busy = ref<string | null>(null);
const expanded = ref<Set<string>>(new Set());
const warnings = ref<string[]>([]);

onMounted(load);

async function load() {
  loading.value = true;
  error.value = "";
  try {
    sessions.value = await api.listQuarantine();
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  if (!query) return sessions.value;
  return sessions.value.filter((session) =>
    [session.appName, session.id, ...session.items.map((item) => item.originalPath)]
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

async function restore(session: QuarantineSession) {
  busy.value = session.id;
  try {
    const result = await api.restoreQuarantine(session.id);
    if (result.length) {
      warnings.value = result;
    } else {
      emit("notify", t("quarantine.restored"));
    }
    await load();
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  } finally {
    busy.value = null;
  }
}

async function remove(session: QuarantineSession) {
  if (!window.confirm(t("quarantine.confirmDelete"))) return;
  busy.value = session.id;
  try {
    await api.deleteQuarantine(session.id);
    sessions.value = sessions.value.filter((item) => item.id !== session.id);
    emit("notify", t("quarantine.delete"));
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  } finally {
    busy.value = null;
  }
}

async function prune() {
  try {
    const count = await api.pruneQuarantine(props.quarantineDays);
    emit("notify", t("quarantine.pruned", { count }));
    await load();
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
      <span class="badge">{{ sessions.length }}</span>
      <button class="btn" @click="prune"><Icon name="eraser" /> {{ t("quarantine.prune") }}</button>
      <button class="btn" :disabled="loading" @click="load"><Icon name="refresh" /> {{ t("common.refresh") }}</button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span>{{ error }}</span>
    </div>

    <ListState
      :loading="loading"
      :count="filtered.length"
      empty-icon="shield"
      :empty-title="t('quarantine.empty')"
      :skeletons="4"
      :skeleton-height="74"
    >
      <template #empty>
        <div class="empty-text">{{ t("quarantine.subtitle") }}</div>
      </template>
      <div class="list">
      <div v-for="session in filtered" :key="session.id" class="card" style="padding: 0">
        <div class="row interactive" style="box-shadow: none; background: transparent" @click="toggle(session.id)">
          <div class="app-icon fallback" style="font-size: 12px"><Icon name="shield" /></div>
          <div class="row-main">
            <div class="row-title">
              {{ session.appName }}
              <span v-if="session.restored" class="badge success" style="margin-left: 6px">
                {{ t("quarantine.restored") }}
              </span>
              <span
                v-if="session.errors?.length"
                class="badge warning"
                style="margin-left: 6px"
                :title="session.errors.join('\n')"
              >
                {{ t("quarantine.partial", { count: session.errors.length }) }}
              </span>
            </div>
            <div class="row-sub">
              {{ formatDate(session.createdAt) }} · {{ t("quarantine.items", { count: session.itemCount }) }} ·
              {{ formatBytes(session.sizeBytes) }}
            </div>
          </div>
          <div class="row-meta">
            <span class="badge outline mono">{{ session.id }}</span>
          </div>
          <div class="row-actions">
            <button class="btn ghost icon" @click.stop="remove(session)" :disabled="busy === session.id">
              <Icon name="trash" />
            </button>
            <button class="btn" @click.stop="restore(session)" :disabled="busy === session.id">
              {{ t("quarantine.restore") }}
            </button>
          </div>
        </div>

        <div v-if="expanded.has(session.id)" style="border-top: 1px solid var(--border); padding: 10px 14px">
          <div class="list">
            <div v-for="(item, index) in session.items" :key="index" class="leftover">
              <Icon :name="item.kind === 'dir' ? 'folder' : 'eraser'" :size="14" />
              <div class="grow">
                <div class="leftover-head">
                  <strong>{{ item.displayName }}</strong>
                  <span class="badge outline">{{ kindLabel(item.kind) }}</span>
                  <span v-if="item.sizeBytes" class="badge">{{ formatBytes(item.sizeBytes) }}</span>
                </div>
                <div class="leftover-path">{{ item.originalPath }}</div>
                <div v-if="item.storedPath" class="hint mono">→ {{ item.storedPath }}</div>
              </div>
            </div>
          </div>
        </div>
      </div>
      </div>
    </ListState>

    <Teleport to="body">
      <div v-if="warnings.length" class="overlay" @mousedown.self="warnings = []">
        <div class="dialog">
          <div class="dialog-head">
            <div class="grow">
              <h2 class="dialog-title">{{ t("quarantine.restoreWarnings") }}</h2>
              <p class="dialog-sub">{{ t("quarantine.subtitle") }}</p>
            </div>
            <button class="btn ghost icon" @click="warnings = []"><Icon name="x" /></button>
          </div>
          <div class="dialog-body">
            <div class="list">
              <div v-for="warning in warnings" :key="warning" class="banner">
                <Icon name="warning" />
                <span>{{ warning }}</span>
              </div>
            </div>
          </div>
          <div class="dialog-foot">
            <button class="btn primary" @click="warnings = []">{{ t("common.close") }}</button>
          </div>
        </div>
      </div>
    </Teleport>
  </div>
</template>
