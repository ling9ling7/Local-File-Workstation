import { createApp } from "vue";
import { createPinia } from "pinia";
import App from "./App.vue";
import { router } from "./router";
import { registerFluent } from "./services/fluent";
import { useThemeStore } from "./stores/theme";
import "./styles/design-tokens.css";
import "./styles/global.css";

const isAndroid = /Android/i.test(navigator.userAgent);
if (isAndroid) {
  // Android 额外加载移动端布局（桌面不加载 Android 专用样式）
  import("./styles/android.css");
}

registerFluent();
const app = createApp(App);
app.use(createPinia());
app.use(router);
useThemeStore();
app.mount("#app");
