<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { widgetRegistry } from './widgets/registry'
import type { WidgetSyncPayload } from './lib/windows'

const props = defineProps<{ id: string }>()

const payload = ref<WidgetSyncPayload | null>(null)
const locked = ref(false)
const platform = ref('')
const error = ref('')

const unlisteners: UnlistenFn[] = []
const appWindow = getCurrentWindow()

const definition = computed(() =>
  payload.value ? widgetRegistry[payload.value.widget.type] : null,
)

const log = (message: string) => {
  void invoke('app_log', { message: `widget ${props.id}: ${message}` }).catch(() => {})
}

onMounted(async () => {
  log('mounted')
  try {
    const state = await invoke<WidgetSyncPayload | null>('get_widget_state', { id: props.id })
    if (state) {
      payload.value = state
      locked.value = state.locked
      log(`state loaded type=${state.widget.type} locked=${state.locked}`)
    } else {
      error.value = '挂件不存在或已被删除'
      log('state missing')
    }
  } catch (err) {
    error.value = String(err)
    log(`get state failed: ${String(err)}`)
  }

  unlisteners.push(
    await listen<WidgetSyncPayload>('widget://sync', (event) => {
      if (event.payload.widget.id === props.id) {
        payload.value = event.payload
        locked.value = event.payload.locked
      }
    }),
  )
  unlisteners.push(
    await listen<boolean>('ui://locked', (event) => {
      locked.value = event.payload
    }),
  )

  try {
    platform.value = await invoke<string>('get_platform')
  } catch {
    platform.value = ''
  }

  await nextTick()
  try {
    await appWindow.show()
    log('shown')
  } catch (err) {
    log(`show failed: ${String(err)}`)
    console.warn('显示挂件窗口失败', err)
  }

  if (locked.value) {
    // 窗口刚显示，重新计算一次 Linux 输入区域（解锁热区）。
    try {
      await invoke('set_locked', { locked: true })
      log('lock reapplied')
    } catch (err) {
      log(`reapply lock failed: ${String(err)}`)
      console.warn(err)
    }
  }
})

onUnmounted(() => {
  unlisteners.forEach((unlisten) => unlisten())
})

async function openManager() {
  try {
    await invoke('open_manager_for', { id: props.id })
  } catch (err) {
    console.warn(err)
  }
}

async function lockAll() {
  try {
    await invoke('set_locked', { locked: true })
  } catch (err) {
    console.warn(err)
  }
}

async function unlockAll() {
  try {
    await invoke('set_locked', { locked: false })
  } catch (err) {
    console.warn(err)
  }
}

async function startResize(event: MouseEvent) {
  event.preventDefault()
  try {
    await appWindow.startResizeDragging('SouthEast')
  } catch (err) {
    console.warn('调整窗口大小失败', err)
  }
}
</script>

<template>
  <div
    class="widget-window"
    :class="{ locked }"
    :style="{ '--panel-opacity': String(payload?.opacity ?? 0.82) }"
  >
    <template v-if="payload && definition">
      <header v-if="!locked" class="widget-head" data-tauri-drag-region>
        <span class="widget-drag" data-tauri-drag-region>⠿</span>
        <span class="widget-name" data-tauri-drag-region>{{ definition.name }}</span>
        <button class="icon-btn" title="打开管理面板" @click="openManager">⚙</button>
        <button class="icon-btn" title="锁定全部挂件" @click="lockAll">🔒</button>
      </header>

      <main class="widget-body">
        <component
          :is="definition.component"
          :options="payload.widget.options"
          :widget-id="payload.widget.id"
        />
      </main>

      <div v-if="!locked" class="resize-grip" title="拖动调整大小" @mousedown="startResize" />

      <div
        v-if="locked && platform === 'linux'"
        class="lock-hint"
        title="点击解锁（Linux 解锁热区）"
        @click="unlockAll"
      >
        🔒
      </div>
    </template>

    <div v-else class="widget-error">{{ error || '加载中…' }}</div>
  </div>
</template>

<style scoped>
.widget-window {
  position: relative;
  height: 100vh;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  border-radius: 13px;
  border: 1px solid rgba(255, 255, 255, 0.1);
  background: rgba(12, 16, 26, var(--panel-opacity, 0.82));
  color: #e6edf7;
}

.widget-window.locked {
  border-color: rgba(255, 255, 255, 0.06);
  border-radius: 14px;
}

.widget-head {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 27px;
  padding: 0 4px 0 9px;
  flex: 0 0 auto;
  background: rgba(255, 255, 255, 0.035);
  border-bottom: 1px solid rgba(255, 255, 255, 0.06);
  cursor: grab;
}

.widget-head:active {
  cursor: grabbing;
}

.widget-drag {
  font-size: 10px;
  color: rgba(200, 214, 234, 0.35);
}

.widget-name {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  letter-spacing: 0.05em;
  color: rgba(214, 226, 244, 0.6);
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.icon-btn {
  width: 22px;
  height: 22px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: rgba(226, 236, 250, 0.55);
  font-size: 11px;
  cursor: pointer;
}

.icon-btn:hover {
  background: rgba(255, 255, 255, 0.1);
  color: #ffffff;
}

.widget-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 9px 11px;
}

.widget-body::-webkit-scrollbar {
  width: 5px;
}

.widget-body::-webkit-scrollbar-thumb {
  background: rgba(255, 255, 255, 0.16);
  border-radius: 999px;
}

.resize-grip {
  position: absolute;
  right: 2px;
  bottom: 2px;
  width: 13px;
  height: 13px;
  cursor: nwse-resize;
  background: linear-gradient(
    135deg,
    transparent 42%,
    rgba(255, 255, 255, 0.3) 42%,
    rgba(255, 255, 255, 0.3) 54%,
    transparent 54%,
    transparent 68%,
    rgba(255, 255, 255, 0.22) 68%,
    rgba(255, 255, 255, 0.22) 80%,
    transparent 80%
  );
}

.lock-hint {
  position: absolute;
  top: 0;
  right: 0;
  width: 24px;
  height: 24px;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 0 13px 0 9px;
  background: transparent;
  font-size: 9px;
  opacity: 0.15;
  cursor: pointer;
  transition: opacity 0.15s ease;
}

.lock-hint:hover {
  opacity: 0.9;
  background: rgba(79, 140, 255, 0.14);
}

.widget-error {
  margin: auto;
  padding: 12px;
  font-size: 11px;
  color: rgba(255, 155, 155, 0.9);
  text-align: center;
}
</style>
