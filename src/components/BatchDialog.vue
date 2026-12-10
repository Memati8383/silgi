<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  api,
  friendlyError,
  type AppEntry,
  type BatchProgress,
  type Settings,
  type UninstallPlan,
  type UninstallResult,
} from "../api";
import { t } from "../i18n";
import { methodLabel, uninstallStatusMessage } from "../format";
import { useDialog } from "../composables/useDialog";
import Icon from "./Icon.vue";

const props = defineProps<{ apps: AppEntry[]; settings: Settings }>();
const emit = defineEmits<{
  close: [];
  done: [];
  "open-quarantine": [];
}>();

const dialogEl = ref<HTMLElement | null>(null);

const plans = ref<UninstallPlan[]>([]);
const loading = ref(true);
const error = ref("");
const phase = ref<"plan" | "running" | "done">("plan");
const results = ref<UninstallResult[]>([]);
const progress = ref<BatchProgress | null>(null);
const currentMessage = ref("");

const options = ref({
  createRestorePoint: props.settings.createRestorePoint,
  scanLeftovers: props.settings.scanLeftovers,
  removeLeftovers: false,
  purgeLeftovers: false,
  quiet: props.settings.quietByDefault,
});

let unlistenProgress: UnlistenFn | null = null;
let unlistenBatch: UnlistenFn | null = null;
let disposed = false;

onMounted(async () => {
  const fnProgress = await listen("uninstall-progress", (event) => {
    const payload = event.payload as { message?: string };
    if (payload.message) currentMessage.value = payload.message;
  });
  if (disposed) {
    fnProgress();
    return;
  }
  unlistenProgress = fnProgress;

  const fnBatch = await listen<BatchProgress>("batch-progress", (event) => {
    progress.value = event.payload;
  });
  if (disposed) {
    fnBatch();
    return;
  }
  unlistenBatch = fnBatch;
  await loadPlans();
});

onBeforeUnmount(() => {
  disposed = true;
  unlistenProgress?.();
  unlistenProgress = null;
  unlistenBatch?.();
  unlistenBatch = null;
});

async function loadPlans() {
  loading.value = true;
  error.value = "";
  try {
    plans.value = await api.planBatch(props.apps.map((app) => app.id));
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const blockedCount = computed(() => plans.value.filter((plan) => plan.method === "none").length);
const totalLeftovers = computed(() =>
  plans.value.reduce((sum, plan) => sum + plan.leftovers.length, 0),
);
const canStart = computed(
  () => plans.value.some((plan) => plan.method !== "none") && !loading.value,
);

const progressPercent = computed(() =>
  progress.value ? Math.round(progress.value.percent * 100) : 0,
);

const doneCount = computed(() => results.value.length);
const failedCount = computed(
  () => results.value.filter((result) => result.status === "failed").length,
);
const quarantineCount = computed(
  () => results.value.reduce((sum, result) => sum + result.quarantineCount, 0),
);

async function start() {
  phase.value = "running";
  error.value = "";
  progress.value = null;
  currentMessage.value = t("apps.running");
  try {
    const removable = plans.value
      .filter((plan) => plan.method !== "none")
      .map((plan) => plan.appId);
    results.value = await api.uninstallBatch(removable, { ...options.value });
    phase.value = "done";
    emit("done");
  } catch (cause) {
    error.value = friendlyError(cause);
    phase.value = "plan";
  }
}

function close() {
  if (phase.value === "running") return;
  emit("close");
}

useDialog(dialogEl, close);
</script>

<template>
  <Teleport to="body">
    <div class="overlay" @mousedown.self="close">
      <div ref="dialogEl" class="dialog wide" role="dialog" aria-modal="true" :aria-label="t('apps.batch.title', { count: apps.length })" tabindex="-1">
        <div class="dialog-head">
          <div class="app-icon fallback"><Icon name="trash" /></div>
          <div class="grow">
            <h2 class="dialog-title">{{ t("apps.batch.title", { count: apps.length }) }}</h2>
            <p class="dialog-sub">{{ t("apps.batch.subtitle") }}</p>
          </div>
          <button
            class="btn ghost icon"
            :disabled="phase === 'running'"
            :title="t('common.close')"
            @click="close"
          >
            <Icon name="x" />
          </button>
        </div>

        <div class="dialog-body">
          <div v-if="loading" class="list">
            <div class="skeleton" />
            <div class="skeleton" />
            <div class="skeleton" />
          </div>

          <div v-else-if="error && phase !== 'done'" class="banner">
            <Icon name="warning" />
            <span>{{ error }}</span>
          </div>

          <template v-else-if="phase === 'plan'">
            <dl class="plan-grid">
              <dt>{{ t("apps.batch.selected") }}</dt>
              <dd>{{ apps.length }}</dd>
              <dt>{{ t("apps.plan.method") }}</dt>
              <dd>
                <template v-for="plan in plans" :key="plan.appId">
                  <div class="hint">{{ plan.appName }} — {{ methodLabel(plan.method) }}</div>
                </template>
              </dd>
              <dt>{{ t("apps.plan.leftovers") }}</dt>
              <dd>{{ t("apps.leftoverCount", { count: totalLeftovers }) }}</dd>
            </dl>

            <div v-if="blockedCount" class="banner mt-16">
              <Icon name="info" />
              <span>{{ t("apps.batch.blocked", { count: blockedCount }) }}</span>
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
                  @change="options.removeLeftovers && (options.purgeLeftovers = false)"
                />
                {{ t("apps.options.removeLeftovers") }}
              </label>
              <label class="check block">
                <input
                  v-model="options.purgeLeftovers"
                  type="checkbox"
                  :disabled="!options.scanLeftovers"
                  @change="options.purgeLeftovers && (options.removeLeftovers = false)"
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
          </template>

          <div v-else-if="phase === 'running'">
            <div class="progress-label">
              <span>
                {{ t("apps.batch.progress", {
                  index: progress?.index ?? 1,
                  total: progress?.total ?? apps.length,
                }) }}
              </span>
              <span class="mono">{{ progressPercent }}%</span>
            </div>
            <div class="progress-track">
              <div class="progress-bar" :style="{ width: `${Math.max(3, progressPercent)}%` }" />
            </div>
            <div class="hint mt-16">{{ currentMessage }}</div>
            <div class="hint mt-8">
              {{ progress?.appName || apps[0]?.name }}
            </div>
          </div>

          <template v-else-if="phase === 'done'">
            <div class="result-line" :class="{ error: failedCount > 0 }">
              <div class="result-icon">
                <Icon :name="failedCount ? 'warning' : 'check'" :size="15" />
              </div>
              <div class="grow">
                <div>
                  {{
                    failedCount
                      ? t("apps.batch.finishedPartial", {
                          ok: doneCount - failedCount,
                          total: doneCount,
                        })
                      : t("apps.batch.finished", { count: doneCount })
                  }}
                </div>
              </div>
            </div>

            <div v-if="quarantineCount" class="banner success mt-16">
              <Icon name="shield" />
              <span class="grow">{{ t("apps.quarantineDone", { count: quarantineCount }) }}</span>
              <button
                class="btn ghost"
                style="color: inherit; height: 24px"
                @click="emit('open-quarantine')"
              >
                {{ t("apps.openQuarantine") }}
              </button>
            </div>

            <div class="section mt-16">
              <div class="section-title">{{ t("apps.batch.results") }}</div>
              <div class="list" style="max-height: 260px; overflow: auto">
                <div
                  v-for="result in results"
                  :key="result.appId"
                  class="leftover"
                  :class="{ error: result.status === 'failed' }"
                >
                  <Icon
                    :name="result.status === 'success' ? 'check' : 'warning'"
                    :size="15"
                  />
                  <div class="grow">
                    <div class="leftover-head">
                      <strong>{{ result.appId }}</strong>
                      <span
                        class="badge"
                        :class="result.status === 'success' ? 'success' : 'warning'"
                      >
                        {{ uninstallStatusMessage(result.status) }}
                      </span>
                      <span v-if="result.quarantineCount" class="badge outline">
                        {{ t("apps.batch.quarantined", { count: result.quarantineCount }) }}
                      </span>
                      <span v-if="result.purgedCount" class="badge outline">
                        {{ t("apps.batch.purged", { count: result.purgedCount }) }}
                      </span>
                    </div>
                    <div class="leftover-path">{{ result.message }}</div>
                  </div>
                </div>
              </div>
            </div>
          </template>
        </div>

        <div class="dialog-foot">
          <template v-if="phase === 'plan'">
            <button class="btn ghost" @click="close">{{ t("common.cancel") }}</button>
            <button class="btn primary" :disabled="!canStart" @click="start">
              <Icon name="trash" />
              {{ t("apps.batch.start", { count: plans.filter((p) => p.method !== "none").length }) }}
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
