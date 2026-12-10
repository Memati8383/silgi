<script setup lang="ts">
import { computed } from "vue";

const props = withDefaults(defineProps<{ name: string; size?: number }>(), {
  size: 18,
});

const icons: Record<string, string> = {
  apps: '<rect x="3" y="3" width="7" height="7" rx="1.6"/><rect x="14" y="3" width="7" height="7" rx="1.6"/><rect x="3" y="14" width="7" height="7" rx="1.6"/><rect x="14" y="14" width="7" height="7" rx="1.6"/>',
  sparkles:
    '<path d="M12 3l1.7 4.6L18 9.3l-4.3 1.7L12 15.6l-1.7-4.6L6 9.3l4.3-1.7L12 3z"/><path d="M19 14l.9 2.4L22 17.3l-2.1.9L19 20.6l-.9-2.4L16 17.3l2.1-.9L19 14z"/><path d="M5 15l.7 1.9L7.7 17.5l-2 .7L5 20.1l-.7-1.9-2-.7 2-.6L5 15z"/>',
  startup: '<path d="M12 3v9"/><path d="M7.5 6.3a8 8 0 1 0 9 0"/>',
  puzzle:
    '<path d="M10 3.5a1.8 1.8 0 0 1 3.6 0c0 .5-.2 1-.2 1.4 0 .5.4.9.9.9h2.2c.8 0 1.5.7 1.5 1.5v2.2c0 .5.4.9.9.9.4 0 .9-.2 1.4-.2a1.8 1.8 0 0 1 0 3.6c-.5 0-1-.2-1.4-.2-.5 0-.9.4-.9.9v2.2c0 .8-.7 1.5-1.5 1.5h-2.2c-.5 0-.9-.4-.9-.9 0-.4.2-.9.2-1.4a1.8 1.8 0 0 0-3.6 0c0 .5.2 1 .2 1.4 0 .5-.4.9-.9.9H5.5c-.8 0-1.5-.7-1.5-1.5v-2.2c0-.5.4-.9.9-.9.4 0 .9.2 1.4.2a1.8 1.8 0 0 0 0-3.6c-.5 0-1 .2-1.4.2-.5 0-.9-.4-.9-.9V7.3c0-.8.7-1.5 1.5-1.5h2.2c.5 0 .9.4.9.9 0 .4-.2.9-.2 1.4" transform="translate(2 2) scale(.83)"/>',
  updates: '<path d="M21 12a9 9 0 1 1-2.6-6.4"/><path d="M21 3v6h-6"/><path d="M12 7v5l3 2"/>',
  extensions:
    '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a15 15 0 0 1 0 18"/><path d="M12 3a15 15 0 0 0 0 18"/>',
  packages:
    '<path d="M21 8l-9-5-9 5v8l9 5 9-5V8z"/><path d="M3.5 8.2L12 13l8.5-4.8"/><path d="M12 13v8"/>',
  quarantine:
    '<path d="M12 3l7 3v5c0 5-3 8.5-7 10-4-1.5-7-5-7-10V6l7-3z"/><path d="M9.5 12.5l1.7 1.7 3.4-3.6"/>',
  history: '<path d="M3 12a9 9 0 1 0 3-6.7"/><path d="M3 4v5h5"/><path d="M12 8v4l3 2"/>',
  settings:
    '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.9.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.9l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.9.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.9-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.9V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>',
  refresh: '<path d="M20 12a8 8 0 1 1-2.3-5.7"/><path d="M20 4v5h-5"/>',
  trash: '<path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="M6 6l1 14h10l1-14"/><path d="M10 11v5M14 11v5"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><path d="M12 8h.01"/>',
  warning: '<path d="M12 3l9.5 17H2.5L12 3z"/><path d="M12 9v5"/><path d="M12 17h.01"/>',
  check: '<path d="M4 12.5l5 5L20 6.5"/>',
  x: '<path d="M6 6l12 12M18 6L6 18"/>',
  shield: '<path d="M12 3l7 3v5c0 5-3 8.5-7 10-4-1.5-7-5-7-10V6l7-3z"/>',
  arrow: '<path d="M5 12h14"/><path d="M13 6l6 6-6 6"/>',
  pc: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8"/><path d="M12 16v4"/>',
  gamepad:
    '<path d="M7 8h10a5 5 0 0 1 4.7 6.7l-.8 2.4a2.2 2.2 0 0 1-3.8.8L15 16H9l-2.1 1.9a2.2 2.2 0 0 1-3.8-.8l-.8-2.4A5 5 0 0 1 7 8z"/><path d="M8 11v3M6.5 12.5h3"/><path d="M16 11h.01M18 13h.01"/>',
  store: '<path d="M4 9l1.5-5h13L20 9"/><path d="M4 9a2.5 2.5 0 0 0 4 2 2.5 2.5 0 0 0 4 0 2.5 2.5 0 0 0 4 0 2.5 2.5 0 0 0 4-2"/><path d="M5 12v8h14v-8"/>',
  copy: '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M15 9V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h4"/>',
  external: '<path d="M14 4h6v6"/><path d="M20 4l-9 9"/><path d="M19 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h5"/>',
  eraser:
    '<g transform="rotate(-40 12 12)"><rect x="5.2" y="7.2" width="13.6" height="9.6" rx="2.1"/><path d="M12.6 7.2v9.6"/></g><path d="M3.8 20.6h7.4"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  chevron: '<path d="M6 9l6 6 6-6"/>',
  sidebar: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>',
  lock: '<rect x="4" y="10" width="16" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>',
};

const html = computed(() => icons[props.name] ?? icons.info);
</script>

<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.7"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    v-html="html"
  />
</template>
