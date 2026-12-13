import { createRouter, createWebHashHistory } from "vue-router";
import DashboardView from "../views/DashboardView.vue";
import CategoryView from "../views/CategoryView.vue";
import ImageToolView from "../views/ImageToolView.vue";
import TasksView from "../views/TasksView.vue";
import SettingsView from "../views/SettingsView.vue";
import OtherToolView from "../views/OtherToolView.vue";
import MediaToolView from "../views/MediaToolView.vue";
import PdfToolView from "../views/PdfToolView.vue";

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", name: "home", component: DashboardView },
    { path: "/category/:id", name: "category", component: CategoryView, props: true },
    { path: "/tools/image", name: "image-tool", component: ImageToolView },
    { path: "/tasks", name: "tasks", component: TasksView },
    { path: "/tools/other", name: "other-tool", component: OtherToolView },
    { path: "/tools/audio", name: "audio-tool", component: MediaToolView, props: { kind: "audio" } },
    { path: "/tools/video", name: "video-tool", component: MediaToolView, props: { kind: "video" } },
    { path: "/tools/pdf", name: "pdf-tool", component: PdfToolView },
    { path: "/settings", name: "settings", component: SettingsView },
  ],
});
