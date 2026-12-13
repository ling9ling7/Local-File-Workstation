import {
  ButtonDefinition,
  TextInputDefinition,
  SliderDefinition,
  SwitchDefinition,
  ProgressBarDefinition,
  SpinnerDefinition,
  MessageBarDefinition,
  BadgeDefinition,
  DividerDefinition,
  AccordionDefinition,
  AccordionItemDefinition,
  LabelDefinition,
  MenuDefinition,
  MenuButtonDefinition,
  MenuItemDefinition,
  MenuListDefinition,
  DialogDefinition,
  DialogBodyDefinition,
  DropdownDefinition,
  DropdownOptionDefinition,
  CheckboxDefinition,
  RadioGroupDefinition,
  RadioDefinition,
  FluentDesignSystem,
} from "@fluentui/web-components";

/**
 * 注册 Fluent Web Components（3.x：各组件 *Definition）。
 * 只注册本应用用到的子集；NavigationView/标题栏走自定义 Vue 组件。
 */
export function registerFluent() {
  // 3.x：每个 *Definition 是 PartialFASTElementDefinition，用其 define(registry) 注册
  const registry = FluentDesignSystem.registry;
  const defs = [
    ButtonDefinition,
    TextInputDefinition,
    SliderDefinition,
    SwitchDefinition,
    ProgressBarDefinition,
    SpinnerDefinition,
    MessageBarDefinition,
    BadgeDefinition,
    DividerDefinition,
    AccordionDefinition,
    AccordionItemDefinition,
    LabelDefinition,
    MenuDefinition,
    MenuButtonDefinition,
    MenuItemDefinition,
    MenuListDefinition,
    DialogDefinition,
    DialogBodyDefinition,
    DropdownDefinition,
    DropdownOptionDefinition,
    CheckboxDefinition,
    RadioGroupDefinition,
    RadioDefinition,
  ];
  for (const d of defs) {
    // define 方法存在才调用，避免重复注册/版本差异报错
    const anyDef = d as unknown as { define?: (r: CustomElementRegistry) => void };
    anyDef.define?.(registry);
  }
}

/**
 * 把应用 Token 映射到 Fluent 组件 CSS 变量
 * （fluent 组件默认基于 neutral 与 accent 两组变量）。
 */
export function applyFluentThemeVars(root: HTMLElement = document.documentElement) {
  const cs = getComputedStyle(root);
  const get = (n: string) => cs.getPropertyValue(n).trim();
  const map: Record<string, string> = {
    "--neutral-fill-rest": get("--bg-card"),
    "--neutral-fill-hover": get("--bg-hover"),
    "--neutral-fill-active": get("--bg-pressed"),
    "--neutral-foreground-rest": get("--text-primary"),
    "--neutral-foreground-hover": get("--text-primary"),
    "--neutral-foreground-active": get("--text-primary"),
    "--neutral-foreground-hint": get("--text-tertiary"),
    "--neutral-stroke-rest": get("--border-control"),
    "--neutral-stroke-hover": get("--border-strong"),
    "--accent-fill-rest": get("--accent"),
    "--accent-fill-hover": get("--accent-hover"),
    "--accent-fill-active": get("--accent-pressed"),
    "--accent-foreground-rest": get("--accent"),
    "--accent-foreground-hover": get("--accent-hover"),
    "--fill-color": get("--bg-card"),
    "--background-color": get("--bg-canvas"),
    "--stroke-width": "1px",
    "--control-corner-radius": "4px",
    "--layer-corner-radius": "8px",
    "--type-ramp-base-font-size": "14px",
  };
  const font = get("--font-ui");
  if (font) map["--font-family"] = font;
  for (const [k, v] of Object.entries(map)) {
    if (v) root.style.setProperty(k, v);
  }
}
