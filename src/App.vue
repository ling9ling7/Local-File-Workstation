<script setup lang="ts">
import { computed, onMounted } from "vue";
import { RouterLink, RouterView, useRoute } from "vue-router";
import TitleBar from "./components/TitleBar.vue";
import NavigationView, { type NavGroup } from "./components/NavigationView.vue";
import FluentIcon from "./components/FluentIcon.vue";
import ToastHost from "./components/ToastHost.vue";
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
      { label: "图片", to: "/tools/image", icon: "image" },
      { label: "音频", to: "/tools/audio", icon: "audio" },
      { label: "视频", to: "/tools/video", icon: "video" },
      { label: "文档", to: "/tools/document", icon: "document" },
      { label: "PDF", to: "/tools/pdf", icon: "pdf" },
      { label: "压缩包", to: "/tools/archive", icon: "archive" },
      { label: "数据", to: "/tools/data", icon: "data" },
      { label: "字体", to: "/tools/font", icon: "font" },
      { label: "其他工具", to: "/tools/other", icon: "other" },
      { label: "工作流", to: "/tools/workflow", icon: "workflow" },
    ],
  },
  {
    title: "任务",
    items: [
      { label: "任务中心", to: "/tasks", icon: "task" },
    ],
  },
];

const isAndroid = /Android/i.test(navigator.userAgent);
const route = useRoute();
// 快速转换小窗是单任务工具页，不挂应用导航栏（全宽给表单）
const isQuickRoute = computed(() => route.path === "/quick-convert");
</script>

<template>
  <div class="app-shell" :class="{ 'is-android': isAndroid }">
    <TitleBar v-if="!isAndroid" />
    <div class="app-body">
      <NavigationView v-if="!isAndroid && !isQuickRoute" :groups="groups" />
      <main class="main">
        <div class="page-wrap">
          <RouterView />
        </div>
      </main>
    </div>
    <ToastHost />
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
