import { createRouter, createWebHashHistory } from "vue-router";
import DashboardView from "../views/DashboardView.vue";
import CategoryView from "../views/CategoryView.vue";
import ImageToolView from "../views/ImageToolView.vue";
import TasksView from "../views/TasksView.vue";
import SettingsView from "../views/SettingsView.vue";
import OtherToolView from "../views/OtherToolView.vue";
import MediaToolView from "../views/MediaToolView.vue";
import PdfToolView from "../views/PdfToolView.vue";
import GenericToolView from "../views/GenericToolView.vue";
import QuickConvertView from "../views/QuickConvertView.vue";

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
    { path: "/tools/data", name: "data-tool", component: GenericToolView, props: { kind: "data" } },
    { path: "/tools/archive", name: "archive-tool", component: GenericToolView, props: { kind: "archive" } },
    { path: "/tools/font", name: "font-tool", component: GenericToolView, props: { kind: "font" } },
    { path: "/tools/document", name: "document-tool", component: GenericToolView, props: { kind: "document" } },
    { path: "/tools/workflow", name: "workflow-tool", component: GenericToolView, props: { kind: "workflow" } },
    { path: "/settings", name: "settings", component: SettingsView },
    { path: "/quick-convert", name: "quick-convert", component: QuickConvertView },
  ],
});
