<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import type { UpdateEntry } from "../api";
import { api, friendlyError } from "../api";
import { t } from "../i18n";
import { formatDateShort } from "../format";
import Icon from "../components/Icon.vue";

const props = defineProps<{ elevated: boolean }>();
const emit = defineEmits<{ notify: [text: string, error?: boolean]; elevate: [] }>();

const updates = ref<UpdateEntry[]>([]);
const loading = ref(true);
const error = ref("");
const search = ref("");
const busy = ref<string | null>(null);

onMounted(load);

async function load(force = false) {
  loading.value = true;
  error.value = "";
  try {
    updates.value = await api.listUpdates(force);
  } catch (cause) {
    error.value = friendlyError(cause);
  } finally {
    loading.value = false;
  }
}

const filtered = computed(() => {
  const query = search.value.trim().toLowerCase();
  if (!query) return updates.value;
  return updates.value.filter((update) =>
    [update.kb, update.description, update.installedOn]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(query),
  );
});

async function remove(update: UpdateEntry) {
  if (!window.confirm(t("updates.removeConfirm", { kb: update.kb }))) return;
  busy.value = update.kb;
  try {
    const log = await api.uninstallUpdate(update.kb);
    emit("notify", `${t("updates.removed")} ${log.trim().slice(0, 160)}`);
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
      <div class="grow" />
      <span class="badge outline">{{ updates.length }}</span>
      <button class="btn" :disabled="loading" @click="load(true)">
        <Icon name="refresh" /> {{ t("common.refresh") }}
      </button>
    </div>

    <div v-if="!props.elevated" class="banner" style="margin-bottom: 12px">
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

    <div v-if="loading" class="list">
      <div v-for="index in 6" :key="index" class="skeleton" />
    </div>

    <div v-else-if="!filtered.length" class="empty">
      <div class="empty-icon"><Icon name="updates" /></div>
      <div class="empty-title">{{ t("common.empty") }}</div>
    </div>

    <table v-else class="table">
      <thead>
        <tr>
          <th>{{ t("updates.kb") }}</th>
          <th>{{ t("updates.description") }}</th>
          <th>{{ t("updates.installedOn") }}</th>
          <th class="right">{{ t("common.actions") }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="update in filtered" :key="update.kb">
          <td class="mono nowrap">{{ update.kb }}</td>
          <td>{{ update.description || "—" }}</td>
          <td class="nowrap">{{ formatDateShort(update.installedOn) }}</td>
          <td class="right">
            <button
              class="btn"
              :disabled="busy === update.kb"
              @click="remove(update)"
            >
              <Icon name="trash" /> {{ busy === update.kb ? t("common.loading") : t("updates.remove") }}
            </button>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>
