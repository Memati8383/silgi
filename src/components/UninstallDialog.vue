<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { api, friendlyError, type AppEntry, type ProgressEvent, type Settings, type UninstallPlan, type UninstallResult } from "../api";
import { t } from "../i18n";
import {
  appInitial,
  confidenceLabel,
  formatBytes,
  kindLabel,
  methodLabel,
  uninstallStatusMessage,
} from "../format";
import Icon from "./Icon.vue";

const props = defineProps<{ app: AppEntry; settings: Settings }>();
const emit = defineEmits<{
  close: [];
  done: [result: UninstallResult];
  "open-quarantine": [];
}>();

const plan = ref<UninstallPlan | null>(null);
const loading = ref(true);
const error = ref("");
const phase = ref<"plan" | "running" | "done">("plan");
const progress = ref({ percent: 0, message: t("apps.running"), stage: "prepare" });
const result = ref<UninstallResult | null>(null);
const showLog = ref(false);

const options = ref({
  createRestorePoint: props.settings.createRestorePoint,
  scanLeftovers: props.settings.scanLeftovers,
  removeLeftovers: false,
  purgeLeftovers: false,
  quiet: props.settings.quietByDefault,
});

let unlisten: UnlistenFn | null = null;

onMounted(async () => {
  unlisten = await listen<ProgressEvent>("uninstall-progress", (event) => {
    if (event.payload.appId !== props.app.id) return;
    progress.value = {
      percent: Math.max(0, Math.min(1, event.payload.percent)),
      message: event.payload.message,
      stage: event.payload.stage,
    };
  });
  await loadPlan();
});

onBeforeUnmount(() => {
  unlisten?.();
});

async function loadPlan() {
  loading.value = true;
  error.value = "";
  try {
    plan.value = await api.planUninstall(props.app.id);
    options.value.createRestorePoint = props.settings.createRestorePoint;
    options.value.scanLeftovers = props.settings.scanLeftovers;
    options.value.quiet = props.settings.quietByDefault;
    options.value.removeLeftovers = false;
    options.value.purgeLeftovers = false;
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const highConfidence = computed(
  () => plan.value?.leftovers.filter((item) => item.confidence === "high").length ?? 0,
);
const canStart = computed(
  () => !!plan.value && plan.value.method !== "none" && !props.app.isProtected,
);

const progressPercent = computed(() => Math.round(progress.value.percent * 100));

async function start() {
  if (!plan.value) return;
  phase.value = "running";
  error.value = "";
  progress.value = { percent: 0.03, message: t("apps.running"), stage: "prepare" };
  try {
    const outcome = await api.uninstallApp(props.app.id, { ...options.value });
    result.value = outcome;
    phase.value = "done";
    emit("done", outcome);
  } catch (cause) {
    error.value = friendlyError(cause);
    phase.value = "plan";
  }
}

function close() {
  if (phase.value === "running") return;
  emit("close");
}

function leftoversSummary() {
  if (!plan.value) return "";
  return t("apps.leftoverCount", { count: plan.value.leftovers.length });
}

function onRemoveLeftoversChange() {
  if (options.value.removeLeftovers) options.value.purgeLeftovers = false;
}

function onPurgeLeftoversChange() {
  if (options.value.purgeLeftovers) options.value.removeLeftovers = false;
}
</script>

<template>
  <Teleport to="body">
    <div class="overlay" @mousedown.self="close">
      <div class="dialog wide" role="dialog" aria-modal="true">
        <div class="dialog-head">
          <img v-if="app.icon" :src="app.icon" class="app-icon" alt="" />
          <div v-else class="app-icon fallback">{{ appInitial(app.name) }}</div>
          <div class="grow">
            <h2 class="dialog-title">{{ app.name }}</h2>
            <p class="dialog-sub">
              {{ phase === "done" ? t("apps.doneSub") : t("apps.confirm.body") }}
            </p>
          </div>
          <button class="btn ghost icon" :disabled="phase === 'running'" :title="t('common.close')" @click="close">
            <Icon name="x" />
          </button>
        </div>

        <div class="dialog-body">
          <div v-if="loading" class="list">
            <div class="skeleton" />
            <div class="skeleton" style="height: 84px" />
          </div>

          <div v-else-if="error && phase !== 'done'" class="banner">
            <Icon name="warning" />
            <span>{{ error }}</span>
          </div>

          <template v-else-if="phase === 'plan' && plan">
            <dl class="plan-grid">
              <dt>{{ t("apps.plan.method") }}</dt>
              <dd>{{ methodLabel(plan.method) }}</dd>
              <dt>{{ t("common.version") }}</dt>
              <dd>{{ app.version || t("common.unknown") }}</dd>
              <template v-if="plan.command">
                <dt>{{ t("apps.plan.command") }}</dt>
                <dd><div class="code">{{ plan.command }}</div></dd>
              </template>
              <template v-if="plan.leftovers.length">
                <dt>{{ t("apps.plan.leftovers") }}</dt>
                <dd>{{ leftoversSummary() }} · {{ highConfidence }} {{ t("leftovers.confidence.high").toLowerCase() }}</dd>
              </template>
            </dl>

            <div v-if="plan.warnings.length" class="section mt-16">
              <div class="section-title">{{ t("apps.plan.warnings") }}</div>
              <div class="list">
                <div v-for="warning in plan.warnings" :key="warning" class="banner">
                  <Icon name="warning" />
                  <span>{{ warning }}</span>
                </div>
              </div>
            </div>

            <div v-if="app.isProtected" class="banner mt-16">
              <Icon name="lock" />
              <span>{{ t("apps.protected") }}</span>
            </div>

            <div v-if="plan.method === 'none'" class="banner mt-16">
              <Icon name="info" />
              <span>{{ t("apps.noUninstaller") }}</span>
            </div>

            <div class="option-grid">
              <label class="check block">
                <input v-model="options.createRestorePoint" type="checkbox" />
                {{ t("apps.options.restorePoint") }}
              </label>
              <label class="check block">
                <input v-model="options.scanLeftovers" type="checkbox" />
                {{ t("apps.options.scanLeftovers") }}
              </label>
              <label class="check block">
                <input
                  v-model="options.removeLeftovers"
                  type="checkbox"
                  :disabled="!options.scanLeftovers || options.purgeLeftovers"
                  @change="onRemoveLeftoversChange"
                />
                {{ t("apps.options.removeLeftovers") }}
              </label>
              <label class="check block">
                <input
                  v-model="options.purgeLeftovers"
                  type="checkbox"
                  :disabled="!options.scanLeftovers"
                  @change="onPurgeLeftoversChange"
                />
                {{ t("apps.options.purgeLeftovers") }}
              </label>
              <label class="check block">
                <input v-model="options.quiet" type="checkbox" />
                {{ t("apps.options.quiet") }}
              </label>
            </div>

            <div v-if="options.purgeLeftovers" class="banner danger mt-16">
              <Icon name="warning" />
              <span>{{ t("apps.options.purgeHint") }}</span>
            </div>

            <div class="flex mt-16">
              <button
                v-if="app.installLocation"
                class="btn ghost"
                @click="api.openInExplorer(app.installLocation!)"
              >
                <Icon name="folder" /> {{ t("common.openFolder") }}
              </button>
            </div>
          </template>

          <div v-else-if="phase === 'running'">
            <div class="progress-label">
              <span>{{ progress.message }}</span>
              <span class="mono">{{ progressPercent }}%</span>
            </div>
            <div class="progress-track">
              <div class="progress-bar" :style="{ width: `${Math.max(3, progressPercent)}%` }" />
            </div>
            <div class="hint mt-16">{{ app.name }}</div>
          </div>

          <template v-else-if="phase === 'done' && result">
            <div
              class="result-line"
              :class="{ error: result.status === 'failed', partial: result.status === 'partial' || result.status === 'no_uninstaller' }"
            >
              <div class="result-icon">
                <Icon :name="result.status === 'success' ? 'check' : 'warning'" :size="15" />
              </div>
              <div class="grow">
                <div>{{ uninstallStatusMessage(result.status) }}</div>
                <div v-if="result.rebootRequired" class="hint mt-8">{{ t("apps.reboot") }}</div>
              </div>
              <span v-if="result.exitCode !== null && result.exitCode !== undefined" class="badge outline mono">
                {{ result.exitCode }}
              </span>
            </div>

            <div v-if="result.quarantineSession && result.quarantineCount" class="banner success mt-16">
              <Icon name="shield" />
              <span class="grow">{{ t("apps.quarantineDone", { count: result.quarantineCount }) }}</span>
              <button class="btn ghost" style="color: inherit; height: 24px" @click="emit('open-quarantine')">
                {{ t("apps.openQuarantine") }}
              </button>
            </div>

            <div v-if="result.purgedCount" class="banner success mt-16">
              <Icon name="eraser" />
              <span>{{ t("apps.purgeDone", { count: result.purgedCount }) }}</span>
            </div>

            <div v-if="result.leftovers.length" class="section mt-16">
              <div class="flex mb-8">
                <div class="section-title" style="margin: 0">
                  {{ result.purgedCount ? t("apps.purgedList") : t("apps.plan.leftovers") }} ·
                  {{ result.leftovers.length }}
                </div>
              </div>
              <div class="list" style="max-height: 240px; overflow: auto">
                <div v-for="item in result.leftovers" :key="item.id" class="leftover">
                  <Icon :name="item.kind === 'dir' ? 'folder' : 'eraser'" :size="15" />
                  <div class="grow">
                    <div class="leftover-head">
                      <strong>{{ item.displayName }}</strong>
                      <span class="badge outline">{{ kindLabel(item.kind) }}</span>
                      <span class="badge" :class="item.confidence === 'high' ? 'success' : 'warning'">
                        {{ confidenceLabel(item.confidence) }}
                      </span>
                      <span v-if="item.sizeBytes" class="badge">{{ formatBytes(item.sizeBytes) }}</span>
                    </div>
                    <div class="leftover-path">{{ item.path }}</div>
                  </div>
                </div>
              </div>
            </div>

            <details v-if="result.log" class="mt-16" @toggle="showLog = !showLog">
              <summary class="hint" style="cursor: pointer">{{ t("history.log") }}</summary>
              <pre class="log mt-8">{{ result.log }}</pre>
            </details>
          </template>
        </div>

        <div class="dialog-foot">
          <template v-if="phase === 'plan'">
            <button class="btn ghost" @click="close">{{ t("common.cancel") }}</button>
            <button class="btn primary" :disabled="!canStart" @click="start">
              <Icon name="trash" /> {{ t("apps.start") }}
            </button>
          </template>
          <template v-else-if="phase === 'running'">
            <button class="btn" disabled>{{ t("apps.running") }}</button>
          </template>
          <template v-else>
            <button class="btn ghost" @click="close">{{ t("common.close") }}</button>
          </template>
        </div>
      </div>
    </div>
  </Teleport>
</template>
