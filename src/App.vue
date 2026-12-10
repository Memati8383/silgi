<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { AppEntry, AppInfo, Settings } from "./api";
import { api, friendlyError } from "./api";
import { setLocale, t } from "./i18n";
import Icon from "./components/Icon.vue";
import BrandMark from "./components/BrandMark.vue";
import AppsView from "./views/AppsView.vue";
import LeftoversView from "./views/LeftoversView.vue";
import MonitorView from "./views/MonitorView.vue";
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
  | "monitor"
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
  createRestorePoint: true,
  scanLeftovers: true,
  quietByDefault: true,
  includeStore: true,
  includePortable: true,
  includeHidden: false,
  quarantineDays: 30,
  autoPruneQuarantine: true,
});
const appInfo = ref<AppInfo | null>(null);
const elevated = ref(false);
const quarantineCount = ref(0);
const leftoversAppId = ref<string | undefined>();
const toast = ref("");
const toastError = ref(false);
const sidebarCollapsed = ref(localStorage.getItem("silgi.sidebarCollapsed") === "true");
let toastTimer: number | undefined;

function toggleSidebar() {
  sidebarCollapsed.value = !sidebarCollapsed.value;
  localStorage.setItem("silgi.sidebarCollapsed", String(sidebarCollapsed.value));
}
let mediaQuery: MediaQueryList | null = null;

const navGroups = [
  {
    key: "nav.group.library",
    items: [
      { id: "apps", icon: "apps", key: "nav.apps" },
      { id: "leftovers", icon: "eraser", key: "nav.leftovers" },
      { id: "monitor", icon: "updates", key: "nav.monitor" },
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
  monitor: { title: "monitor.title", subtitle: "monitor.subtitle" },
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
  window.addEventListener("keydown", onKeydown);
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
  window.removeEventListener("keydown", onKeydown);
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
const checkingUpdate = ref(false);

/// The version badge doubles as the update check: click it to ask GitHub
/// Releases whether a newer build exists.
async function checkUpdate() {
  if (checkingUpdate.value) return;
  checkingUpdate.value = true;
  try {
    const latest = await api.checkForUpdate();
    if (latest) notify(t("update.available", { version: latest }), false);
    else notify(t("update.current"), false);
  } catch (cause) {
    notify(t("update.failed") + ": " + friendlyError(cause), true);
  } finally {
    checkingUpdate.value = false;
  }
}

/// Global shortcuts: Ctrl/Cmd+K focuses search, Delete opens the uninstall
/// dialog for the first match when search is active. Shortcuts are ignored
/// while a text field has focus so typing is never hijacked.
function onKeydown(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null;
  const typing =
    !!target &&
    (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable);

  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
    event.preventDefault();
    if (view.value !== "apps") view.value = "apps";
    window.setTimeout(() => {
      const input = document.querySelector<HTMLInputElement>('.search-box input');
      input?.focus();
      input?.select();
    }, 60);
    return;
  }
  if (event.key === "Escape") {
    // Views render their own dialogs; closing search focus is the shell's job.
    (document.activeElement as HTMLElement | null)?.blur?.();
    return;
  }
  if (typing) return;
  // Browsers report the key as "F5", never lowercase "f5".
  if ((event.key.toLowerCase() === "f5" && !event.shiftKey) || (event.key.toLowerCase() === "r" && event.ctrlKey)) {
    if (view.value === "apps") {
      event.preventDefault();
      refreshApps(true);
    }
  }
}
</script>

<template>
  <div class="app-shell" :class="{ 'sidebar-collapsed': sidebarCollapsed }">
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-mark"><BrandMark /></div>
        <div class="brand-text">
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
          :title="sidebarCollapsed ? t(item.key) : undefined"
          @click="view = item.id as ViewId"
        >
          <span class="nav-icon"><Icon :name="item.icon" /></span>
          <span class="nav-text">{{ t(item.key) }}</span>
          <span v-if="item.id === 'apps'" class="nav-count">{{ apps.length }}</span>
          <span v-else-if="item.id === 'quarantine' && quarantineCount" class="nav-count">
            {{ quarantineCount }}
          </span>
        </button>
      </nav>

      <div class="sidebar-footer">
        <button
          class="nav-item"
          :class="{ active: view === 'settings' }"
          :title="sidebarCollapsed ? t('nav.settings') : undefined"
          @click="view = 'settings'"
        >
          <span class="nav-icon"><Icon name="settings" /></span>
          <span class="nav-text">{{ t("nav.settings") }}</span>
        </button>
        <button
          class="admin-pill"
          style="border: 0; text-align: left"
          :title="sidebarCollapsed ? (elevated ? t('common.elevated') : t('common.notElevated')) : undefined"
          @click="!elevated && elevate()"
        >
          <span class="admin-dot" :class="{ off: !elevated }" />
          <span class="grow">{{ elevated ? t("common.elevated") : t("common.notElevated") }}</span>
          <Icon v-if="!elevated" name="arrow" :size="14" />
        </button>
      </div>
    </aside>

    <main class="main">
      <header class="topbar">
        <div class="page-heading-row">
          <button
            class="btn ghost icon"
            :title="t('nav.toggleSidebar')"
            @click="toggleSidebar"
          >
            <Icon name="sidebar" />
          </button>
          <div class="page-heading">
            <h1 class="page-title">{{ t(current.title) }}</h1>
            <p class="page-subtitle">{{ t(current.subtitle) }}</p>
          </div>
        </div>
        <div class="topbar-actions">
          <span v-if="showSearch && search" class="badge outline">{{ search }}</span>
          <button
            v-if="appInfo"
            class="badge outline mono"
            style="cursor: pointer"
            :disabled="checkingUpdate"
            :title="t('update.check')"
            @click="checkUpdate"
          >
            v{{ appInfo?.version }}
          </button>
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
            <MonitorView
              v-else-if="view === 'monitor'"
              @notify="notify"
              @open-quarantine="view = 'quarantine'"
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
      <div
        v-if="toast"
        class="toast"
        :class="{ error: toastError }"
        :role="toastError ? 'alert' : 'status'"
        :aria-live="toastError ? 'assertive' : 'polite'"
      >
        <Icon :name="toastError ? 'warning' : 'check'" :size="14" />
        <span>{{ toast }}</span>
      </div>
    </Transition>
  </div>
</template>
