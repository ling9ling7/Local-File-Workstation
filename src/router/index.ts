import { createRouter, createWebHashHistory } from "vue-router";
import DashboardView from "../views/DashboardView.vue";
import CategoryView from "../views/CategoryView.vue";
import ImageToolView from "../views/ImageToolView.vue";
import TasksView from "../views/TasksView.vue";
import SettingsView from "../views/SettingsView.vue";

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", name: "home", component: DashboardView },
    { path: "/category/:id", name: "category", component: CategoryView, props: true },
    { path: "/tools/image", name: "image-tool", component: ImageToolView },
    { path: "/tasks", name: "tasks", component: TasksView },
    { path: "/settings", name: "settings", component: SettingsView },
  ],
});
