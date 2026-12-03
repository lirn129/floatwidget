import { createApp } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import ManagerApp from './ManagerApp.vue'
import WidgetWindow from './WidgetWindow.vue'
import './styles.css'

let label = 'manager'
try {
  label = getCurrentWindow().label
} catch {
  // 浏览器里直接预览时没有 Tauri 窗口对象
}

if (label.startsWith('widget-')) {
  createApp(WidgetWindow, { id: label.slice('widget-'.length) }).mount('#app')
} else {
  createApp(ManagerApp).mount('#app')
}
