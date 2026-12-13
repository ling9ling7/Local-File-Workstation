<script setup lang="ts">
import { computed } from "vue";
import { RouterLink } from "vue-router";
import { CATEGORIES, stateLabel } from "../services/api";

const props = defineProps<{ id: string }>();
const cat = computed(() => CATEGORIES.find((c) => c.id === props.id) ?? CATEGORIES[0]);
</script>

<template>
  <RouterLink to="/">← 返回工作台</RouterLink>
  <h1 style="margin-top: 10px">{{ cat.title }}</h1>
  <p class="muted">{{ cat.desc }}</p>
  <div class="grid9" style="margin-top: 14px">
    <template v-for="t in cat.tools" :key="t.name">
      <RouterLink v-if="t.state === 'implemented' && ['data','archive','font','document'].includes(cat.id)" :to="`/tools/${cat.id}`" class="card">
        <b>{{ t.name }}</b>
        <div style="margin-top: 6px"><span class="tag ok">{{ stateLabel(t.state) }}</span></div>
      </RouterLink>
      <RouterLink v-else-if="t.state === 'implemented' && cat.id === 'pdf'" to="/tools/pdf" class="card">
        <b>{{ t.name }}</b>
        <div style="margin-top: 6px"><span class="tag ok">{{ stateLabel(t.state) }}</span></div>
      </RouterLink>
      <RouterLink v-else-if="t.state === 'implemented' && cat.id === 'audio'" to="/tools/audio" class="card">
        <b>{{ t.name }}</b>
        <div style="margin-top: 6px"><span class="tag ok">{{ stateLabel(t.state) }}</span></div>
      </RouterLink>
      <RouterLink v-else-if="t.state === 'implemented' && cat.id === 'video'" to="/tools/video" class="card">
        <b>{{ t.name }}</b>
        <div style="margin-top: 6px"><span class="tag ok">{{ stateLabel(t.state) }}</span></div>
      </RouterLink>
      <RouterLink v-else-if="t.state === 'implemented' && cat.id === 'other'" to="/tools/other" class="card">
        <b>{{ t.name }}</b>
        <div style="margin-top: 6px"><span class="tag ok">{{ stateLabel(t.state) }}</span></div>
      </RouterLink>
      <RouterLink v-else-if="t.state === 'implemented' && cat.id === 'image'" to="/tools/image" class="card">
        <b>{{ t.name }}</b>
        <div style="margin-top: 6px"><span class="tag ok">{{ stateLabel(t.state) }}</span></div>
      </RouterLink>
      <div v-else class="card">
        <b>{{ t.name }}</b>
        <div style="margin-top: 6px">
          <span class="tag" :class="t.state === 'license' ? 'bad' : t.state === 'engine_missing' ? 'warn' : ''">
            {{ stateLabel(t.state) }}
          </span>
        </div>
        <div class="muted" style="font-size: 12px; margin-top: 6px">
          {{
            t.state === "engine_missing"
              ? "引擎尚未随包接入，不会联网下载，也不会伪装可用。"
              : t.state === "license"
                ? "涉及专有分发条件，本期不集成。"
                : "规划中，接口已预留。"
          }}
        </div>
      </div>
    </template>
  </div>
</template>
