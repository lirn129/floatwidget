import { createApp } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import ManagerApp from './ManagerApp.vue'
import WidgetWindow from './WidgetWindow.vue'
import './styles.css'

function report(message: string) {
  void invoke('app_log', { message }).catch(() => {})
}

window.addEventListener('error', (event) => {
  report(`window error: ${event.message} @ ${event.filename}:${event.lineno}`)
})
window.addEventListener('unhandledrejection', (event) => {
  report(`unhandled rejection: ${String(event.reason)}`)
})

let label = 'manager'
try {
  label = getCurrentWindow().label
} catch {
  // 浏览器里直接预览时没有 Tauri 窗口对象
}
report(`boot: label=${label}`)

if (label.startsWith('widget-')) {
  createApp(WidgetWindow, { id: label.slice('widget-'.length) }).mount('#app')
} else {
  createApp(ManagerApp).mount('#app')
}
