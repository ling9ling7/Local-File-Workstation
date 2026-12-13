<script setup lang="ts">
import { computed, ref } from "vue";
import { RouterLink } from "vue-router";
import { CATEGORIES, stateLabel } from "../services/api";
import Icon from "../components/Icon.vue";
import { useAppStore } from "../stores/app";

const store = useAppStore();
const q = ref("");
const filtered = computed(() =>
  CATEGORIES.filter((c) => !q.value || c.title.includes(q.value) || c.desc.includes(q.value)),
);
const recent = computed(() => store.history.slice(0, 5));
</script>

<template>
  <h1>工作台</h1>
  <p class="muted">完全离线 · 本地文件处理 · 九大工具分类</p>

  <div v-if="store.error" class="err">{{ store.error }}</div>

  <div class="row" style="margin: 14px 0">
    <input v-model="q" class="input" placeholder="搜索工具分类，如：图片、PDF…" style="max-width: 420px" />
    <span class="tag ok" v-if="store.engines.some((e) => e.available)">
      {{ store.engines.filter((e) => e.available).map((e) => e.name).join(", ") }} 引擎可用
    </span>
    <span class="tag warn" v-else>暂无可用引擎</span>
  </div>

  <div class="grid9">
    <RouterLink v-for="c in filtered" :key="c.id" :to="`/category/${c.id}`" class="card">
      <Icon :path="c.icon" :size="28" />
      <div style="font-weight: 700; margin-top: 6px">{{ c.title }}</div>
      <div class="muted" style="font-size: 12px">{{ c.desc }}</div>
      <div style="margin-top: 8px">
        <span v-for="t in c.tools.slice(0, 2)" :key="t.name" class="tag"
          :class="t.state === 'implemented' ? 'ok' : t.state === 'license' ? 'bad' : ''"
          style="margin-right: 4px">{{ t.name }} · {{ stateLabel(t.state) }}</span>
      </div>
    </RouterLink>
  </div>

  <h2>最近任务</h2>
  <div v-if="recent.length === 0" class="empty">还没有处理记录 — 去图片处理转换一张图片试试</div>
  <table v-else class="tasks">
    <thead><tr><th>输入</th><th>操作</th><th>引擎</th><th>状态</th><th>时间</th></tr></thead>
    <tbody>
      <tr v-for="t in recent" :key="t.id">
        <td>{{ t.input_path }}</td><td>{{ t.operation }}</td><td>{{ t.engine }}</td>
        <td><span class="tag" :class="t.status === 'completed' ? 'ok' : t.status === 'failed' ? 'bad' : ''">{{ t.status }}</span></td>
        <td>{{ t.created_at }}</td>
      </tr>
    </tbody>
  </table>
</template>
