<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { primaryMonitor } from '@tauri-apps/api/window'
import ManagerPanel from './components/ManagerPanel.vue'
import {
  WIDGET_SIZES,
  createWidget,
  defaultConfig,
  loadConfig,
  saveConfig,
  type AppConfig,
  type WidgetType,
} from './lib/config'
import type { LayoutMoved, LayoutResized } from './lib/windows'

const config = ref<AppConfig>(defaultConfig())
const hotkey = ref<string | null>(null)
const selectedId = ref<string | null>(null)
const ready = ref(false)
const status = ref('')
const platform = ref('')

const log = (message: string) => {
  void invoke('app_log', { message: `manager: ${message}` }).catch(() => {})
}

let saveTimer: number | undefined
let syncTimer: number | undefined
const unlisteners: UnlistenFn[] = []

const locked = computed(() => config.value.locked)

async function layoutWidgets(force: boolean) {
  let scale = 1
  let screenW = 1920
  let screenH = 1080
  let originX = 0
  let originY = 0

  try {
    const monitor = await primaryMonitor()
    if (monitor) {
      scale = monitor.scaleFactor || 1
      screenW = monitor.size.width / scale
      screenH = monitor.size.height / scale
      originX = monitor.position.x / scale
      originY = monitor.position.y / scale
    }
  } catch (err) {
    console.warn('读取显示器信息失败，使用默认布局', err)
  }

  let cursorX = originX + screenW
  let cursorY = originY + 72

  for (const widget of config.value.widgets) {
    if (!widget.enabled && !force) continue
    if (!force && widget.window) continue

    const size = WIDGET_SIZES[widget.type]
    if (cursorY + size.height > originY + screenH - 24) {
      cursorY = originY + 72
      cursorX -= 300
    }

    widget.window = {
      x: Math.round(cursorX - size.width - 24),
      y: Math.round(cursorY),
      width: size.width,
      height: size.height,
    }
    cursorY += size.height + 10
  }
}

async function syncWidgets(applyGeometryFlag = false) {
  log(`sync start applyGeometry=${applyGeometryFlag}`)
  try {
    await invoke('sync_widgets', {
      widgets: config.value.widgets,
      opacity: config.value.opacity,
      locked: config.value.locked,
      applyGeometryFlag,
    })
    status.value = ''
    log('sync ok')
  } catch (err) {
    status.value = String(err)
    log(`sync failed: ${String(err)}`)
    console.error('sync_widgets 失败', err)
  }
}

function schedulePersist() {
  if (!ready.value) return
  if (saveTimer) window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => {
    void saveConfig(config.value)
  }, 260)

  if (syncTimer) window.clearTimeout(syncTimer)
  syncTimer = window.setTimeout(() => {
    void syncWidgets(false)
  }, 120)
}

watch(config, schedulePersist, { deep: true })

function onMoved(payload: LayoutMoved) {
  const widget = config.value.widgets.find((item) => item.id === payload.id)
  if (!widget) return
  if (!widget.window) {
    const size = WIDGET_SIZES[widget.type]
    widget.window = {
      x: payload.x,
      y: payload.y,
      width: size.width,
      height: size.height,
    }
  } else {
    widget.window.x = payload.x
    widget.window.y = payload.y
  }
}

function onResized(payload: LayoutResized) {
  const widget = config.value.widgets.find((item) => item.id === payload.id)
  if (!widget) return
  if (!widget.window) {
    widget.window = {
      x: 120,
      y: 120,
      width: payload.width,
      height: payload.height,
    }
  } else {
    widget.window.width = payload.width
    widget.window.height = payload.height
  }
}

async function toggleLock() {
  const next = !config.value.locked
  config.value.locked = next
  try {
    await invoke('set_locked', { locked: next })
  } catch (err) {
    status.value = String(err)
  }
}

async function resetLayout() {
  await layoutWidgets(true)
  await syncWidgets(true)
  await saveConfig(config.value)
}

async function addWidget(type: WidgetType) {
  const widget = createWidget(type)
  config.value.widgets.push(widget)
  await nextTick()
  await layoutWidgets(false)
  await syncWidgets(true)
  selectedId.value = widget.id
  await saveConfig(config.value)
  await nextTick()
  document.getElementById(`widget-${widget.id}`)?.scrollIntoView({ block: 'center', behavior: 'smooth' })
}

async function locateWidget(id: string) {
  const widget = config.value.widgets.find((item) => item.id === id)
  if (!widget) return
  selectedId.value = id
  if (!widget.enabled) {
    widget.enabled = true
    await syncWidgets(false)
  }
  await new Promise((resolve) => window.setTimeout(resolve, 120))
  try {
    await invoke('focus_widget', { id })
  } catch (err) {
    status.value = String(err)
  }
}

async function hideManager() {
  try {
    await invoke('hide_manager')
  } catch (err) {
    console.warn(err)
  }
}

onMounted(async () => {
  log('mounted')
  config.value = await loadConfig()
  log(
    `config loaded widgets=${config.value.widgets.length} enabled=${
      config.value.widgets.filter((widget) => widget.enabled).length
    } firstRun=${config.value.firstRun}`,
  )
  await layoutWidgets(false)
  ready.value = true
  log('layout ready')

  unlisteners.push(
    await listen<LayoutMoved>('layout://moved', (event) => onMoved(event.payload)),
  )
  unlisteners.push(
    await listen<LayoutResized>('layout://resized', (event) => onResized(event.payload)),
  )
  unlisteners.push(
    await listen<boolean>('ui://locked', (event) => {
      if (config.value.locked !== event.payload) {
        config.value.locked = event.payload
      }
    }),
  )
  unlisteners.push(
    await listen<string>('manager://select', async (event) => {
      selectedId.value = event.payload
      await nextTick()
      window.setTimeout(() => {
        document
          .getElementById(`widget-${event.payload}`)
          ?.scrollIntoView({ block: 'center', behavior: 'smooth' })
      }, 150)
    }),
  )
  log('listeners ready')

  try {
    hotkey.value = await invoke<string | null>('get_hotkey')
  } catch (err) {
    console.warn('读取快捷键失败', err)
  }

  try {
    platform.value = await invoke<string>('get_platform')
    log(`platform=${platform.value}`)
  } catch (err) {
    log(`get_platform failed: ${String(err)}`)
  }

  await syncWidgets(true)
  log(`sync finished status=${status.value || 'ok'}`)

  if (config.value.firstRun) {
    config.value.firstRun = false
    await saveConfig(config.value)
    log('first run: opening manager')
    try {
      await invoke('open_manager')
    } catch (err) {
      log(`open_manager failed: ${String(err)}`)
      console.warn('显示管理窗口失败', err)
    }
  } else if (
    platform.value === 'windows' &&
    !status.value &&
    config.value.widgets.some((widget) => widget.enabled)
  ) {
    // Windows 启动时 Rust 会先显示管理窗口，挂件同步成功后再隐藏。
    log('hiding manager after successful sync')
    try {
      await invoke('hide_manager')
    } catch (err) {
      log(`hide_manager failed: ${String(err)}`)
    }
  }
})

onUnmounted(() => {
  unlisteners.forEach((unlisten) => unlisten())
  if (saveTimer) window.clearTimeout(saveTimer)
  if (syncTimer) window.clearTimeout(syncTimer)
})
</script>

<template>
  <div class="manager">
    <header class="manager-head">
      <div class="manager-title">
        <span class="dot" />
        <strong>浮窗管理</strong>
        <span class="sub">{{ config.widgets.filter((item) => item.enabled).length }} 个运行中</span>
      </div>
      <div class="manager-actions">
        <span class="hotkey">{{ hotkey ? `${hotkey} 切换编辑` : '托盘菜单切换编辑' }}</span>
        <button class="ghost-btn" @click="toggleLock">
          {{ locked ? '解锁挂件' : '锁定挂件' }}
        </button>
        <button class="ghost-btn" @click="resetLayout">重置布局</button>
        <button class="ghost-btn" @click="hideManager">最小化</button>
      </div>
    </header>

    <div class="manager-global">
      <label class="opacity">
        <span>不透明度</span>
        <input v-model.number="config.opacity" type="range" min="0.25" max="1" step="0.05" />
        <span class="muted">{{ Math.round(config.opacity * 100) }}%</span>
      </label>
      <span class="state" :class="{ locked }">
        {{ locked ? '挂件已锁定（鼠标穿透）' : '编辑模式（可拖动 / 调整大小）' }}
      </span>
      <span v-if="status" class="error">{{ status }}</span>
    </div>

    <ManagerPanel
      :config="config"
      :selected-id="selectedId"
      @add="addWidget"
      @locate="locateWidget"
    />
  </div>
</template>

<style scoped>
.manager {
  height: 100vh;
  display: flex;
  flex-direction: column;
  background: #0b0f16;
  color: #e6edf7;
}

.manager-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 18px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.07);
  background: rgba(255, 255, 255, 0.02);
}

.manager-title {
  display: flex;
  align-items: baseline;
  gap: 8px;
}

.manager-title strong {
  font-size: 14px;
  letter-spacing: 0.04em;
}

.dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: #4f8cff;
  box-shadow: 0 0 8px #4f8cff;
  align-self: center;
}

.sub {
  font-size: 11px;
  color: rgba(190, 205, 226, 0.45);
}

.manager-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.hotkey {
  font-size: 10px;
  color: rgba(190, 205, 226, 0.4);
}

.ghost-btn {
  padding: 5px 10px;
  border-radius: 7px;
  border: 1px solid rgba(255, 255, 255, 0.14);
  background: transparent;
  color: #cfe0f8;
  font-size: 11px;
  cursor: pointer;
}

.ghost-btn:hover {
  background: rgba(255, 255, 255, 0.08);
}

.manager-global {
  display: flex;
  align-items: center;
  gap: 18px;
  padding: 10px 18px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.06);
}

.opacity {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 11px;
  color: rgba(214, 226, 244, 0.6);
}

.opacity input {
  width: 180px;
  accent-color: #4f8cff;
}

.muted {
  color: rgba(214, 226, 244, 0.4);
  font-variant-numeric: tabular-nums;
}

.state {
  font-size: 11px;
  color: #7dd3a8;
}

.state.locked {
  color: #f7b267;
}

.error {
  font-size: 10px;
  color: #ff9b9b;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
</style>
