<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { clamp, formatRelative, type FeedItem, type FeedResult } from '../lib/http'

const props = defineProps<{ options: Record<string, any> }>()

const loading = ref(false)
const error = ref('')
const feedTitle = ref('')
const items = ref<FeedItem[]>([])
const updatedAt = ref('')

let timer: number | undefined
let inflight = false

const title = computed(() => String(props.options.title || feedTitle.value || 'RSS'))
const intervalSec = computed(() => clamp(Number(props.options.interval) || 600, 30, 86_400))
const limit = computed(() => clamp(Number(props.options.limit) || 5, 1, 20))

async function refresh() {
  const url = String(props.options.url || '').trim()
  if (!url) {
    error.value = '未配置订阅地址'
    return
  }
  if (inflight) return
  inflight = true
  loading.value = true
  error.value = ''

  try {
    const feed = await invoke<FeedResult>('rss_fetch', { url })
    feedTitle.value = feed.title
    items.value = feed.items.slice(0, limit.value)
    updatedAt.value = new Date().toLocaleTimeString('zh-CN', { hour12: false })
  } catch (err) {
    error.value = String(err)
  } finally {
    inflight = false
    loading.value = false
  }
}

async function openItem(item: FeedItem) {
  if (!item.link) return
  try {
    await invoke('open_url', { url: item.link })
  } catch (err) {
    console.warn('打开链接失败', err)
  }
}

function schedule() {
  if (timer) window.clearInterval(timer)
  timer = window.setInterval(() => void refresh(), intervalSec.value * 1000)
}

function restart() {
  void refresh()
  schedule()
}

onMounted(() => {
  void refresh()
  schedule()
})

onUnmounted(() => {
  if (timer) window.clearInterval(timer)
})

watch(() => [props.options.url, props.options.interval, props.options.limit], restart)
</script>

<template>
  <div class="rss">
    <div class="rss-head">
      <span class="rss-title">{{ title }}</span>
      <span class="rss-badge" :class="{ bad: !!error, ok: !error && items.length > 0 }">
        {{ loading ? '···' : error ? 'ERR' : items.length }}
      </span>
    </div>

    <div v-if="error" class="rss-error" :title="error">{{ error }}</div>

    <button
      v-for="(item, index) in items"
      :key="index"
      class="rss-item"
      :class="{ clickable: !!item.link }"
      :title="item.summary || item.title"
      @click="openItem(item)"
    >
      <span class="rss-item-title">{{ item.title }}</span>
      <span class="rss-item-time">{{ formatRelative(item.published) }}</span>
    </button>

    <div v-if="!loading && !error && !items.length" class="rss-empty">暂无条目</div>

    <div class="rss-foot">
      <span>{{ updatedAt || '等待刷新' }}</span>
      <span>每 {{ intervalSec }}s</span>
    </div>
  </div>
</template>

<style scoped>
.rss {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.rss-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 2px;
}

.rss-title {
  font-size: 12px;
  font-weight: 600;
  color: rgba(230, 238, 250, 0.92);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.rss-badge {
  flex: 0 0 auto;
  min-width: 24px;
  padding: 1px 5px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.08);
  color: rgba(214, 226, 244, 0.5);
  font-size: 9px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

.rss-badge.ok {
  color: #7dd3a8;
  background: rgba(125, 211, 168, 0.12);
}

.rss-badge.bad {
  color: #ff9b9b;
  background: rgba(255, 107, 107, 0.14);
}

.rss-item {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  padding: 3px 0;
  border: none;
  background: transparent;
  text-align: left;
  color: inherit;
  cursor: default;
}

.rss-item.clickable {
  cursor: pointer;
}

.rss-item.clickable:hover .rss-item-title {
  color: #79b8ff;
}

.rss-item-title {
  flex: 1;
  min-width: 0;
  font-size: 11px;
  line-height: 1.45;
  color: rgba(226, 236, 250, 0.85);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.rss-item-time {
  flex: 0 0 auto;
  font-size: 9px;
  color: rgba(190, 205, 226, 0.4);
}

.rss-error {
  font-size: 10px;
  color: #ff9b9b;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.rss-empty {
  padding: 6px 0;
  font-size: 10px;
  color: rgba(190, 205, 226, 0.4);
}

.rss-foot {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  padding-top: 5px;
  border-top: 1px solid rgba(255, 255, 255, 0.06);
  font-size: 9px;
  color: rgba(190, 205, 226, 0.36);
  font-variant-numeric: tabular-nums;
}
</style>
