<script setup lang="ts">
import { onMounted } from "vue";
import { RouterLink, RouterView } from "vue-router";
import TitleBar from "./components/TitleBar.vue";
import NavigationView, { type NavGroup } from "./components/NavigationView.vue";
import FluentIcon from "./components/FluentIcon.vue";
import { useAppStore } from "./stores/app";

const store = useAppStore();
onMounted(() => { void store.refreshAll(); });

const groups: NavGroup[] = [
  {
    items: [
      { label: "首页", to: "/", icon: "home" },
      { label: "快速导入", to: "/tools/workflow", icon: "add" },
    ],
  },
  {
    title: "文件工具",
    items: [
      { label: "图片", to: "/category/image", icon: "image" },
      { label: "音频", to: "/category/audio", icon: "audio" },
      { label: "视频", to: "/category/video", icon: "video" },
      { label: "文档", to: "/category/document", icon: "document" },
      { label: "PDF", to: "/category/pdf", icon: "pdf" },
      { label: "压缩包", to: "/category/archive", icon: "archive" },
      { label: "数据", to: "/category/data", icon: "data" },
      { label: "字体", to: "/category/font", icon: "font" },
      { label: "其他工具", to: "/category/other", icon: "other" },
      { label: "工作流", to: "/tools/workflow", icon: "workflow" },
    ],
  },
  {
    title: "任务",
    items: [
      { label: "任务中心", to: "/tasks", icon: "task" },
      { label: "历史记录", to: "/tasks", icon: "history" },
    ],
  },
];

const isAndroid = /Android/i.test(navigator.userAgent);
</script>

<template>
  <div class="app-shell" :class="{ 'is-android': isAndroid }">
    <TitleBar v-if="!isAndroid" />
    <div class="app-body">
      <NavigationView v-if="!isAndroid" :groups="groups" />
      <main class="main">
        <RouterView />
      </main>
    </div>
    <!-- Android：底部导航（共用 Token，移动端交互习惯） -->
    <nav v-if="isAndroid" class="mobile-nav" aria-label="移动端导航">
      <RouterLink to="/"><FluentIcon name="home" :size="22" />首页</RouterLink>
      <RouterLink to="/tools/workflow"><FluentIcon name="add" :size="22" />导入</RouterLink>
      <RouterLink to="/tasks"><FluentIcon name="task" :size="22" />任务</RouterLink>
      <RouterLink to="/settings"><FluentIcon name="settings" :size="22" />设置</RouterLink>
    </nav>
  </div>
</template>

<style scoped>
.app-shell { display: flex; flex-direction: column; height: 100vh; }
.app-body { flex: 1; display: flex; min-height: 0; }
.mobile-nav { display: none; }
</style>
