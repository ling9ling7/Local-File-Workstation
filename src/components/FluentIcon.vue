<script setup lang="ts">
/** Fluent System Icons 风格本地图标（路径自绘，禁止 emoji 占位）。filled/regular 两态同语义同尺寸。 */
import { computed } from "vue";

export type IconName =
  | "home" | "image" | "audio" | "video" | "document" | "pdf" | "archive" | "data"
  | "font" | "other" | "task" | "history" | "settings" | "workflow" | "search"
  | "folder" | "add" | "play" | "cancel" | "retry" | "info" | "check" | "warn"
  | "close" | "min" | "max" | "restore" | "menu" | "chevron-down" | "chevron-left"
  | "sun" | "moon" | "system" | "download" | "check-circle" | "error-circle";

const PATHS: Record<IconName, string> = {
  home: "M3 11.5 12 4l9 7.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1z",
  image: "M4 5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z M8.5 10a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zm-2 8 4-4.5 3 3.5 2-2.5L20 19",
  audio: "M9 18V5l10-2v13 M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zm10-2a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
  video: "M4 6a1 1 0 0 1 1-1h11a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z M17 10l3-2v8l-3-2",
  document: "M7 3h7l4 4v13a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zm7 0v4h4 M9.5 12h5M9.5 16h5",
  pdf: "M7 3h7l4 4v13a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zm7 0v4h4 M10 13.5c0 2.5 1 3.5 3.5 3.5S17 16 17 13.5c0-1.5-1-2.5-2-2.5-1.5 0-3 .8-3 2.5z",
  archive: "M5 8h14v11a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1z M5 8l1.5-4h11L19 8 M12 11v3.5M10.2 13.2 12 15l1.8-1.8",
  data: "M12 3c4.4 0 8 1.3 8 3s-3.6 3-8 3-8-1.3-8-3 3.6-3 8-3z M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6 M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3",
  font: "M4 6V4h12v2 M10 4v16 M7 20h6 M4 11.5 10 11.5l6 0",
  other: "M12 4l7.5 14h-15z M12 10v4M12 17.2v.3",
  task: "M5 5h14M5 12h14M5 19h9 M16.5 16.5l1.8 1.8 3.2-3.3",
  history: "M4 12a8 8 0 1 1 2.3 5.7M4 12H2m2 0 1.5-2.5M12 8v4l3 2",
  settings: "M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7z M19 12a7 7 0 0 0-.14-1.4l2-1.55-2-3.46-2.36.95a7 7 0 0 0-2.42-1.4L13.7 2.6h-3.4L9.9 5.14a7 7 0 0 0-2.42 1.4l-2.36-.95-2 3.46 2 1.55a7 7 0 0 0 0 2.8l-2 1.55 2 3.46 2.36-.95a7 7 0 0 0 2.42 1.4l.4 2.54h3.4l.38-2.54a7 7 0 0 0 2.42-1.4l2.36.95 2-3.46-2-1.55c.09-.45.14-.92.14-1.4z",
  workflow: "M6 5c3 0 3 4 6 4s3 4 6 4 M6 19c3 0 3-4 6-4 M6 5a2 2 0 1 0 0 .01M18 13a2 2 0 1 0 0 .01M6 19a2 2 0 1 0 0 .01",
  search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M20 20l-3.8-3.8",
  folder: "M3 7a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z",
  add: "M12 5v14M5 12h14",
  play: "M8 5v14l11-7z",
  cancel: "M6 6l12 12M18 6 6 18",
  retry: "M20 12a8 8 0 1 1-2.34-5.66M20 4v5h-5",
  info: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z M12 11v5M12 8v.3",
  check: "M5 12.5 10 17.5 19 7",
  warn: "M12 4 2.5 20h19z M12 10v4.5M12 17.3v.2",
  close: "M6 6l12 12M18 6 6 18",
  min: "M5 12h14",
  max: "M6 6h12v12H6z",
  restore: "M9 9h9v9H9z M6 15H5V5h10v1",
  menu: "M4 7h16M4 12h16M4 17h16",
  "chevron-down": "M6 9l6 6 6-6",
  "chevron-left": "M14 6l-6 6 6 6",
  sun: "M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10z M12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M19.1 4.9l-1.4 1.4M6.3 17.7l-1.4 1.4",
  moon: "M20 13.5A8 8 0 1 1 10.5 4 6.5 6.5 0 0 0 20 13.5z",
  system: "M4 5h16v11H4z M9 20h6M12 16v4",
  download: "M12 4v11M7 11l5 5 5-5M4 20h16",
  "check-circle": "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z M8.5 12.5 11 15l4.5-5",
  "error-circle": "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z M12 8v5M12 16.3v.2",
};

const props = withDefaults(defineProps<{ name: IconName; size?: number; filled?: boolean }>(), {
  size: 20,
  filled: false,
});
const d = computed(() => PATHS[props.name] ?? PATHS.info);
</script>

<template>
  <svg :width="size" :height="size" viewBox="0 0 24 24" :fill="filled ? 'currentColor' : 'none'"
       stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"
       aria-hidden="true" focusable="false">
    <path :d="d" />
  </svg>
</template>
