<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { AppEntry, AppInfo, Settings } from "./api";
import { api, friendlyError } from "./api";
import { setLocale, t } from "./i18n";
import Icon from "./components/Icon.vue";
import BrandMark from "./components/BrandMark.vue";
import AppsView from "./views/AppsView.vue";
import LeftoversView from "./views/LeftoversView.vue";
import StartupView from "./views/StartupView.vue";
import FeaturesView from "./views/FeaturesView.vue";
import UpdatesView from "./views/UpdatesView.vue";
import ExtensionsView from "./views/ExtensionsView.vue";
import PackagesView from "./views/PackagesView.vue";
import QuarantineView from "./views/QuarantineView.vue";
import HistoryView from "./views/HistoryView.vue";
import SettingsView from "./views/SettingsView.vue";

type ViewId =
  | "apps"
  | "leftovers"
  | "startup"
  | "features"
  | "updates"
  | "extensions"
  | "packages"
  | "quarantine"
  | "history"
  | "settings";

const view = ref<ViewId>("apps");
const apps = ref<AppEntry[]>([]);
const appsLoading = ref(true);
const appsError = ref("");
const search = ref("");
const settings = ref<Settings>({
  language: "tr",
  theme: "system",
  confirmUninstall: true,
  createRestorePoint: true,
  scanLeftovers: true,
  quietByDefault: true,
  includeStore: true,
  includePortable: true,
  includeHidden: false,
  quarantineDays: 30,
});
const appInfo = ref<AppInfo | null>(null);
const elevated = ref(false);
const quarantineCount = ref(0);
const leftoversAppId = ref<string | undefined>();
const toast = ref("");
const toastError = ref(false);
let toastTimer: number | undefined;
let mediaQuery: MediaQueryList | null = null;

const navGroups = [
  {
    key: "nav.group.library",
    items: [
      { id: "apps", icon: "apps", key: "nav.apps" },
      { id: "leftovers", icon: "eraser", key: "nav.leftovers" },
      { id: "startup", icon: "startup", key: "nav.startup" },
    ],
  },
  {
    key: "nav.group.system",
    items: [
      { id: "features", icon: "puzzle", key: "nav.features" },
      { id: "updates", icon: "updates", key: "nav.updates" },
      { id: "extensions", icon: "extensions", key: "nav.extensions" },
      { id: "packages", icon: "packages", key: "nav.packages" },
    ],
  },
  {
    key: "nav.group.safety",
    items: [
      { id: "quarantine", icon: "quarantine", key: "nav.quarantine" },
      { id: "history", icon: "history", key: "nav.history" },
    ],
  },
] as const;

const titles: Record<ViewId, { title: string; subtitle: string }> = {
  apps: { title: "apps.title", subtitle: "apps.subtitle" },
  leftovers: { title: "leftovers.title", subtitle: "leftovers.subtitle" },
  startup: { title: "startup.title", subtitle: "startup.subtitle" },
  features: { title: "features.title", subtitle: "features.subtitle" },
  updates: { title: "updates.title", subtitle: "updates.subtitle" },
  extensions: { title: "extensions.title", subtitle: "extensions.subtitle" },
  packages: { title: "packages.title", subtitle: "packages.subtitle" },
  quarantine: { title: "quarantine.title", subtitle: "quarantine.subtitle" },
  history: { title: "history.title", subtitle: "history.subtitle" },
  settings: { title: "settings.title", subtitle: "settings.subtitle" },
};

const current = computed(() => titles[view.value]);

onMounted(async () => {
  applyTheme();
  mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
  mediaQuery.addEventListener("change", applyTheme);
  try {
    const [loadedSettings, info, isAdmin] = await Promise.all([
      api.getSettings(),
      api.appInfo(),
      api.isElevated(),
    ]);
    settings.value = loadedSettings;
    appInfo.value = info;
    elevated.value = isAdmin;
    setLocale(loadedSettings.language === "en" ? "en" : "tr");
    applyTheme();
  } catch (cause) {
    notify(friendlyError(cause), true);
  }
  await Promise.all([refreshApps(), refreshQuarantineCount()]);
});

onBeforeUnmount(() => {
  mediaQuery?.removeEventListener("change", applyTheme);
  if (toastTimer) window.clearTimeout(toastTimer);
});

function applyTheme() {
  const mode = settings.value.theme;
  const dark =
    mode === "dark" ||
    (mode === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

async function refreshApps(force = false) {
  appsLoading.value = true;
  appsError.value = "";
  try {
    apps.value = await api.listApps(force);
  } catch (cause) {
    appsError.value = friendlyError(cause);
  } finally {
    appsLoading.value = false;
  }
}

async function refreshQuarantineCount() {
  try {
    quarantineCount.value = (await api.listQuarantine()).length;
  } catch {
    quarantineCount.value = 0;
  }
}

async function saveSettings(next: Settings) {
  const reloadNeeded =
    next.includeStore !== settings.value.includeStore ||
    next.includePortable !== settings.value.includePortable ||
    next.includeHidden !== settings.value.includeHidden;
  settings.value = next;
  applyTheme();
  setLocale(next.language === "en" ? "en" : "tr");
  try {
    await api.saveSettings(next);
    if (reloadNeeded) await refreshApps(true);
  } catch (cause) {
    notify(`${t("settings.saveError")}: ${friendlyError(cause)}`, true);
  }
}

async function elevate() {
  try {
    await api.relaunchElevated();
  } catch (cause) {
    notify(friendlyError(cause), true);
  }
}

function notify(text: string, error = false) {
  toast.value = text;
  toastError.value = error;
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.value = "";
  }, 3800);
}

async function onUninstallDone() {
  await Promise.all([refreshApps(true), refreshQuarantineCount()]);
}

function openLeftovers(appId: string) {
  leftoversAppId.value = appId;
  view.value = "leftovers";
}

watch(
  () => settings.value.language,
  (value) => setLocale(value === "en" ? "en" : "tr"),
);

const showSearch = computed(() => view.value === "apps");
</script>

<template>
  <div class="app-shell">
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-mark"><BrandMark /></div>
        <div>
          <div class="brand-name">{{ t("app.name") }}</div>
          <div class="brand-tagline">{{ t("app.tagline") }}</div>
        </div>
      </div>

      <nav v-for="group in navGroups" :key="group.key" class="nav-group">
        <div class="nav-label">{{ t(group.key) }}</div>
        <button
          v-for="item in group.items"
          :key="item.id"
          class="nav-item"
          :class="{ active: view === item.id }"
          @click="view = item.id as ViewId"
        >
          <span class="nav-icon"><Icon :name="item.icon" /></span>
          <span>{{ t(item.key) }}</span>
          <span v-if="item.id === 'apps'" class="nav-count">{{ apps.length }}</span>
          <span v-else-if="item.id === 'quarantine' && quarantineCount" class="nav-count">
            {{ quarantineCount }}
          </span>
        </button>
      </nav>

      <div class="sidebar-footer">
        <button class="nav-item" :class="{ active: view === 'settings' }" @click="view = 'settings'">
          <span class="nav-icon"><Icon name="settings" /></span>
          <span>{{ t("nav.settings") }}</span>
        </button>
        <button class="admin-pill" style="border: 0; text-align: left" @click="!elevated && elevate()">
          <span class="admin-dot" :class="{ off: !elevated }" />
          <span class="grow">{{ elevated ? t("common.elevated") : t("common.notElevated") }}</span>
          <Icon v-if="!elevated" name="arrow" :size="14" />
        </button>
      </div>
    </aside>

    <main class="main">
      <header class="topbar">
        <div class="page-heading">
          <h1 class="page-title">{{ t(current.title) }}</h1>
          <p class="page-subtitle">{{ t(current.subtitle) }}</p>
        </div>
        <div class="topbar-actions">
          <span v-if="showSearch && search" class="badge outline">{{ search }}</span>
          <span v-if="appInfo" class="badge outline mono">v{{ appInfo.version }}</span>
          <button class="btn ghost icon" :title="t('nav.settings')" @click="view = 'settings'">
            <Icon name="settings" />
          </button>
        </div>
      </header>

      <div class="content">
        <Transition name="view" mode="out-in">
          <div :key="view">
            <AppsView
              v-if="view === 'apps'"
              v-model:search="search"
              :apps="apps"
              :loading="appsLoading"
              :error="appsError"
              :elevated="elevated"
              :settings="settings"
              @refresh="refreshApps(true)"
              @elevate="elevate"
              @notify="notify"
              @open-leftovers="openLeftovers"
              @open-quarantine="view = 'quarantine'"
              @uninstalled="onUninstallDone"
            />
            <LeftoversView
              v-else-if="view === 'leftovers'"
              :apps="apps"
              :elevated="elevated"
              :initial-app-id="leftoversAppId"
              @notify="notify"
              @elevate="elevate"
            />
            <StartupView v-else-if="view === 'startup'" :elevated="elevated" @notify="notify" />
            <FeaturesView
              v-else-if="view === 'features'"
              :elevated="elevated"
              @notify="notify"
              @elevate="elevate"
            />
            <UpdatesView
              v-else-if="view === 'updates'"
              :elevated="elevated"
              @notify="notify"
              @elevate="elevate"
            />
            <ExtensionsView v-else-if="view === 'extensions'" @notify="notify" />
            <PackagesView v-else-if="view === 'packages'" @notify="notify" />
            <QuarantineView
              v-else-if="view === 'quarantine'"
              :quarantine-days="settings.quarantineDays"
              @notify="notify"
            />
            <HistoryView v-else-if="view === 'history'" @notify="notify" />
            <SettingsView
              v-else-if="view === 'settings'"
              :settings="settings"
              :app-info="appInfo"
              :elevated="elevated"
              @save="saveSettings"
              @notify="notify"
              @elevate="elevate"
            />
          </div>
        </Transition>
      </div>
    </main>

    <Transition name="view">
      <div v-if="toast" class="toast" :class="{ error: toastError }">
        <Icon :name="toastError ? 'warning' : 'check'" :size="14" />
        <span>{{ toast }}</span>
      </div>
    </Transition>
  </div>
</template>
