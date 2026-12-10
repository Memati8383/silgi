<script setup lang="ts">
import { reactive, watch } from "vue";
import type { AppInfo, Settings } from "../api";
import { api } from "../api";
import { t, setLocale } from "../i18n";
import Icon from "../components/Icon.vue";
import ToggleSwitch from "../components/ToggleSwitch.vue";

const props = defineProps<{ settings: Settings; appInfo: AppInfo | null; elevated: boolean }>();
const emit = defineEmits<{
  save: [next: Settings];
  notify: [text: string, error?: boolean];
  elevate: [];
}>();

const form = reactive<Settings>({ ...props.settings });

watch(
  () => props.settings,
  (next) => {
    Object.assign(form, next);
  },
  { deep: true },
);

function set<K extends keyof Settings>(key: K, value: Settings[K]) {
  form[key] = value;
  if (key === "language") setLocale(value as "tr" | "en");
  emit("save", { ...form });
}

async function prune() {
  try {
    const count = await api.pruneQuarantine(form.quarantineDays);
    emit("notify", t("quarantine.pruned", { count }));
  } catch (cause) {
    emit("notify", String(cause), true);
  }
}
</script>

<template>
  <div class="settings-grid">
    <div class="card">
      <div class="section-title">{{ t("settings.language") }} · {{ t("settings.theme") }}</div>
      <div class="field">
        <div>
          <div class="toggle-title">{{ t("settings.language") }}</div>
          <div class="toggle-desc">Türkçe / English</div>
        </div>
        <div class="segmented">
          <button :class="{ active: form.language === 'tr' }" @click="set('language', 'tr')">Türkçe</button>
          <button :class="{ active: form.language === 'en' }" @click="set('language', 'en')">English</button>
        </div>
      </div>
      <div class="field">
        <div>
          <div class="toggle-title">{{ t("settings.theme") }}</div>
          <div class="toggle-desc">{{ t("settings.subtitle") }}</div>
        </div>
        <div class="segmented">
          <button :class="{ active: form.theme === 'system' }" @click="set('theme', 'system')">
            {{ t("settings.theme.system") }}
          </button>
          <button :class="{ active: form.theme === 'light' }" @click="set('theme', 'light')">
            {{ t("settings.theme.light") }}
          </button>
          <button :class="{ active: form.theme === 'dark' }" @click="set('theme', 'dark')">
            {{ t("settings.theme.dark") }}
          </button>
        </div>
      </div>
    </div>

    <div class="card">
      <div class="section-title">{{ t("settings.behavior") }}</div>
      <div class="toggle-row">
        <div class="toggle-text">
          <div class="toggle-title">{{ t("settings.createRestorePoint") }}</div>
        </div>
        <ToggleSwitch :model-value="form.createRestorePoint" @update:model-value="set('createRestorePoint', $event)" />
      </div>
      <div class="toggle-row">
        <div class="toggle-text">
          <div class="toggle-title">{{ t("settings.scanLeftovers") }}</div>
        </div>
        <ToggleSwitch :model-value="form.scanLeftovers" @update:model-value="set('scanLeftovers', $event)" />
      </div>
      <div class="toggle-row">
        <div class="toggle-text">
          <div class="toggle-title">{{ t("settings.quiet") }}</div>
        </div>
        <ToggleSwitch :model-value="form.quietByDefault" @update:model-value="set('quietByDefault', $event)" />
      </div>
      <div class="toggle-row">
        <div class="toggle-text">
          <div class="toggle-title">{{ t("settings.includeStore") }}</div>
        </div>
        <ToggleSwitch :model-value="form.includeStore" @update:model-value="set('includeStore', $event)" />
      </div>
      <div class="toggle-row">
        <div class="toggle-text">
          <div class="toggle-title">{{ t("settings.includePortable") }}</div>
        </div>
        <ToggleSwitch :model-value="form.includePortable" @update:model-value="set('includePortable', $event)" />
      </div>
      <div class="toggle-row">
        <div class="toggle-text">
          <div class="toggle-title">{{ t("settings.includeHidden") }}</div>
        </div>
        <ToggleSwitch :model-value="form.includeHidden" @update:model-value="set('includeHidden', $event)" />
      </div>
    </div>

    <div class="card">
      <div class="section-title">{{ t("settings.quarantine") }}</div>
      <div class="field">
        <div>
          <div class="toggle-title">{{ t("settings.quarantineDays") }}</div>
          <div class="toggle-desc">{{ t("quarantine.subtitle") }}</div>
        </div>
        <div class="flex">
          <input
            class="input-number"
            type="number"
            min="1"
            max="3650"
            :value="form.quarantineDays"
            @change="set('quarantineDays', Math.max(1, Number(($event.target as HTMLInputElement).value) || 30))"
          />
          <button class="btn" @click="prune">{{ t("settings.pruneNow") }}</button>
        </div>
      </div>
      <div class="toggle-row">
        <div class="toggle-text">
          <div class="toggle-title">{{ t("settings.autoPrune") }}</div>
          <div class="toggle-desc">{{ t("settings.autoPruneDesc") }}</div>
        </div>
        <ToggleSwitch
          :model-value="form.autoPruneQuarantine"
          @update:model-value="set('autoPruneQuarantine', $event)"
        />
      </div>
      <div class="field">
        <div>
          <div class="toggle-title">{{ t("settings.dataDir") }}</div>
          <div class="toggle-desc mono">{{ appInfo?.dataDir }}</div>
        </div>
        <button class="btn" @click="appInfo && api.openInExplorer(appInfo.dataDir)">
          <Icon name="folder" /> {{ t("common.openFolder") }}
        </button>
      </div>
    </div>

    <div class="card">
      <div class="section-title">{{ t("settings.elevation") }}</div>
      <div class="toggle-row">
        <div class="toggle-text">
          <div class="toggle-title">
            {{ elevated ? t("common.elevated") : t("common.notElevated") }}
          </div>
          <div class="toggle-desc">{{ t("settings.elevationText") }}</div>
        </div>
        <button v-if="!elevated" class="btn primary" @click="emit('elevate')">
          <Icon name="shield" /> {{ t("common.elevate") }}
        </button>
        <span v-else class="badge success">{{ t("common.admin") }}</span>
      </div>
    </div>

    <div class="card">
      <div class="section-title">{{ t("settings.about") }}</div>
      <div class="field">
        <div>
          <div class="toggle-title">{{ appInfo?.name || t("app.name") }}</div>
          <div class="toggle-desc">{{ t("settings.aboutText") }}</div>
        </div>
        <span class="badge outline mono">v{{ appInfo?.version || "0.1.0" }}</span>
      </div>
      <div class="field">
        <div class="toggle-title">{{ t("settings.license") }}</div>
        <span class="badge outline">MIT</span>
      </div>
    </div>

    <div class="card">
      <div class="section-title">{{ t("settings.developer") }}</div>
      <div class="field">
        <div>
          <div class="toggle-title">{{ t("settings.developerName") }}</div>
          <div class="toggle-desc">{{ t("settings.developerRole") }}</div>
        </div>
        <span class="badge accent">Open Source</span>
      </div>
      <div class="field">
        <div class="toggle-title">{{ t("settings.techStack") }}</div>
        <div class="row" style="gap: 6px; flex-wrap: wrap">
          <span class="badge outline mono">Rust</span>
          <span class="badge outline mono">Tauri v2</span>
          <span class="badge outline mono">Vue 3</span>
          <span class="badge outline mono">TypeScript</span>
        </div>
      </div>
    </div>
  </div>
</template>
