<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api } from "../services/api";
import { useAppStore } from "../stores/app";

const store = useAppStore();
const concurrency = ref("2");
const msg = ref<string | null>(null);

onMounted(async () => {
  const v = await api.getSetting("concurrency").catch(() => null);
  if (v) concurrency.value = v;
});
async function save() {
  await api.setSetting("concurrency", concurrency.value);
  msg.value = "已保存（下次启动生效，当前为 2）";
}
</script>

<template>
  <h1>设置</h1>
  <div v-if="msg" class="panel" style="border-color: var(--accent2)">{{ msg }}</div>
  <div v-if="store.error" class="err">{{ store.error }}</div>

  <div class="panel" style="margin-top: 14px; max-width: 640px">
    <h2 style="margin-top: 0">运行环境</h2>
    <table class="tasks">
      <tbody>
        <tr><td>应用</td><td>{{ store.info?.name }} v{{ store.info?.version }}</td></tr>
        <tr><td>平台</td><td>{{ store.info?.platform }}</td></tr>
        <tr><td>数据目录</td><td>{{ store.info?.data_dir }}</td></tr>
        <tr><td>数据模式</td><td>{{ store.info?.portable ? "便携模式（EXE 同目录 FileWorkstation_Data）" : "独立模式（系统 AppData）" }}</td></tr>
        <tr><td>数据库</td><td>{{ store.info?.db_path }}</td></tr>
      </tbody>
    </table>
    <p class="muted" style="font-size: 12px">便携模式：在 EXE 同目录新建 <code>FileWorkstation_Data</code> 文件夹后重启即生效。发布仍只需分发单个 EXE。</p>

    <label class="f">任务并发数</label>
    <div class="row">
      <input v-model="concurrency" class="input" style="max-width: 140px" inputmode="numeric" />
      <button class="btn" @click="save">保存</button>
    </div>

    <h2>引擎信息</h2>
    <div v-for="e in store.engines" :key="e.name" class="row" style="padding: 8px 0; border-bottom: 1px solid var(--line)">
      <b>{{ e.name }}</b>
      <span class="tag" :class="e.available ? 'ok' : 'bad'">{{ e.available ? "可用" : "不可用" }}</span>
      <span class="muted">v{{ e.version ?? "—" }} · {{ e.state }}</span>
      <small>{{ e.note }}</small>
    </div>
    <h2>许可证</h2>
    <p class="muted" style="font-size: 13px">
      image crate：MIT / Apache-2.0（见 engines/manifests/image.toml）。<br />
      FFmpeg 等外置二进制尚未接入；后续必须按 engines/manifests 登记来源、版本、SHA-256 与许可证后再随包分发，本应用不联网下载引擎。
    </p>
    <h2>关于</h2>
    <p class="muted" style="font-size: 13px">Local File Workstation — 完全离线、免注册、不上传文件的本地文件处理工作站。Windows 单 EXE 便携版为最终交付形态，Android 版共享同一 Rust Core。</p>
  </div>
</template>
