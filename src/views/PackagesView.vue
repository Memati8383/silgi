<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import type { PackageEntry } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import { useDialog } from "../composables/useDialog";
import Icon from "../components/Icon.vue";
import ListState from "../components/ListState.vue";

const emit = defineEmits<{ notify: [text: string, error?: boolean] }>();

const packages = ref<PackageEntry[]>([]);
const loading = ref(true);
const error = ref("");
const search = ref("");
const managerFilter = ref("all");
const busy = ref<string | null>(null);
const log = ref<{ title: string; text: string } | null>(null);
const logEl = ref<HTMLElement | null>(null);

useDialog(logEl, () => (log.value = null));

onMounted(load);

async function load(force = false) {
  loading.value = true;
  error.value = "";
  try {
    packages.value = await api.listPackages(force);
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const managers = computed(() =>
  Array.from(new Set(packages.value.map((item) => item.manager))).sort(),
);

const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  return packages.value.filter((item) => {
    if (managerFilter.value !== "all" && item.manager !== managerFilter.value) return false;
    if (!query) return true;
    return [item.name, item.version, item.manager, item.installPath]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(query);
  });
});

async function uninstall(item: PackageEntry) {
  if (!window.confirm(`${item.name} — ${t("packages.uninstall")}?`)) return;
  busy.value = item.id;
  try {
    const output = await api.uninstallPackage(item.manager, item.name);
    log.value = { title: item.name, text: output.trim() || t("common.saved") };
    emit("notify", `${item.name}: ${t("packages.uninstall")} ✓`);
    await load(true);
  } catch (cause) {
    emit("notify", friendlyError(cause), true);
  } finally {
    busy.value = null;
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
        <button class="chip" :class="{ active: managerFilter === 'all' }" @click="managerFilter = 'all'">
          {{ t("common.all") }}
        </button>
        <button
          v-for="manager in managers"
          :key="manager"
          class="chip"
          :class="{ active: managerFilter === manager }"
          @click="managerFilter = manager"
        >
          {{ manager }}
        </button>
      </div>
      <div class="grow" />
      <button class="btn" :disabled="loading" @click="load(true)">
        <Icon name="refresh" /> {{ t("common.refresh") }}
      </button>
    </div>

    <div v-if="error" class="banner" style="margin-bottom: 12px">
      <Icon name="warning" />
      <span>{{ error }}</span>
    </div>

    <ListState
      :loading="loading"
      :count="filtered.length"
      empty-icon="packages"
      :empty-title="t('packages.empty')"
      :skeletons="5"
    >
      <table class="table">
      <thead>
        <tr>
          <th>{{ t("common.name") }}</th>
          <th>{{ t("packages.manager") }}</th>
          <th>{{ t("common.version") }}</th>
          <th class="right">{{ t("common.actions") }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="item in filtered" :key="item.id">
          <td>
            <div style="font-weight: 550">{{ item.name }}</div>
            <div class="hint mono">{{ item.installPath }}</div>
          </td>
          <td><span class="badge accent">{{ item.manager }}</span></td>
          <td class="mono">{{ item.version || "—" }}</td>
          <td class="right">
            <button class="btn" :disabled="busy === item.id" @click="uninstall(item)">
              <Icon name="trash" /> {{ busy === item.id ? t("common.loading") : t("packages.uninstall") }}
            </button>
          </td>
        </tr>
      </tbody>
      </table>
    </ListState>

    <Teleport to="body">
      <div v-if="log" class="overlay" @mousedown.self="log = null">
        <div ref="logEl" class="dialog" role="dialog" aria-modal="true" :aria-label="log.title" tabindex="-1">
          <div class="dialog-head">
            <div class="grow">
              <h2 class="dialog-title">{{ log.title }}</h2>
              <p class="dialog-sub">{{ t("packages.log") }}</p>
            </div>
            <button class="btn ghost icon" @click="log = null"><Icon name="x" /></button>
          </div>
          <div class="dialog-body">
            <pre class="log">{{ log.text }}</pre>
          </div>
          <div class="dialog-foot">
            <button class="btn primary" @click="log = null">{{ t("common.close") }}</button>
          </div>
        </div>
      </div>
    </Teleport>
  </div>
</template>
