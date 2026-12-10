<script setup lang="ts">
import Icon from "./Icon.vue";

/**
 * The loading / empty / content skeleton that every list view repeats:
 * a stack of skeleton rows while loading, an empty-state block when there
 * is nothing to show, and the caller's rows otherwise. Keeping it in one
 * place means the empty state and the skeleton count can't drift apart
 * between views.
 */
const props = withDefaults(
  defineProps<{
    loading: boolean;
    /** Number of real rows; decides between the empty state and the slot. */
    count: number;
    /** Icon name for the empty state; omit to show only the title. */
    emptyIcon?: string;
    emptyTitle?: string;
    skeletons?: number;
    /** Row height for the skeleton bars, in px. Defaults to the CSS value. */
    skeletonHeight?: number;
  }>(),
  {
    emptyIcon: "",
    emptyTitle: "",
    skeletons: 5,
    skeletonHeight: 0,
  },
);
</script>

<template>
  <div v-if="props.loading" class="list">
    <div
      v-for="index in props.skeletons"
      :key="index"
      class="skeleton"
      :style="props.skeletonHeight ? { height: `${props.skeletonHeight}px` } : undefined"
    />
  </div>

  <div v-else-if="!props.count" class="empty">
    <div v-if="props.emptyIcon" class="empty-icon"><Icon :name="props.emptyIcon" /></div>
    <div class="empty-title">{{ props.emptyTitle }}</div>
    <slot name="empty" />
  </div>

  <slot v-else />
</template>
