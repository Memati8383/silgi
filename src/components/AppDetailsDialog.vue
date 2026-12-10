<script setup lang="ts">
import { computed, ref } from "vue";
import { api, type AppEntry, type UninstallMethod } from "../api";
import { t } from "../i18n";
import {
  formatDate,
  installerLabel,
  methodLabel,
  sourceLabel,
} from "../format";
import { useDialog } from "../composables/useDialog";
import Icon from "./Icon.vue";

const props = defineProps<{ app: AppEntry }>();
const emit = defineEmits<{
  close: [];
  uninstall: [];
}>();

const dialogEl = ref<HTMLElement | null>(null);
const copied = ref(false);

useDialog(dialogEl, () => emit("close"));

const planMethod = computed<UninstallMethod>(() => {
  if (props.app.source === "store") return "store";
  if (props.app.source === "steam") return "steam";
  if (props.app.source === "scoop") return "scoop";
  if (props.app.source === "chocolatey") return "chocolatey";
  if (props.app.installer === "msi") return "msi";
  if (props.app.uninstallString) return "command";
  return "none";
});

async function copy(value: string) {
  try {
    await navigator.clipboard.writeText(value);
    copied.value = true;
    window.setTimeout(() => (copied.value = false), 1400);
  } catch {
    /* clipboard unavailable */
  }
}
</script>

<template>
  <Teleport to="body">
    <div class="overlay" @mousedown.self="emit('close')">
      <div ref="dialogEl" class="dialog" role="dialog" aria-modal="true" :aria-label="app.name" tabindex="-1">
        <div class="dialog-head">
          <img v-if="app.icon" :src="app.icon" class="app-icon" alt="" />
          <div v-else class="app-icon fallback">{{ app.name.charAt(0).toUpperCase() }}</div>
          <div class="grow">
            <h2 class="dialog-title">{{ app.name }}</h2>
            <p class="dialog-sub">
              {{ app.publisher || sourceLabel(app.source) }}
              <template v-if="app.version"> · {{ app.version }}</template>
            </p>
          </div>
          <button class="btn ghost icon" :title="t('common.close')" @click="emit('close')">
            <Icon name="x" />
          </button>
        </div>

        <div class="dialog-body">
          <dl class="plan-grid">
            <dt>{{ t("apps.detail.source") }}</dt>
            <dd>{{ sourceLabel(app.source) }}</dd>
            <dt>{{ t("apps.detail.installer") }}</dt>
            <dd>{{ installerLabel(app.installer) }}</dd>
            <dt>{{ t("apps.plan.method") }}</dt>
            <dd>{{ methodLabel(planMethod) }}</dd>
            <template v-if="app.installDate">
              <dt>{{ t("apps.detail.installDate") }}</dt>
              <dd>{{ formatDate(app.installDate) }}</dd>
            </template>
            <template v-if="app.sizeBytes">
              <dt>{{ t("common.size") }}</dt>
              <dd>{{ (app.sizeBytes / 1024 / 1024).toFixed(1) }} MB</dd>
            </template>
            <dt>{{ t("apps.detail.arch") }}</dt>
            <dd>{{ app.is64Bit ? "64-bit" : "32-bit" }}</dd>
            <template v-if="app.productCode">
              <dt>{{ t("apps.detail.productCode") }}</dt>
              <dd><div class="code">{{ app.productCode }}</div></dd>
            </template>
            <template v-if="app.installLocation">
              <dt>{{ t("apps.detail.location") }}</dt>
              <dd>
                <div class="flex" style="gap: 6px; align-items: center">
                  <div class="code grow" style="min-width: 0">{{ app.installLocation }}</div>
                  <button
                    class="btn ghost icon"
                    :title="t('common.copy')"
                    @click="copy(app.installLocation!)"
                  >
                    <Icon :name="copied ? 'check' : 'apps'" :size="13" />
                  </button>
                </div>
              </dd>
            </template>
            <template v-if="app.uninstallString">
              <dt>{{ t("apps.detail.uninstallString") }}</dt>
              <dd>
                <div class="flex" style="gap: 6px; align-items: center">
                  <div class="code grow" style="min-width: 0; word-break: break-all">
                    {{ app.uninstallString }}
                  </div>
                  <button
                    class="btn ghost icon"
                    :title="t('common.copy')"
                    @click="copy(app.uninstallString!)"
                  >
                    <Icon :name="copied ? 'check' : 'apps'" :size="13" />
                  </button>
                </div>
              </dd>
            </template>
            <template v-if="app.registryPath">
              <dt>{{ t("apps.detail.registry") }}</dt>
              <dd><div class="code">{{ app.registryPath }}</div></dd>
            </template>
            <template v-if="app.url">
              <dt>{{ t("apps.detail.url") }}</dt>
              <dd>{{ app.url }}</dd>
            </template>
          </dl>

          <div class="flex mt-16" style="gap: 8px; flex-wrap: wrap">
            <span v-if="app.isProtected" class="badge outline">
              <Icon name="lock" :size="11" /> {{ t("apps.protected") }}
            </span>
            <span v-if="app.isHidden" class="badge warning">{{ t("apps.hidden") }}</span>
            <span v-if="app.isOrphaned" class="badge warning">{{ t("apps.orphan") }}</span>
            <span v-if="app.isSystemComponent" class="badge warning">
              {{ t("apps.detail.systemComponent") }}
            </span>
            <span v-for="tag in app.tags" :key="tag" class="badge outline">{{ tag }}</span>
          </div>
        </div>

        <div class="dialog-foot">
          <button class="btn ghost" @click="emit('close')">{{ t("common.close") }}</button>
          <button
            v-if="app.installLocation"
            class="btn"
            @click="api.openInExplorer(app.installLocation!)"
          >
            <Icon name="folder" /> {{ t("common.openFolder") }}
          </button>
          <button class="btn primary" :disabled="app.isProtected" @click="emit('uninstall')">
            <Icon name="trash" /> {{ t("apps.uninstall") }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
