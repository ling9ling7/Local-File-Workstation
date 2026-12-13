<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{ state: string }>();
const meta = computed(() => {
  switch (props.state) {
    case "implemented": return { label: "已实现", cls: "ok" };
    case "engine_missing": return { label: "引擎待接入", cls: "warn" };
    case "license": return { label: "许可证限制", cls: "bad" };
    case "testing": return { label: "测试中", cls: "accent" };
    default: return { label: "开发中", cls: "" };
  }
});
</script>

<template>
  <span class="tag" :class="meta.cls">{{ meta.label }}</span>
</template>
