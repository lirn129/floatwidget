use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use sqlx::{
    mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlRow},
    postgres::{PgConnectOptions, PgPoolOptions, PgRow},
    sqlite::{SqliteConnectOptions, SqlitePoolOptions, SqliteRow},
    Column, Row,
};
use sysinfo::{Networks, System};
use tauri::{
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};

/// 全局 UI 状态：锁定 = 所有挂件窗口鼠标穿透。
#[derive(Default)]
struct UiState {
    locked: AtomicBool,
    edit_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    hotkey: Mutex<Option<String>>,
}

/// 挂件运行时配置：由管理窗口通过 `sync_widgets` 推送。
#[derive(Default)]
struct WidgetState {
    runtimes: Mutex<HashMap<String, WidgetRuntime>>,
    opacity: Mutex<f64>,
}

impl WidgetState {
    fn new() -> Self {
        Self {
            runtimes: Mutex::new(HashMap::new()),
            opacity: Mutex::new(0.82),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WidgetRuntime {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    options: serde_json::Value,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowGeometry {
    x: i32,
    y: i32,
    width: f64,
    height: f64,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WidgetSpec {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    enabled: bool,
    #[serde(default)]
    options: serde_json::Value,
    #[serde(default)]
    window: Option<WindowGeometry>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WidgetSyncPayload {
    widget: WidgetRuntime,
    opacity: f64,
    locked: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct LayoutMoved {
    id: String,
    x: i32,
    y: i32,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct LayoutResized {
    id: String,
    width: f64,
    height: f64,
}

struct MetricsState {
    system: Mutex<System>,
    networks: Mutex<Networks>,
    sample: Mutex<NetSample>,
}

struct NetSample {
    at: Instant,
    rx: u64,
    tx: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Metrics {
    cpu_usage: f32,
    cpu_count: usize,
    mem_used: u64,
    mem_total: u64,
    swap_used: u64,
    swap_total: u64,
    rx_bps: f64,
    tx_bps: f64,
    rx_total: u64,
    tx_total: u64,
    uptime: u64,
    host_name: String,
    os_version: String,
}

impl MetricsState {
    fn new() -> Self {
        let mut system = System::new_all();
        system.refresh_cpu_usage();

        let mut networks = Networks::new_with_refreshed_list();
        networks.refresh(true);
        let (rx, tx) = network_totals(&networks);

        Self {
            system: Mutex::new(system),
            networks: Mutex::new(networks),
            sample: Mutex::new(NetSample {
                at: Instant::now(),
                rx,
                tx,
            }),
        }
    }
}

fn network_totals(networks: &Networks) -> (u64, u64) {
    networks
        .iter()
        .fold((0u64, 0u64), |(rx, tx), (_, data)| {
            (rx + data.total_received(), tx + data.total_transmitted())
        })
}

struct NetState {
    client: reqwest::Client,
}

impl NetState {
    fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent(concat!("FloatWidget/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("failed to build http client");
        Self { client }
    }
}

const MAX_RESPONSE_BYTES: usize = 512 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeaderPair {
    name: String,
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HttpRequestConfig {
    url: String,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    headers: Vec<HeaderPair>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    timeout_ms: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HttpResponsePayload {
    status: u16,
    ok: bool,
    content_type: Option<String>,
    body: String,
    truncated: bool,
    elapsed_ms: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FeedEntryPayload {
    title: String,
    link: Option<String>,
    published: Option<String>,
    summary: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FeedPayload {
    title: String,
    items: Vec<FeedEntryPayload>,
}

fn validate_http_url(raw: &str) -> Result<reqwest::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL 不能为空".to_string());
    }
    let url = reqwest::Url::parse(trimmed).map_err(|err| format!("URL 无效：{err}"))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        other => Err(format!("不支持的协议：{other}（仅支持 http/https）")),
    }
}

fn friendly_reqwest_error(err: reqwest::Error) -> String {
    if err.is_timeout() {
        "请求超时".to_string()
    } else if err.is_connect() {
        format!("连接失败：{err}")
    } else {
        format!("请求失败：{err}")
    }
}

#[tauri::command]
async fn http_fetch(
    state: State<'_, NetState>,
    request: HttpRequestConfig,
) -> Result<HttpResponsePayload, String> {
    let url = validate_http_url(&request.url)?;
    let method = request
        .method
        .unwrap_or_else(|| "GET".to_string())
        .to_uppercase();

    let mut builder = match method.as_str() {
        "GET" => state.client.get(url),
        "POST" => state.client.post(url),
        "PUT" => state.client.put(url),
        "PATCH" => state.client.patch(url),
        "DELETE" => state.client.delete(url),
        other => return Err(format!("不支持的请求方法：{other}")),
    };

    let timeout = request.timeout_ms.unwrap_or(20_000).clamp(500, 60_000);
    builder = builder.timeout(Duration::from_millis(timeout));

    for header in request.headers {
        if header.name.trim().is_empty() {
            continue;
        }
        builder = builder.header(header.name.trim(), header.value);
    }

    if let Some(body) = request.body {
        if !body.is_empty() {
            builder = builder.body(body);
        }
    }

    let started = Instant::now();
    let mut response = builder.send().await.map_err(friendly_reqwest_error)?;
    let status = response.status();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_string());

    let mut bytes = Vec::new();
    let mut truncated = false;
    while let Some(chunk) = response.chunk().await.map_err(friendly_reqwest_error)? {
        if bytes.len() + chunk.len() > MAX_RESPONSE_BYTES {
            let remain = MAX_RESPONSE_BYTES.saturating_sub(bytes.len());
            bytes.extend_from_slice(&chunk[..remain]);
            truncated = true;
            break;
        }
        bytes.extend_from_slice(&chunk);
    }

    Ok(HttpResponsePayload {
        status: status.as_u16(),
        ok: status.is_success(),
        content_type,
        body: String::from_utf8_lossy(&bytes).into_owned(),
        truncated,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
async fn rss_fetch(state: State<'_, NetState>, url: String) -> Result<FeedPayload, String> {
    let url = validate_http_url(&url)?;
    let response = state
        .client
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(friendly_reqwest_error)?;

    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(friendly_reqwest_error)?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err("订阅内容超过 512KB".to_string());
    }

    let feed = feed_rs::parser::parse(&bytes[..])
        .map_err(|err| format!("解析订阅失败：{err}"))?;

    let title = feed
        .title
        .map(|text| text.content)
        .unwrap_or_else(|| "订阅".to_string());

    let items = feed
        .entries
        .into_iter()
        .take(50)
        .map(|entry| {
            let link = entry.links.first().map(|link| link.href.clone());
            let published = entry.published.or(entry.updated).map(|date| date.to_rfc3339());
            let summary = entry
                .summary
                .map(|text| truncate_text(&strip_html(&text.content), 240));
            FeedEntryPayload {
                title: entry
                    .title
                    .map(|text| text.content)
                    .unwrap_or_else(|| "(无标题)".to_string()),
                link,
                published,
                summary,
            }
        })
        .collect();

    Ok(FeedPayload { title, items })
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let parsed = validate_http_url(&url)?;
    open::that(parsed.as_str()).map_err(|err| format!("打开链接失败：{err}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PingPayload {
    ok: bool,
    latency_ms: Option<f64>,
    error: Option<String>,
}

/// 无需 root 权限的 TCP 探测：连接目标端口并统计耗时。
#[tauri::command]
async fn tcp_ping(host: String, port: u16, timeout_ms: u64) -> PingPayload {
    let host = host.trim();
    if host.is_empty() || host.chars().any(char::is_whitespace) {
        return PingPayload {
            ok: false,
            latency_ms: None,
            error: Some("主机地址无效".to_string()),
        };
    }

    let target = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };

    let started = Instant::now();
    let timeout = Duration::from_millis(timeout_ms.clamp(200, 10_000));
    match tokio::time::timeout(timeout, tokio::net::TcpStream::connect(&target)).await {
        Ok(Ok(stream)) => {
            drop(stream);
            let latency = (started.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
            PingPayload {
                ok: true,
                latency_ms: Some(latency),
                error: None,
            }
        }
        Ok(Err(err)) => PingPayload {
            ok: false,
            latency_ms: None,
            error: Some(err.to_string()),
        },
        Err(_) => PingPayload {
            ok: false,
            latency_ms: None,
            error: Some("连接超时".to_string()),
        },
    }
}

// ---------- 钥匙串 / 数据库 ----------

const KEYRING_SERVICE: &str = "com.lirn.floatwidget";

fn keyring_entry(account: &str) -> Result<keyring::Entry, String> {
    if !account.starts_with("db:") && !account.starts_with("ssh:") {
        return Err("无效的凭据标识".to_string());
    }
    keyring::Entry::new(KEYRING_SERVICE, account).map_err(|err| format!("系统钥匙串不可用：{err}"))
}

#[tauri::command]
fn secret_set(account: String, secret: String) -> Result<(), String> {
    keyring_entry(&account)?
        .set_password(&secret)
        .map_err(|err| format!("写入钥匙串失败：{err}"))
}

#[tauri::command]
fn secret_delete(account: String) -> Result<(), String> {
    match keyring_entry(&account)?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(format!("删除钥匙串条目失败：{err}")),
    }
}

#[tauri::command]
fn secret_has(account: String) -> bool {
    keyring_entry(&account)
        .and_then(|entry| {
            entry
                .get_password()
                .map(|_| ())
                .map_err(|err| err.to_string())
        })
        .is_ok()
}

async fn read_secret(account: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let entry = keyring_entry(&account)?;
        match entry.get_password() {
            Ok(secret) => Ok(secret),
            Err(keyring::Error::NoEntry) => Err("尚未保存密码，请在管理面板里设置".to_string()),
            Err(err) => Err(format!("读取钥匙串失败：{err}")),
        }
    })
    .await
    .map_err(|err| format!("钥匙串任务失败：{err}"))?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DbConfig {
    driver: String,
    #[serde(default)]
    host: String,
    #[serde(default)]
    port: u16,
    #[serde(default)]
    database: String,
    #[serde(default)]
    username: String,
    query: String,
    #[serde(default = "default_row_limit")]
    limit: u32,
}

fn default_row_limit() -> u32 {
    10
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DbResult {
    columns: Vec<String>,
    rows: Vec<Vec<serde_json::Value>>,
    truncated: bool,
    elapsed_ms: u64,
}

struct RawQueryResult {
    columns: Vec<String>,
    rows: Vec<Vec<serde_json::Value>>,
    truncated: bool,
}

fn validate_read_only_query(query: &str) -> Result<(), String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Err("SQL 不能为空".to_string());
    }
    let first = trimmed
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_start_matches('(')
        .to_lowercase();
    if !matches!(
        first.as_str(),
        "select" | "with" | "show" | "explain" | "pragma" | "values" | "table"
    ) {
        return Err("只允许只读查询（SELECT / WITH / SHOW / EXPLAIN / PRAGMA）".to_string());
    }
    if let Some((_, rest)) = trimmed.split_once(';') {
        if !rest.trim().is_empty() {
            return Err("只支持单条查询".to_string());
        }
    }
    Ok(())
}

macro_rules! decode_json {
    ($row:expr, $index:expr, $ty:ty) => {
        if let Ok(value) = $row.try_get::<$ty, _>($index) {
            return serde_json::to_value(value).unwrap_or(serde_json::Value::Null);
        }
    };
}

macro_rules! decode_text {
    ($row:expr, $index:expr, $ty:ty) => {
        if let Ok(value) = $row.try_get::<$ty, _>($index) {
            return serde_json::Value::String(value.to_string());
        }
    };
}

macro_rules! decode_common {
    ($row:expr, $index:expr) => {
        decode_json!($row, $index, i64);
        decode_json!($row, $index, i32);
        decode_json!($row, $index, i16);
        decode_json!($row, $index, i8);
        decode_json!($row, $index, f64);
        decode_json!($row, $index, f32);
        decode_json!($row, $index, bool);
        decode_json!($row, $index, serde_json::Value);
        decode_text!($row, $index, sqlx::types::chrono::NaiveDate);
        decode_text!($row, $index, sqlx::types::chrono::NaiveTime);
        decode_text!($row, $index, sqlx::types::chrono::NaiveDateTime);
        decode_text!(
            $row,
            $index,
            sqlx::types::chrono::DateTime<sqlx::types::chrono::Utc>
        );
        decode_json!($row, $index, String);
    };
}

fn pg_cell(row: &PgRow, index: usize) -> serde_json::Value {
    use sqlx::{Row, ValueRef};
    if row
        .try_get_raw(index)
        .map(|value| value.is_null())
        .unwrap_or(false)
    {
        return serde_json::Value::Null;
    }
    decode_text!(row, index, sqlx::types::BigDecimal);
    decode_common!(row, index);
    if let Ok(bytes) = row.try_get::<Vec<u8>, _>(index) {
        return serde_json::Value::String(format!("<{} bytes>", bytes.len()));
    }
    serde_json::Value::Null
}

fn mysql_cell(row: &MySqlRow, index: usize) -> serde_json::Value {
    use sqlx::{Row, ValueRef};
    if row
        .try_get_raw(index)
        .map(|value| value.is_null())
        .unwrap_or(false)
    {
        return serde_json::Value::Null;
    }
    decode_text!(row, index, sqlx::types::BigDecimal);
    decode_json!(row, index, u32);
    decode_json!(row, index, u64);
    decode_common!(row, index);
    if let Ok(bytes) = row.try_get::<Vec<u8>, _>(index) {
        return serde_json::Value::String(format!("<{} bytes>", bytes.len()));
    }
    serde_json::Value::Null
}

fn sqlite_cell(row: &SqliteRow, index: usize) -> serde_json::Value {
    use sqlx::{Row, ValueRef};
    if row
        .try_get_raw(index)
        .map(|value| value.is_null())
        .unwrap_or(false)
    {
        return serde_json::Value::Null;
    }
    decode_common!(row, index);
    if let Ok(bytes) = row.try_get::<Vec<u8>, _>(index) {
        return serde_json::Value::String(format!("<{} bytes>", bytes.len()));
    }
    serde_json::Value::Null
}

async fn run_postgres(config: &DbConfig, id: &str, limit: u32) -> Result<RawQueryResult, String> {
    let password = read_secret(format!("db:{id}")).await?;
    let options = PgConnectOptions::new()
        .host(config.host.trim())
        .port(if config.port == 0 { 5432 } else { config.port })
        .username(config.username.trim())
        .password(&password)
        .database(config.database.trim())
        .options([
            ("default_transaction_read_only", "on"),
            ("statement_timeout", "20s"),
        ]);

    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await
        .map_err(|err| format!("连接 PostgreSQL 失败：{err}"))?;

    let outcome = tokio::time::timeout(Duration::from_secs(20), async {
        let mut stream = sqlx::query(&config.query).fetch(&pool);
        let mut columns = Vec::new();
        let mut rows: Vec<Vec<serde_json::Value>> = Vec::new();
        let mut truncated = false;

        while let Some(row) = stream
            .try_next()
            .await
            .map_err(|err| format!("查询失败：{err}"))?
        {
            if columns.is_empty() {
                columns = row
                    .columns()
                    .iter()
                    .map(|column| column.name().to_string())
                    .collect();
            }
            if rows.len() >= limit as usize {
                truncated = true;
                break;
            }
            rows.push((0..columns.len()).map(|index| pg_cell(&row, index)).collect());
        }

        Ok::<_, String>(RawQueryResult {
            columns,
            rows,
            truncated,
        })
    })
    .await;

    pool.close().await;

    match outcome {
        Ok(result) => result,
        Err(_) => Err("查询超时（20s）".to_string()),
    }
}

async fn run_mysql(config: &DbConfig, id: &str, limit: u32) -> Result<RawQueryResult, String> {
    let password = read_secret(format!("db:{id}")).await?;
    let options = MySqlConnectOptions::new()
        .host(config.host.trim())
        .port(if config.port == 0 { 3306 } else { config.port })
        .username(config.username.trim())
        .password(&password)
        .database(config.database.trim());

    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options)
        .await
        .map_err(|err| format!("连接 MySQL 失败：{err}"))?;

    // 尽力把会话设为只读；老版本 MySQL 不支持时忽略。
    let _ = sqlx::query("SET SESSION TRANSACTION READ ONLY")
        .execute(&pool)
        .await;

    let outcome = tokio::time::timeout(Duration::from_secs(20), async {
        let mut stream = sqlx::query(&config.query).fetch(&pool);
        let mut columns = Vec::new();
        let mut rows: Vec<Vec<serde_json::Value>> = Vec::new();
        let mut truncated = false;

        while let Some(row) = stream
            .try_next()
            .await
            .map_err(|err| format!("查询失败：{err}"))?
        {
            if columns.is_empty() {
                columns = row
                    .columns()
                    .iter()
                    .map(|column| column.name().to_string())
                    .collect();
            }
            if rows.len() >= limit as usize {
                truncated = true;
                break;
            }
            rows.push((0..columns.len()).map(|index| mysql_cell(&row, index)).collect());
        }

        Ok::<_, String>(RawQueryResult {
            columns,
            rows,
            truncated,
        })
    })
    .await;

    pool.close().await;

    match outcome {
        Ok(result) => result,
        Err(_) => Err("查询超时（20s）".to_string()),
    }
}

async fn run_sqlite(config: &DbConfig, limit: u32) -> Result<RawQueryResult, String> {
    let path = config.database.trim();
    if path.is_empty() {
        return Err("SQLite 文件路径不能为空".to_string());
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .create_if_missing(false);

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|err| format!("打开 SQLite 失败：{err}"))?;

    let outcome = tokio::time::timeout(Duration::from_secs(20), async {
        let mut stream = sqlx::query(&config.query).fetch(&pool);
        let mut columns = Vec::new();
        let mut rows: Vec<Vec<serde_json::Value>> = Vec::new();
        let mut truncated = false;

        while let Some(row) = stream
            .try_next()
            .await
            .map_err(|err| format!("查询失败：{err}"))?
        {
            if columns.is_empty() {
                columns = row
                    .columns()
                    .iter()
                    .map(|column| column.name().to_string())
                    .collect();
            }
            if rows.len() >= limit as usize {
                truncated = true;
                break;
            }
            rows.push((0..columns.len()).map(|index| sqlite_cell(&row, index)).collect());
        }

        Ok::<_, String>(RawQueryResult {
            columns,
            rows,
            truncated,
        })
    })
    .await;

    pool.close().await;

    match outcome {
        Ok(result) => result,
        Err(_) => Err("查询超时（20s）".to_string()),
    }
}

#[tauri::command]
async fn db_query(id: String, config: DbConfig) -> Result<DbResult, String> {
    validate_read_only_query(&config.query)?;
    let limit = config.limit.clamp(1, 200);
    let started = Instant::now();

    let raw = match config.driver.as_str() {
        "postgres" => run_postgres(&config, &id, limit).await?,
        "mysql" => run_mysql(&config, &id, limit).await?,
        "sqlite" => run_sqlite(&config, limit).await?,
        other => return Err(format!("不支持的数据库类型：{other}")),
    };

    Ok(DbResult {
        columns: raw.columns,
        rows: raw.rows,
        truncated: raw.truncated,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

// ---------- SSH 健康探测 ----------

struct SshHandler;

impl russh::client::Handler for SshHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // 内网工具：暂不校验主机指纹。生产环境建议改为固定指纹校验。
        Ok(true)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SshConfig {
    host: String,
    #[serde(default)]
    port: u16,
    #[serde(default)]
    username: String,
    command: String,
    #[serde(default = "default_ssh_timeout")]
    timeout_ms: u64,
}

fn default_ssh_timeout() -> u64 {
    15_000
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SshResult {
    ok: bool,
    exit_code: Option<u32>,
    stdout: String,
    stderr: String,
    elapsed_ms: u64,
    error: Option<String>,
}

const MAX_SSH_OUTPUT: usize = 128 * 1024;

#[tauri::command]
async fn ssh_exec(id: String, config: SshConfig) -> Result<SshResult, String> {
    let host = config.host.trim().to_string();
    if host.is_empty() {
        return Err("SSH 主机不能为空".to_string());
    }
    if config.command.trim().is_empty() {
        return Err("SSH 命令不能为空".to_string());
    }
    let port = if config.port == 0 { 22 } else { config.port };
    let password = read_secret(format!("ssh:{id}")).await?;
    let started = Instant::now();
    let timeout = Duration::from_millis(config.timeout_ms.clamp(2_000, 60_000));

    let outcome = tokio::time::timeout(timeout, async move {
        let ssh_config = std::sync::Arc::new(russh::client::Config::default());
        let mut session = russh::client::connect(ssh_config, (host.as_str(), port), SshHandler)
            .await
            .map_err(|err| format!("SSH 连接失败：{err}"))?;

        let auth = session
            .authenticate_password(config.username.trim(), password)
            .await
            .map_err(|err| format!("SSH 认证失败：{err}"))?;
        if !auth.success() {
            return Err("SSH 用户名或密码错误".to_string());
        }

        let mut channel = session
            .channel_open_session()
            .await
            .map_err(|err| format!("打开 SSH 会话失败：{err}"))?;
        channel
            .exec(true, config.command.as_str())
            .await
            .map_err(|err| format!("执行 SSH 命令失败：{err}"))?;

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut exit_code = None;

        while let Some(msg) = channel.wait().await {
            match msg {
                russh::ChannelMsg::Data { data } => {
                    if stdout.len() < MAX_SSH_OUTPUT {
                        stdout.extend_from_slice(&data);
                    }
                }
                russh::ChannelMsg::ExtendedData { data, .. } => {
                    if stderr.len() < MAX_SSH_OUTPUT {
                        stderr.extend_from_slice(&data);
                    }
                }
                russh::ChannelMsg::ExitStatus { exit_status } => {
                    exit_code = Some(exit_status);
                }
                _ => {}
            }
        }

        let _ = session
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;

        Ok::<_, String>((exit_code, stdout, stderr))
    })
    .await;

    let elapsed_ms = started.elapsed().as_millis() as u64;

    match outcome {
        Ok(Ok((exit_code, stdout, stderr))) => Ok(SshResult {
            ok: exit_code.map(|code| code == 0).unwrap_or(true),
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            elapsed_ms,
            error: None,
        }),
        Ok(Err(err)) => Err(err),
        Err(_) => Err("SSH 执行超时".to_string()),
    }
}

fn strip_html(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => output.push(ch),
            _ => {}
        }
    }
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_text(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut output: String = input.chars().take(max_chars).collect();
    output.push('…');
    output
}

// ---------- 启动诊断 ----------

fn log_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("com.lirn.floatwidget"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("com.lirn.floatwidget"));
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(data) = std::env::var_os("XDG_DATA_HOME") {
            dirs.push(PathBuf::from(data).join("com.lirn.floatwidget"));
        } else if let Some(home) = std::env::var_os("HOME") {
            dirs.push(
                PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("com.lirn.floatwidget"),
            );
        }
    }
    dirs.push(std::env::temp_dir().join("FloatWidget"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
        }
    }

    dirs.sort();
    dirs.dedup();
    dirs
}

fn write_log_named(name: &str, message: &str) {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    for dir in log_dirs() {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(name))
        {
            let _ = writeln!(file, "[{timestamp}] {message}");
        }
    }
}

fn write_log(message: &str) {
    write_log_named("startup.log", message);
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        write_log_named("panic.log", &format!("PANIC: {info}"));
        default_hook(info);
    }));
}

fn log_line(_app: &AppHandle, message: &str) {
    write_log(message);
}

#[tauri::command]
fn app_log(app: AppHandle, message: String) {
    log_line(&app, &format!("ui: {message}"));
}

// ---------- 窗口 / 挂件管理 ----------

fn widget_label(id: &str) -> String {
    format!("widget-{id}")
}

fn widget_scale(win: &WebviewWindow) -> f64 {
    win.scale_factor().unwrap_or(1.0)
}

fn apply_geometry(win: &WebviewWindow, geometry: &WindowGeometry) {
    let _ = win.set_size(LogicalSize::new(
        geometry.width.max(140.0),
        geometry.height.max(90.0),
    ));
    let _ = win.set_position(LogicalPosition::new(geometry.x as f64, geometry.y as f64));
}

fn create_widget_window(app: &AppHandle, spec: &WidgetSpec) -> Result<WebviewWindow, String> {
    let geometry = spec
        .window
        .clone()
        .unwrap_or_else(|| default_geometry(&spec.kind));
    let label = widget_label(&spec.id);

    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title(widget_title(&spec.kind))
        .inner_size(geometry.width, geometry.height)
        .position(geometry.x as f64, geometry.y as f64)
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .resizable(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|err| format!("创建挂件窗口失败：{err}"))?;

    apply_geometry(&win, &geometry);

    let handle = app.clone();
    let id = spec.id.clone();
    let event_win = win.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Moved(position) => {
            let logical = position.to_logical::<f64>(widget_scale(&event_win));
            let _ = handle.emit_to(
                "manager",
                "layout://moved",
                LayoutMoved {
                    id: id.clone(),
                    x: logical.x.round() as i32,
                    y: logical.y.round() as i32,
                },
            );
        }
        WindowEvent::Resized(size) => {
            let logical = size.to_logical::<f64>(widget_scale(&event_win));
            let _ = handle.emit_to(
                "manager",
                "layout://resized",
                LayoutResized {
                    id: id.clone(),
                    width: (logical.width * 10.0).round() / 10.0,
                    height: (logical.height * 10.0).round() / 10.0,
                },
            );
        }
        _ => {}
    });

    Ok(win)
}

fn widget_title(kind: &str) -> &'static str {
    match kind {
        "clock" => "日期时间",
        "countdown" => "倒计时",
        "sysinfo" => "系统监控",
        "http" => "HTTP 请求",
        "rss" => "RSS 订阅",
        "ping" => "Ping",
        "database" => "数据库",
        "server" => "服务器健康",
        _ => "浮窗",
    }
}

fn default_geometry(kind: &str) -> WindowGeometry {
    let (width, height) = match kind {
        "clock" => (230.0, 110.0),
        "countdown" => (260.0, 140.0),
        "sysinfo" => (260.0, 190.0),
        "http" => (300.0, 170.0),
        "rss" => (320.0, 260.0),
        "ping" => (280.0, 150.0),
        "database" => (460.0, 320.0),
        "server" => (360.0, 250.0),
        _ => (260.0, 160.0),
    };
    WindowGeometry {
        x: 120,
        y: 120,
        width,
        height,
    }
}

/// 挂件窗口统一同步：创建/关闭窗口、更新配置、广播 payload。
#[tauri::command]
fn sync_widgets(
    app: AppHandle,
    widget_state: State<'_, WidgetState>,
    ui_state: State<'_, UiState>,
    widgets: Vec<WidgetSpec>,
    opacity: f64,
    locked: bool,
    apply_geometry_flag: bool,
) -> Result<(), String> {
    let mut runtimes = HashMap::new();
    for spec in &widgets {
        if spec.enabled {
            runtimes.insert(
                spec.id.clone(),
                WidgetRuntime {
                    id: spec.id.clone(),
                    kind: spec.kind.clone(),
                    options: spec.options.clone(),
                },
            );
        }
    }
    *widget_state.runtimes.lock().unwrap() = runtimes;
    *widget_state.opacity.lock().unwrap() = opacity.clamp(0.2, 1.0);

    log_line(
        &app,
        &format!(
            "sync_widgets: total={} enabled={} apply_geometry={}",
            widgets.len(),
            widgets.iter().filter(|spec| spec.enabled).count(),
            apply_geometry_flag
        ),
    );

    let mut keep = HashSet::new();
    for spec in widgets.iter().filter(|spec| spec.enabled) {
        let label = widget_label(&spec.id);
        keep.insert(label.clone());

        match app.get_webview_window(&label) {
            Some(win) => {
                if apply_geometry_flag {
                    if let Some(geometry) = &spec.window {
                        apply_geometry(&win, geometry);
                    }
                }
            }
            None => {
                log_line(&app, &format!("sync_widgets: creating {label}"));
                match create_widget_window(&app, spec) {
                    Ok(_) => log_line(&app, &format!("sync_widgets: created {label}")),
                    Err(err) => {
                        log_line(&app, &format!("sync_widgets: create {label} failed: {err}"));
                        return Err(err);
                    }
                }
            }
        }
    }

    for (label, win) in app.webview_windows() {
        if label.starts_with("widget-") && !keep.contains(&label) {
            let _ = win.close();
        }
    }

    let payloads: Vec<(String, WidgetSyncPayload)> = {
        let runtimes = widget_state.runtimes.lock().unwrap();
        let opacity = *widget_state.opacity.lock().unwrap();
        let is_locked = ui_state.locked.load(Ordering::Relaxed);
        widgets
            .iter()
            .filter(|spec| spec.enabled)
            .filter_map(|spec| {
                runtimes.get(&spec.id).map(|runtime| {
                    (
                        widget_label(&spec.id),
                        WidgetSyncPayload {
                            widget: runtime.clone(),
                            opacity,
                            locked: is_locked,
                        },
                    )
                })
            })
            .collect()
    };

    for (label, payload) in payloads {
        let _ = app.emit_to(label.as_str(), "widget://sync", payload);
    }

    log_line(&app, "sync_widgets: done");
    apply_lock(&app, locked);
    Ok(())
}

#[tauri::command]
fn get_widget_state(
    widget_state: State<'_, WidgetState>,
    ui_state: State<'_, UiState>,
    id: String,
) -> Option<WidgetSyncPayload> {
    let runtime = widget_state
        .runtimes
        .lock()
        .unwrap()
        .get(&id)
        .cloned()?;
    Some(WidgetSyncPayload {
        widget: runtime,
        opacity: *widget_state.opacity.lock().unwrap(),
        locked: ui_state.locked.load(Ordering::Relaxed),
    })
}

fn set_widgets_on_top(app: &AppHandle, on_top: bool) {
    for (label, win) in app.webview_windows() {
        if label.starts_with("widget-") {
            let _ = win.set_always_on_top(on_top);
        }
    }
}

fn show_manager(app: &AppHandle) {
    log_line(app, "show_manager: called");
    // 管理面板打开时让挂件回到普通层级，避免置顶挂件盖住设置界面。
    set_widgets_on_top(app, false);
    if let Some(win) = app.get_webview_window("manager") {
        match win.show() {
            Ok(()) => log_line(app, "show_manager: shown"),
            Err(err) => log_line(app, &format!("show_manager: show failed: {err}")),
        }
        let _ = win.set_focus();
    } else {
        log_line(app, "show_manager: manager window missing");
    }
}

#[tauri::command]
fn open_manager(app: AppHandle) {
    show_manager(&app);
}

#[tauri::command]
fn hide_manager(app: AppHandle) {
    if let Some(win) = app.get_webview_window("manager") {
        let _ = win.hide();
    }
    set_widgets_on_top(&app, true);
}

#[tauri::command]
fn open_manager_for(app: AppHandle, id: String) {
    show_manager(&app);
    if let Some(win) = app.get_webview_window("manager") {
        let _ = win.emit("manager://select", id);
    }
}

#[tauri::command]
fn focus_widget(app: AppHandle, id: String) {
    if let Some(win) = app.get_webview_window(&widget_label(&id)) {
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// 设置锁定态：所有挂件窗口忽略鼠标事件（点得到桌面），管理窗口不受影响。
fn apply_lock(app: &AppHandle, locked: bool) {
    if let Some(state) = app.try_state::<UiState>() {
        state.locked.store(locked, Ordering::Relaxed);
    }

    #[cfg(not(target_os = "linux"))]
    {
        for (label, win) in app.webview_windows() {
            if !label.starts_with("widget-") {
                continue;
            }
            if let Err(err) = win.set_ignore_cursor_events(locked) {
                eprintln!("set_ignore_cursor_events({label}, {locked}) failed: {err}");
            }
        }
    }

    #[cfg(target_os = "linux")]
    apply_linux_click_through(app, locked);

    let _ = app.emit("ui://locked", locked);

    if let Some(state) = app.try_state::<UiState>() {
        if let Some(item) = state.edit_item.lock().unwrap().as_ref() {
            let _ = item.set_checked(!locked);
        }
    }
}

/// Linux：用 GDK 设置每个挂件窗口的输入区域。
/// 锁定后保留右上角 24x24 解锁热区，其余区域鼠标穿透。
#[cfg(target_os = "linux")]
fn apply_linux_click_through(app: &AppHandle, locked: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        use gtk::prelude::*;

        let labels: Vec<String> = handle
            .webview_windows()
            .keys()
            .filter(|label| label.starts_with("widget-"))
            .cloned()
            .collect();

        for label in labels {
            let Some(win) = handle.get_webview_window(&label) else {
                continue;
            };
            let Ok(gtk_win) = win.gtk_window() else {
                continue;
            };
            let Some(gdk_win) = gtk_win.window() else {
                continue;
            };

            let region = if locked {
                let size = 24i32.min(gdk_win.width().max(1));
                gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(
                    gdk_win.width().max(size) - size,
                    0,
                    size,
                    size,
                ))
            } else {
                gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(
                    0,
                    0,
                    gdk_win.width().max(1),
                    gdk_win.height().max(1),
                ))
            };
            gdk_win.input_shape_combine_region(&region, 0, 0);
        }
    });
}

fn toggle_lock(app: &AppHandle) {
    let current = app
        .try_state::<UiState>()
        .map(|state| state.locked.load(Ordering::Relaxed))
        .unwrap_or(false);
    apply_lock(app, !current);
}

#[tauri::command]
fn set_locked(app: AppHandle, locked: bool) {
    apply_lock(&app, locked);
}

#[tauri::command]
fn get_locked(state: State<'_, UiState>) -> bool {
    state.locked.load(Ordering::Relaxed)
}

#[tauri::command]
fn get_hotkey(state: State<'_, UiState>) -> Option<String> {
    state.hotkey.lock().unwrap().clone()
}

#[tauri::command]
fn get_platform() -> &'static str {
    std::env::consts::OS
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let manage = MenuItem::with_id(app, "manage", "管理面板", true, None::<&str>)?;
    let edit = CheckMenuItem::with_id(
        app,
        "edit_mode",
        "编辑模式（可拖动 / 设置）",
        true,
        false,
        None::<&str>,
    )?;
    if let Some(state) = app.try_state::<UiState>() {
        *state.edit_item.lock().unwrap() = Some(edit.clone());
    }
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let items: Vec<&dyn IsMenuItem<tauri::Wry>> = vec![&manage, &edit, &sep1, &quit, &sep2];
    let menu = Menu::with_items(app, &items)?;

    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .tooltip("浮窗");

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder
        .on_menu_event(|app, event| match event.id.as_ref() {
            "manage" => show_manager(app),
            "edit_mode" => toggle_lock(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_hook();
    write_log(&format!(
        "run: entered exe={:?}",
        std::env::current_exe()
    ));
    write_log(&format!(
        "run: appdata={:?} localappdata={:?} temp={:?}",
        std::env::var_os("APPDATA"),
        std::env::var_os("LOCALAPPDATA"),
        std::env::temp_dir()
    ));

    // Wayland 会话下优先走 XWayland：透明窗口与输入区域（鼠标穿透）才有稳定支持。
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("GDK_BACKEND").is_none()
            && std::env::var_os("DISPLAY").is_some()
            && std::env::var_os("WAYLAND_DISPLAY").is_some()
        {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }

    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_manager(app);
        }))
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle_lock(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_system_metrics,
            http_fetch,
            rss_fetch,
            open_url,
            tcp_ping,
            db_query,
            ssh_exec,
            secret_set,
            secret_delete,
            secret_has,
            sync_widgets,
            get_widget_state,
            open_manager,
            hide_manager,
            open_manager_for,
            focus_widget,
            set_locked,
            get_locked,
            get_hotkey,
            get_platform,
            app_log
        ])
        .setup(|app| {
            log_line(app.handle(), "setup: start");
            app.manage(UiState::default());
            app.manage(WidgetState::new());
            app.manage(MetricsState::new());
            app.manage(NetState::new());
            log_line(app.handle(), "setup: states ready");

            build_tray(app)?;
            log_line(app.handle(), "setup: tray ready");

            #[cfg(target_os = "windows")]
            {
                // Windows 上先强制显示管理窗口，避免前端/挂件初始化失败时完全看不到界面。
                log_line(app.handle(), "setup: windows show manager");
                show_manager(app.handle());
            }

            if let Some(win) = app.get_webview_window("manager") {
                let manager = win.clone();
                let handle = app.handle().clone();
                win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = manager.hide();
                        set_widgets_on_top(&handle, true);
                    }
                });
            }

            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // 全局快捷键切换编辑/锁定。依次尝试，避免与系统或其他软件冲突。
            use tauri_plugin_global_shortcut::GlobalShortcutExt;
            let candidates: [(&str, Shortcut); 4] = [
                (
                    "Ctrl+Alt+Shift+F",
                    Shortcut::new(
                        Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                        Code::KeyF,
                    ),
                ),
                (
                    "Ctrl+Alt+Shift+D",
                    Shortcut::new(
                        Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                        Code::KeyD,
                    ),
                ),
                (
                    "Ctrl+Alt+Shift+Space",
                    Shortcut::new(
                        Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                        Code::Space,
                    ),
                ),
                (
                    "Ctrl+Alt+Shift+W",
                    Shortcut::new(
                        Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                        Code::KeyW,
                    ),
                ),
            ];

            let mut registered = false;
            for (label, shortcut) in candidates {
                if app.global_shortcut().register(shortcut).is_ok() {
                    if let Some(state) = app.try_state::<UiState>() {
                        *state.hotkey.lock().unwrap() = Some(label.to_string());
                    }
                    eprintln!("registered global shortcut: {label}");
                    registered = true;
                    break;
                }
            }
            if !registered {
                eprintln!("所有候选快捷键都被占用，请使用托盘菜单切换编辑模式");
            }

            let watchdog = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(5));
                let any_visible = watchdog
                    .webview_windows()
                    .values()
                    .any(|win| win.is_visible().unwrap_or(false));
                log_line(&watchdog, &format!("watchdog: any_visible={any_visible}"));
                if !any_visible {
                    log_line(&watchdog, "watchdog: forcing manager show");
                    show_manager(&watchdog);
                }
            });

            log_line(app.handle(), "setup: done");
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(err) = result {
        write_log(&format!("run: exited with error: {err}"));
        panic!("error while running tauri application: {err}");
    }
    write_log("run: exited cleanly");
}

#[tauri::command]
fn get_system_metrics(state: State<'_, MetricsState>) -> Metrics {
    let mut system = state.system.lock().unwrap();
    system.refresh_cpu_usage();
    system.refresh_memory();

    let cpu_usage = system.global_cpu_usage();
    let cpu_count = system.cpus().len();
    let mem_used = system.used_memory();
    let mem_total = system.total_memory();
    let swap_used = system.used_swap();
    let swap_total = system.total_swap();
    drop(system);

    let mut networks = state.networks.lock().unwrap();
    networks.refresh(true);
    let (rx_total, tx_total) = network_totals(&networks);

    let mut sample = state.sample.lock().unwrap();
    let now = Instant::now();
    let elapsed = now.duration_since(sample.at).as_secs_f64().max(0.001);
    let rx_bps = rx_total.saturating_sub(sample.rx) as f64 / elapsed;
    let tx_bps = tx_total.saturating_sub(sample.tx) as f64 / elapsed;
    *sample = NetSample {
        at: now,
        rx: rx_total,
        tx: tx_total,
    };

    Metrics {
        cpu_usage,
        cpu_count,
        mem_used,
        mem_total,
        swap_used,
        swap_total,
        rx_bps,
        tx_bps,
        rx_total,
        tx_total,
        uptime: System::uptime(),
        host_name: System::host_name().unwrap_or_default(),
        os_version: System::long_os_version().unwrap_or_default(),
    }
}
