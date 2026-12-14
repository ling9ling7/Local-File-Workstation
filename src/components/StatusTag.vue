<script setup lang="ts">
// 界面只上架已实现且有测试证据的工具，此处恒为已实现（不支持项不挂入口）。
defineProps<{ state?: string }>();
</script>

<template>
  <span class="tag ok">已实现</span>
</template>
