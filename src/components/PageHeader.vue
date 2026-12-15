<script setup lang="ts">
/** 统一页面头部：标题 + 描述 + 可选操作槽（CommandBar 风格靠右）。 */
defineProps<{ title: string; description?: string; eyebrow?: string }>();
</script>

<template>
  <header class="page-header">
    <div class="page-header-text">
      <div v-if="eyebrow" class="eyebrow">{{ eyebrow }}</div>
      <h1>{{ title }}</h1>
      <p v-if="description" class="desc">{{ description }}</p>
    </div>
    <div v-if="$slots.actions" class="page-header-actions">
      <slot name="actions" />
    </div>
  </header>
</template>

<style scoped>
.page-header { display: flex; align-items: flex-start; gap: var(--space-4); margin-bottom: var(--space-5); }
.page-header-text { flex: 1; min-width: 0; }
.eyebrow { font-size: var(--text-caption); color: var(--text-tertiary); margin-bottom: 2px; }
.desc { color: var(--text-tertiary); margin: 2px 0 0; font-size: 13px; }
.page-header-actions { display: flex; gap: var(--space-2); align-items: center; flex: none; padding-top: 2px; }
/* 窄屏：操作区另起一行横排，避免把标题挤成一字宽 */
@media (max-width: 720px) {
  .page-header { flex-direction: column; gap: var(--space-3); }
  .page-header-text { width: 100%; }
  .page-header-actions { flex-wrap: wrap; }
}
</style>
