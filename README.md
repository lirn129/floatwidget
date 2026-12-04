# 浮窗 FloatWidget

跨平台桌面悬浮窗面板（Windows / Linux / macOS），Vue 3 + TypeScript + Vite + Tauri 2。

采用「管理窗口 + 每个挂件独立窗口」的结构：每个挂件都是一个透明、无边框、始终置顶的小窗口，可单独拖动、调整大小、记住位置；管理窗口负责增删挂件和修改配置。

## 已实现

### 窗口与布局

- 管理窗口（普通窗口，关闭时最小化到托盘）
- 每个挂件独立透明窗口，可自由摆放、拖动、右下角调整大小
- 位置 / 尺寸持久化到配置，重启后恢复
- 编辑模式 ↔ 锁定模式（所有挂件鼠标穿透，管理窗口不受影响）
- Linux 锁定后每个挂件右上角保留 24×24 解锁热区
- 单实例：重复启动只会唤起管理窗口
- 托盘菜单：管理面板 / 编辑模式 / 退出
- 全局快捷键默认 `Ctrl+Alt+Shift+F`，被占用时自动降级为 `D` / `Space` / `W`

### 挂件

| 挂件 | 能力 |
|---|---|
| 🕒 日期时间 | 本地时间、日期，可关秒数 |
| ⏳ 倒计时 | 自定义标题 / 目标时间，天时分秒 |
| 📈 系统监控 | CPU、内存、交换分区、上下行网速、主机名、运行时长 |
| 🌐 HTTP 请求 | GET/POST/PUT/PATCH/DELETE、Headers/Body、JSON 路径取多字段、自定义间隔 |
| 📡 RSS 订阅 | RSS/Atom、条数与间隔可调、点击条目打开系统浏览器 |
| 📶 Ping | TCP 连接延迟、丢包率、最近 20 次曲线，无需 root |
| 🗄️ 数据库 | PostgreSQL / MySQL / SQLite 只读查询，表格展示，密码存系统钥匙串 |
| 🖥️ 服务器健康 | HTTP 探针（状态码 / 延迟 / 可用率）或 SSH 命令输出 |

管理面板支持挂件启停、排序、定位窗口、单项恢复默认、全局不透明度、重置布局。

## 运行

```bash
npm install
npm run tauri dev      # 开发
npm run tauri build -- --bundles deb   # 只打 deb（Linux）
npm run tauri build    # 打包当前平台
```

Linux 建议 X11 会话；Wayland 会话下程序会自动改用 XWayland（`GDK_BACKEND=x11`），以保证透明窗口和鼠标穿透。强制原生 Wayland 可自行设置 `GDK_BACKEND=wayland`，但透明/置顶/穿透会受协议限制。

## 快捷键与托盘

- 切换编辑/锁定：界面底部或管理面板顶部会显示实际生效的快捷键
- 托盘图标：管理面板、编辑模式、退出
- 管理窗口右上角关闭按钮 = 最小化到托盘

## 配置与凭据

配置：Tauri Store 的 `settings.json`，位于应用配置目录：

| 平台 | 路径 |
|---|---|
| Windows | `%APPDATA%\com.lirn.floatwidget\settings.json` |
| macOS | `~/Library/Application Support/com.lirn.floatwidget/settings.json` |
| Linux | `~/.config/com.lirn.floatwidget/settings.json` |

数据库 / SSH 密码**不会写入配置文件**，而是存进系统钥匙串：

- 服务名：`com.lirn.floatwidget`
- 账号：`db:<挂件ID>`、`ssh:<挂件ID>`
- Linux 使用 Secret Service（GNOME Keyring / KWallet），Windows 使用 Credential Manager，macOS 使用 Keychain

删除挂件不会自动清除钥匙串条目；可在管理面板点「清除」，或用系统钥匙串工具手动删除。

## 安全说明

- 数据库只允许单条只读语句（`SELECT` / `WITH` / `SHOW` / `EXPLAIN` / `PRAGMA` / `VALUES`）
  - PostgreSQL 连接设置 `default_transaction_read_only=on` + `statement_timeout=20s`
  - SQLite 以 `read_only(true)` 打开
  - MySQL 尝试 `SET SESSION TRANSACTION READ ONLY`
  - 仍建议使用只读数据库账号
- 查询最多返回 200 行，响应内容上限 512KB
- SSH 目前使用密码认证，**未校验主机指纹**，建议仅在内网使用；后续可补 TOFU 指纹固定
- 所有 HTTP 请求只允许 http/https

## 目录结构

```
src/
  ManagerApp.vue           管理窗口：配置加载、窗口同步、布局持久化
  WidgetWindow.vue         单个挂件窗口外壳（拖动 / 缩放 / 锁定）
  components/ManagerPanel.vue   挂件列表与各挂件配置表单
  lib/config.ts            配置模型、默认值、尺寸、归一化、持久化
  lib/windows.ts           窗口同步 payload 类型
  lib/metrics.ts           系统指标共享轮询
  lib/http.ts              JSON 路径、Headers、相对时间
  widgets/
    registry.ts            挂件注册表
    ClockWidget.vue  CountdownWidget.vue  SysinfoWidget.vue
    HttpWidget.vue   RssWidget.vue        PingWidget.vue
    DatabaseWidget.vue   ServerWidget.vue
src-tauri/
  src/lib.rs               窗口/托盘/快捷键/锁定、系统指标、HTTP/RSS/Ping、数据库、SSH
  tauri.conf.json          管理窗口与打包配置
  capabilities/default.json
```

### 新增一个挂件

1. `src/lib/config.ts`：加入 `WIDGET_TYPES`、`WIDGET_SIZES`、`defaultOptions`；
2. `src/widgets/` 新建组件，接收 `options`（需要密码时再接收 `widgetId`）；
3. `src/widgets/registry.ts` 注册；
4. `src/components/ManagerPanel.vue` 增加配置表单；
5. 需要系统能力时，在 `src-tauri/src/lib.rs` 增加命令并注册到 `invoke_handler`。

## Windows 启动排查

从 0.2.3 起，Windows 启动时会先显示管理窗口，挂件同步成功后再自动隐藏，避免隐藏窗口中的 WebView2 不执行脚本导致“完全没窗口”。

启动日志会同时写到多个位置，任意一个存在即可：

- Windows：`%APPDATA%\com.lirn.floatwidget\startup.log`
- Windows：`%LOCALAPPDATA%\com.lirn.floatwidget\startup.log`
- Windows：`%TEMP%\FloatWidget\startup.log`
- Windows：exe 所在目录下的 `startup.log`
- Linux：`~/.local/share/com.lirn.floatwidget/startup.log` 或 `/tmp/FloatWidget/startup.log`

崩溃日志为同目录下的 `panic.log`。如果所有位置都没有日志，说明程序在进入 Rust `run()` 之前就没有执行，优先检查：

1. Windows 是否安装了 WebView2 Runtime
2. 是否被 SmartScreen / 杀毒软件拦截
3. exe 是否需要「右键 → 属性 → 解除锁定」

## 已知限制

- SSH 主机指纹未校验；数据库/SSH 暂不支持密钥文件与 OAuth
- 管理窗口打开时会临时取消挂件置顶，关闭后恢复
- macOS 对外分发需要 Developer ID 签名 + 公证；Windows 无签名会有 SmartScreen 提示
- AppImage 打包依赖 linuxdeploy/FUSE，部分环境可能失败；deb/rpm 正常
- 原生 Wayland 下透明/穿透/置顶受协议限制

## 后续规划

- SSH 主机指纹固定、密钥认证
- 邮件挂件（IMAP）
- 凭据统一管理界面、配置导入导出
- 开机自启、自动更新
- 挂件插件机制与主题市场
