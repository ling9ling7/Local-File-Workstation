<script setup lang="ts">
// 每类只有一个工具页面：旧 /category/:id 链接直接重定向到工具页，不再多一层中间页。
import { computed, onMounted } from "vue";
import { useRouter } from "vue-router";
import { CATEGORIES, categoryToolPath, type Category } from "../services/api";

const props = defineProps<{ id: string }>();
const router = useRouter();
const target = computed(() => {
  const cat = CATEGORIES.find((c) => c.id === props.id);
  return cat ? categoryToolPath(cat.id as Category) : "/";
});

onMounted(() => {
  void router.replace(target.value);
});
</script>

<template>
  <div class="empty">正在打开工具页面…</div>
</template>
