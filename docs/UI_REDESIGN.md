# UI 改造交付说明（WinUI 3 / Fluent Design，Vue 实现）

## 改造前 → 改造后

- 改造前：深色固定配色、九张大卡片平铺、原生 select/input/range、侧栏无折叠、无标题栏自定义。
- 改造后：`docs/ui-screenshots/windows-after-winui.png`（PrintWindow 实抓 + OCR 验证）。
  - 自定义标题栏（图标+名称+最小化/最大化/关闭，`decorations:false` + drag-region）
  - NavigationView 分组导航（首页/快速导入 · 文件工具九类+工作流 · 任务中心/历史在任务页内切换 · 设置底部）带选中指示条、折叠(<960px 自动)、手动收起
  - 首页：快速导入区 + 搜索（fluent-text-field）+ 紧凑分类行列表（状态徽标）+ 最近任务表
  - 工具页：统一 PageHeader、输入区、参数分组（Accordion 高级区）、fluent 控件、InfoBar 反馈、开始按钮右下
  - 任务中心：状态筛选条、fluent-progress-bar、取消/重试、错误报告导出
  - 设置：左侧分类导航 + 右侧内容（外观三主题、处理、引擎、任务、数据、关于）

## 设计 Token（`src/styles/design-tokens.css`）

- 三主题：`html[data-theme=light|dark|system]`，System 跟随 `prefers-color-scheme`；设置页可手动切（theme store 持久化到 localStorage）。
- 字体：Segoe UI Variable → Segoe UI → Microsoft YaHei 回退；字阶 caption/body/subtitle/title/display。
- 几何：间距 4/8/12/16/20/24/32，圆角 4/8/12，控件高 32/36（Android 44）。
- 动效：120/200/320ms + ease-out；`prefers-reduced-motion` 时归零。
- Fluent 组件变量经 `applyFluentThemeVars()` 从 Token 映射（一套变量两处消费）。

## 公共组件清单

| 组件 | 来源 | 用途 |
|---|---|---|
| fluent-button / text-field / slider / switch / progress-bar / spinner / message-bar / badge / select+option / checkbox / accordion / dialog / menu 系 | `@fluentui/web-components` 3.2.6（构建时打包，禁止 CDN） | 标准控件（Default/Hover/Pressed/Focused/Disabled 由库实现） |
| TitleBar.vue | 自定义 | 窗口框架（拖动 + 三按钮，最大化状态同步） |
| NavigationView.vue | 自定义 | 分组导航、折叠、自适应、选中指示 |
| FluentIcon.vue | 自定义本地 SVG 路径（32 枚） | 统一线性图标，filled/regular 两态，禁止 emoji |
| PageHeader.vue / StatusTag.vue | 自定义 | 统一页头与支持状态徽标 |

## 窗口与材质

- 标题栏：`decorations:false`（tauri.conf）+ `data-tauri-drag-region` + capabilities 窗口四权限；关闭按钮悬停用系统红（#e81123），最大化图标随状态切换（restore/max）。
- Mica：Tauri 2 在 Windows 上无直接 Mica 配置入口，本次采用**不透明回退**（任务书允许）：窗口底色用 `--bg-layer`，不使用半透明冒充。Acrylic 仅用于将来的菜单浮层（当前未启用，避免玻璃滥用）。

## Android

- 布局不变（底部导航，`android.css` 仅在 Android UA 动态加载），与 Windows 共用 Token 与 fluent 控件；桌面文件不加载移动端样式。
- 未在真机验证（同 Phase 5 P1-1），本次只确认构建通过且桌面 CSS 不污染移动端。

## 页面改造清单

Dashboard ✅ / CategoryView ✅（搜索+统一行）/ ImageTool ✅（dropdown/slider/accordion/checkbox）/ MediaTool ✅（补采样率/声道/分辨率/CRF 控件，Phase 5 P3 关闭）/ PdfTool ✅ / GenericTool(data/archive/font/document/workflow) ✅ / OtherTool ✅ / TasksView ✅（筛选+进度条+导出报告按钮）/ Settings ✅（六分类分区 + 三主题切换）

## 验证

- `npm run build` ✅（449 modules，JS 274KB/gzip 86KB）
- Windows：PrintWindow 截图 OCR 确认标题栏/导航分组/首页渲染（1115×769）✅；窗口缩放下限 720×500、导航 <960 自动折叠（逻辑实测代码路径，真机 Alt+拖拽未做）
- 键盘焦点：全局 `:focus-visible` 2px accent 描边；fluent 控件自带焦点态
- 主题：Light/Dark/System 三路 token 静态核查 + JS 切换验证（effective() 跟随系统），截图仅深色一张（系统深色）

## 未完成（原因如实）

1. Mica 原生材质未启用：Tauri 2 Windows 无现成开关；用不透明底色回退（合规路径）。
2. Snap Layout（Win11 最大化悬停菜单）：自定义标题栏下系统不提供，自绘按钮无此能力，未伪造。
3. Android 真机视觉验收：无设备（同 P1-1）。
4. 工具页输出定位快捷入口未加（Phase 5 P3 残留，功能不受影响）。

## 修改文件清单

新增：design-tokens.css、android.css、fluent.ts、theme.ts、TitleBar/NavigationView/FluentIcon/PageHeader/StatusTag 五组件。
修改：App.vue（外壳三段式）、main.ts（注册 Fluent+主题）、global.css（Token 化）、全部 9 个视图、api.ts（图片标签订正）、tauri.conf.json（decorations:false+尺寸下限）、capabilities（窗口四权限）、package.json（+@fluentui/web-components）。
