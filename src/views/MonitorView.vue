<script setup lang="ts">
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { api, friendlyError, type JunkItem, type MonitorSession } from "../api";
import { t } from "../i18n";
import { formatDateShort, kindLabel } from "../format";
import Icon from "../components/Icon.vue";
import ListState from "../components/ListState.vue";

const emit = defineEmits<{
  notify: [text: string, error?: boolean];
  "open-quarantine": [];
}>();

const sessions = ref<MonitorSession[]>([]);
const loading = ref(true);
const running = ref(false);
const progressMessage = ref("");
const selected = ref<MonitorSession | null>(null);
const leftovers = ref<JunkItem[]>([]);
const leftoversLoading = ref(false);
const error = ref("");

onMounted(refresh);

async function refresh() {
  loading.value = true;
  error.value = "";
  try {
    sessions.value = await api.listMonitorSessions();
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

async function pickAndRun() {
  try {
    // The dialog plugin is initialized in Rust; invoke its command directly so
    // no extra npm dependency is needed.
    const picked = await invoke<string | null>("plugin:dialog|open", {
      multiple: false,
      directory: false,
      filters: [
        {
          name: t("monitor.fileFilter"),
          extensions: ["exe", "msi", "bat", "cmd", "ps1"],
        },
      ],
    });
    if (!picked) return;
    const installer = Array.isArray(picked) ? picked[0] : picked;
    running.value = true;
    progressMessage.value = t("monitor.running");
    const session = await api.monitorInstall(installer);
    emit(
      "notify",
      t("monitor.finished", { count: session.items.length }),
      false,
    );
    sessions.value = await api.listMonitorSessions();
    selected.value = session;
    await loadLeftovers(session);
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  } finally {
    running.value = false;
    progressMessage.value = "";
  }
}

async function select(session: MonitorSession) {
  selected.value = session;
  await loadLeftovers(session);
}

async function loadLeftovers(session: MonitorSession) {
  leftoversLoading.value = true;
  try {
    leftovers.value = await api.monitorLeftovers(session.id);
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
    leftovers.value = [];
  } finally {
    leftoversLoading.value = false;
  }
}

async function remove(session: MonitorSession) {
  try {
    await api.deleteMonitorSession(session.id);
    if (selected.value?.id === session.id) {
      selected.value = null;
      leftovers.value = [];
    }
    sessions.value = await api.listMonitorSessions();
    emit("notify", t("monitor.deleted"), false);
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  }
}

async function quarantineAll() {
  if (!selected.value || !leftovers.value.length) return;
  try {
    await api.quarantineLeftovers(selected.value.id, leftovers.value);
    emit("notify", t("leftovers.quarantined", { count: leftovers.value.length }), false);
    emit("open-quarantine");
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  }
}

function openPath(path: string) {
  if (/^[a-z]:\\/i.test(path)) api.openInExplorer(path);
}
</script>

<template>
  <div>
    <div class="banner" style="margin-bottom: 12px">
      <Icon name="info" />
      <span class="grow">{{ t("monitor.intro") }}</span>
      <button class="btn primary" style="height: 26px" :disabled="running" @click="pickAndRun">
        <Icon name="refresh" :size="13" />
        {{ running ? t("monitor.running") : t("monitor.start") }}
      </button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span class="grow">{{ error }}</span>
      <button class="btn ghost" style="color: inherit; height: 24px" @click="refresh">
        {{ t("common.retry") }}
      </button>
    </div>

    <div class="flex" style="gap: 14px; align-items: flex-start">
      <div class="grow" style="min-width: 0">
        <ListState
          :loading="loading"
          :count="sessions.length"
          empty-icon="search"
          :empty-title="t('monitor.empty')"
          :skeletons="4"
        >
          <template #empty>
            <div class="empty-text">{{ t("monitor.intro") }}</div>
          </template>
          <div class="list">
          <div
            v-for="session in sessions"
            :key="session.id"
            class="row interactive"
            :class="{ selected: selected?.id === session.id }"
            @click="select(session)"
          >
            <div class="app-icon fallback"><Icon name="updates" /></div>
            <div class="row-main">
              <div class="row-title">{{ session.installer.split("\\").pop() }}</div>
              <div class="row-sub">
                {{ formatDateShort(session.createdAt) }} ·
                {{ t("monitor.itemCount", { count: session.items.length }) }}
              </div>
            </div>
            <div class="row-actions" @click.stop>
              <span class="badge" :class="session.items.length ? 'warning' : 'success'">
                {{ session.items.length }}
              </span>
              <button class="btn ghost icon" :title="t('common.delete')" @click="remove(session)">
                <Icon name="x" />
              </button>
            </div>
          </div>
          </div>
        </ListState>
      </div>

      <div v-if="selected" style="width: 380px; flex: 0 0 auto">
        <div class="section">
          <div class="flex mb-8">
            <div class="section-title" style="margin: 0">
              {{ t("monitor.results") }} · {{ leftovers.length }}
            </div>
            <div class="grow" />
            <button
              class="btn"
              style="height: 24px"
              :disabled="!leftovers.length || leftoversLoading"
              @click="quarantineAll"
            >
              <Icon name="shield" :size="12" /> {{ t("leftovers.quarantineSelected") }}
            </button>
          </div>

          <ListState
            :loading="leftoversLoading"
            :count="leftovers.length"
            :empty-title="t('monitor.noChanges')"
            :skeletons="2"
          >
            <div class="list" style="max-height: 480px; overflow: auto">
            <div
              v-for="item in leftovers"
              :key="item.id"
              class="leftover"
              @click="openPath(item.path)"
            >
              <Icon :name="item.kind === 'dir' ? 'folder' : 'eraser'" :size="15" />
              <div class="grow">
                <div class="leftover-head">
                  <strong>{{ item.displayName }}</strong>
                  <span class="badge outline">{{ kindLabel(item.kind) }}</span>
                </div>
                <div class="leftover-path">{{ item.path }}</div>
              </div>
            </div>
            </div>
          </ListState>
        </div>
      </div>
    </div>
  </div>
</template>
