<script setup lang="ts">
import { onMounted } from "vue";
import { RouterLink, RouterView } from "vue-router";
import { useAppStore } from "./stores/app";

const store = useAppStore();
onMounted(() => { void store.refreshAll(); });
</script>

<template>
  <div class="layout">
    <aside class="sidebar">
      <div class="brand">Local File<br />Workstation</div>
      <nav>
        <RouterLink to="/">工作台</RouterLink>
        <RouterLink to="/tools/image">图片处理</RouterLink>
        <RouterLink to="/tools/workflow">工作流</RouterLink>
        <RouterLink to="/tasks">任务中心</RouterLink>
        <RouterLink to="/settings">设置</RouterLink>
      </nav>
      <div class="spacer" />
      <small v-if="store.info">
        {{ store.info.platform }} · v{{ store.info.version }}<br />
        {{ store.info.portable ? "便携模式" : "独立模式" }}<br />
        {{ store.info.data_dir }}
      </small>
      <small v-else>离线本地运行 · 不上传文件</small>
    </aside>
    <main class="main">
      <RouterView />
    </main>
  </div>
</template>
