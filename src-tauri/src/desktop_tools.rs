use crate::storage::ComputerUseSettings;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use tokio::sync::oneshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopPermissionStatus {
  pub screen_recording: bool,
  pub accessibility: bool,
  pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopControlProgress {
  pub active: bool,
  pub step: u8,
  pub max_steps: u8,
  pub action: String,
  pub target_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopToolRisk {
  ReadOnly,
  Gui,
  HighRisk,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DesktopToolOutput {
  pub text: String,
  pub screenshot_jpeg_b64: Option<String>,
  pub outbound_file: Option<(String, Option<String>)>,
}

static DESKTOP_STOP_FLAG: AtomicBool = AtomicBool::new(false);
static DESKTOP_APPROVAL_WAITERS: OnceLock<Mutex<HashMap<String, oneshot::Sender<String>>>> =
  OnceLock::new();

fn approval_waiters() -> &'static Mutex<HashMap<String, oneshot::Sender<String>>> {
  DESKTOP_APPROVAL_WAITERS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn reset_emergency_stop() {
  DESKTOP_STOP_FLAG.store(false, Ordering::SeqCst);
}

pub fn trigger_emergency_stop() {
  DESKTOP_STOP_FLAG.store(true, Ordering::SeqCst);
  cancel_all_pending_desktop_approvals();
}

pub fn is_emergency_stopped() -> bool {
  DESKTOP_STOP_FLAG.load(Ordering::SeqCst)
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn register_approval_waiter(approval_id: String) -> oneshot::Receiver<String> {
  let (tx, rx) = oneshot::channel();
  if let Ok(mut map) = approval_waiters().lock() {
    map.insert(approval_id, tx);
  }
  rx
}

pub fn resolve_pending_desktop_approval(approval_id: &str, decision: &str) -> bool {
  let sender = approval_waiters()
    .lock()
    .ok()
    .and_then(|mut map| map.remove(approval_id));
  if let Some(tx) = sender {
    let _ = tx.send(decision.to_string());
    true
  } else {
    false
  }
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(not(desktop), allow(dead_code))]
struct DesktopChatSession {
  step: u8,
  allow_gui: bool,
  allow_high_risk: bool,
}

static CHAT_DESKTOP_SESSIONS: OnceLock<Mutex<HashMap<String, DesktopChatSession>>> =
  OnceLock::new();
static GROUP_DESKTOP_FOLLOWUP_ATTACHMENTS: OnceLock<
  Mutex<HashMap<String, Vec<crate::protocol_client::DirectUploadAttachment>>>,
> = OnceLock::new();

fn chat_sessions() -> &'static Mutex<HashMap<String, DesktopChatSession>> {
  CHAT_DESKTOP_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn group_followup_attachments(
) -> &'static Mutex<HashMap<String, Vec<crate::protocol_client::DirectUploadAttachment>>> {
  GROUP_DESKTOP_FOLLOWUP_ATTACHMENTS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn reset_chat_desktop_session(chat_key: &str) {
  reset_emergency_stop();
  if let Ok(mut map) = chat_sessions().lock() {
    map.insert(chat_key.to_string(), DesktopChatSession::default());
  }
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn next_chat_desktop_step(chat_key: &str, max_steps: u8) -> Option<u8> {
  let mut map = chat_sessions().lock().ok()?;
  let entry = map.entry(chat_key.to_string()).or_default();
  if max_steps == 0 {
    entry.step = entry.step.saturating_add(1);
    return Some(entry.step);
  }
  let cap = max_steps.clamp(1, 100);
  if entry.step >= cap {
    return None;
  }
  entry.step += 1;
  Some(entry.step)
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn get_chat_desktop_session_allows(chat_key: &str) -> (bool, bool) {
  chat_sessions()
    .lock()
    .ok()
    .and_then(|map| map.get(chat_key).map(|s| (s.allow_gui, s.allow_high_risk)))
    .unwrap_or((false, false))
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn set_chat_desktop_session_allow(chat_key: &str, high_risk: bool) {
  if let Ok(mut map) = chat_sessions().lock() {
    let entry = map.entry(chat_key.to_string()).or_default();
    if high_risk {
      entry.allow_high_risk = true;
    } else {
      entry.allow_gui = true;
    }
  }
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn push_group_followup_attachments(
  msg_id: String,
  atts: Vec<crate::protocol_client::DirectUploadAttachment>,
) {
  if atts.is_empty() {
    return;
  }
  if let Ok(mut map) = group_followup_attachments().lock() {
    if map.len() > 64 {
      map.clear();
    }
    map.insert(msg_id, atts);
  }
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn take_group_followup_attachments(
  msg_id: &str,
) -> Vec<crate::protocol_client::DirectUploadAttachment> {
  group_followup_attachments()
    .lock()
    .ok()
    .and_then(|mut map| map.remove(msg_id))
    .unwrap_or_default()
}

#[derive(Debug, Clone)]
#[cfg_attr(not(desktop), allow(dead_code))]
pub struct ParsedDesktopAction {
  pub tool: String,
  pub args: Value,
  pub target: Option<String>,
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn build_desktop_control_prompt_with_hosts(
  _local_os: Option<&str>,
  _remote_hosts: &[(String, String, String)],
) -> String {
  // Family build: computer control is removed, so no control protocol
  // is advertised to models.
  String::new()
}

#[allow(dead_code)]
pub fn build_desktop_control_prompt() -> String {
  String::new()
}

#[cfg_attr(desktop, allow(dead_code))]
pub fn build_mobile_webview_desktop_bridge_js(
  _remote_hosts: &[(String, String, String)],
) -> String {
  // Family build: no desktop-control bridge is injected into webviews.
  String::new()
}

fn is_known_desktop_tool(name: &str) -> bool {
  matches!(
    name,
    "desktop_ui_tree"
      | "desktop_screenshot"
      | "desktop_mouse"
      | "desktop_keyboard"
      | "desktop_clipboard"
      | "desktop_open"
      | "desktop_file"
      | "desktop_send_file"
      | "desktop_shell"
      | "desktop_browser"
  )
}

fn push_parsed_desktop_value(val: Value, out: &mut Vec<ParsedDesktopAction>) {
  let items: Vec<Value> = match val {
    Value::Array(arr) => arr,
    other => vec![other],
  };
  for item in items {
    let tool = item
      .get("tool")
      .or_else(|| item.get("name"))
      .and_then(|v| v.as_str())
      .map(str::trim)
      .unwrap_or("")
      .to_string();
    if tool.is_empty() {
      continue;
    }
    let args = item
      .get("args")
      .or_else(|| item.get("arguments"))
      .cloned()
      .unwrap_or_else(|| json!({}));
    let target = item
      .get("target")
      .or_else(|| item.get("device"))
      .or_else(|| item.get("host"))
      .and_then(|v| v.as_str())
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(str::to_string);
    out.push(ParsedDesktopAction { tool, args, target });
    if out.len() >= 6 {
      break;
    }
  }
}

pub fn parse_desktop_action_json(raw_json: &str) -> Vec<ParsedDesktopAction> {
  let trimmed = raw_json.trim();
  if trimmed.is_empty() {
    return Vec::new();
  }
  let mut out = Vec::new();
  if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
    push_parsed_desktop_value(val, &mut out);
    return out;
  }
  for val in serde_json::Deserializer::from_str(trimmed)
    .into_iter::<Value>()
    .flatten()
  {
    push_parsed_desktop_value(val, &mut out);
    if out.len() >= 6 {
      break;
    }
  }
  out
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn parse_desktop_action_blocks(reply: &str) -> Vec<ParsedDesktopAction> {
  let mut out = Vec::new();
  let mut fallback = Vec::new();
  let mut rest = reply;
  while let Some(start_rel) = rest.find("```") {
    let after_ticks = &rest[start_rel + 3..];
    let Some(line_end_rel) = after_ticks.find('\n') else {
      break;
    };
    let tag = after_ticks[..line_end_rel].trim().to_ascii_lowercase();
    let is_explicit = tag == "diehao-desktop"
      || tag == "diehao_desktop"
      || tag.starts_with("diehao-desktop ")
      || tag.starts_with("diehao_desktop ");
    let is_generic_json = tag.is_empty() || tag == "json" || tag == "jsonc";
    let body = &after_ticks[line_end_rel + 1..];
    let (block_end, next_offset) =
      if let Some((line_start, line_end)) = crate::note_agent::find_closing_fence_line(body) {
        (line_start, line_end)
      } else if let Some(fallback_end) = body.find("```") {
        (fallback_end, fallback_end + 3)
      } else if is_explicit {
        (body.len(), body.len())
      } else {
        break;
      };
    let block_text = body[..block_end].trim();
    rest = &body[next_offset..];
    if block_text.is_empty() {
      continue;
    }
    if is_explicit {
      for act in parse_desktop_action_json(block_text) {
        out.push(act);
        if out.len() >= 6 {
          return out;
        }
      }
    } else if out.is_empty() && is_generic_json {
      let parsed = parse_desktop_action_json(block_text);
      if !parsed.is_empty() && parsed.iter().all(|a| is_known_desktop_tool(&a.tool)) {
        for act in parsed {
          fallback.push(act);
          if fallback.len() >= 6 {
            break;
          }
        }
      }
    }
  }
  if !out.is_empty() {
    out
  } else {
    fallback
  }
}

pub fn cancel_all_pending_desktop_approvals() {
  if let Ok(mut map) = approval_waiters().lock() {
    for (_, tx) in map.drain() {
      let _ = tx.send("deny".to_string());
    }
  }
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn desktop_tool_schemas() -> Vec<Value> {
  // Family build: no desktop tools are advertised.
  Vec::new()
}

pub fn detect_sensitive_file_path(path: &std::path::Path) -> Option<&'static str> {
  let components: Vec<String> = path
    .components()
    .filter_map(|c| c.as_os_str().to_str())
    .map(|s| s.to_ascii_lowercase())
    .collect();

  for seg in &components {
    match seg.as_str() {
      ".ssh" => return Some("SSH 密钥目录"),
      ".gnupg" => return Some("GPG 密钥目录"),
      ".aws" => return Some("AWS 凭据目录"),
      ".kube" => return Some("Kubernetes 配置目录"),
      ".azure" => return Some("Azure 凭据目录"),
      ".docker" => return Some("Docker 凭据目录"),
      "keychains" => return Some("系统钥匙串目录"),
      _ => {}
    }
  }

  let normalized = components.join("/");
  if normalized.ends_with("etc/shadow")
    || normalized.ends_with("etc/gshadow")
    || normalized.ends_with("etc/sudoers")
  {
    return Some("系统敏感权限文件");
  }

  if let Some(fname) = path
    .file_name()
    .and_then(|s| s.to_str())
    .map(|s| s.to_ascii_lowercase())
  {
    if matches!(
      fname.as_str(),
      "id_rsa"
        | "id_ed25519"
        | "id_ecdsa"
        | "id_dsa"
        | ".netrc"
        | ".npmrc"
        | ".pypirc"
        | ".git-credentials"
        | "credentials.json"
        | "login data"
        | "cookies"
    ) {
      return Some("敏感凭据或密钥文件");
    }
    if fname == ".env"
      || (fname.starts_with(".env.")
        && !matches!(
          fname.as_str(),
          ".env.example" | ".env.sample" | ".env.template"
        ))
    {
      return Some("环境变量密钥文件 (.env)");
    }
  }
  None
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn classify_tool_risk(name: &str, args: &Value) -> DesktopToolRisk {
  match name {
    "desktop_ui_tree"
    | "desktop_screenshot"
    | "desktop_browser" => DesktopToolRisk::ReadOnly,
    "desktop_send_file" => DesktopToolRisk::HighRisk,
    "desktop_clipboard" => {
      let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("read");
      if matches!(action, "write" | "write_image") {
        DesktopToolRisk::Gui
      } else {
        DesktopToolRisk::ReadOnly
      }
    }
    "desktop_file" => {
      if args.get("action").and_then(|v| v.as_str()) == Some("write") {
        DesktopToolRisk::HighRisk
      } else {
        DesktopToolRisk::ReadOnly
      }
    }
    "desktop_shell" => DesktopToolRisk::HighRisk,
    "desktop_mouse" | "desktop_keyboard" | "desktop_open" => DesktopToolRisk::Gui,
    _ => DesktopToolRisk::HighRisk,
  }
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn summarize_tool_call(name: &str, args: &Value) -> String {
  match name {
    "desktop_mouse" => {
      let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("click");
      let x = args.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
      let y = args.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
      format!("鼠标操作 {action} ({x:.0}, {y:.0})")
    }
    "desktop_keyboard" => {
      let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("type");
      if action == "hotkey" {
        let keys: Vec<&str> = args
          .get("keys")
          .and_then(|v| v.as_array())
          .map(|arr| arr.iter().filter_map(|k| k.as_str()).collect())
          .unwrap_or_default();
        format!("快捷键 {}", keys.join(" + "))
      } else {
        let text: String = args
          .get("text")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .chars()
          .take(40)
          .collect();
        format!("键盘输入「{text}」")
      }
    }
    "desktop_clipboard" => {
      let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("read");
      if action == "write_image" {
        let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
        format!("写入图片到剪贴板：{path}")
      } else if action == "write" {
        let text: String = args
          .get("text")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .chars()
          .take(40)
          .collect();
        format!("写入剪贴板「{text}」")
      } else {
        "读取剪贴板".to_string()
      }
    }
    "desktop_open" => {
      let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
      format!("打开应用/链接：{target}")
    }
    "desktop_file" => {
      let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("read");
      let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
      format!("文件操作 {action}：{path}")
    }
    "desktop_browser" => {
      let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("fetch");
      let detail = if action == "search" {
        args.get("query").and_then(|v| v.as_str()).unwrap_or("")
      } else {
        args.get("url").and_then(|v| v.as_str()).unwrap_or("")
      };
      format!("后台浏览 {action}：{detail}")
    }
    "desktop_shell" => {
      let cmd: String = args
        .get("command")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(120)
        .collect();
      format!("执行终端命令：\n{cmd}")
    }
    "desktop_ui_tree" => "读取前台控件树".to_string(),
    "desktop_screenshot" => "截取屏幕".to_string(),
    "desktop_send_file" => {
      let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
      format!("发送文件到当前聊天：{path}")
    }
    _ => format!("桌面工具 {name}"),
  }
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn normalized_to_screen_coord(norm: f64, origin: i32, size: u32) -> i32 {
  let clamped = norm.clamp(0.0, 1000.0) / 1000.0;
  let span = size.saturating_sub(1) as f64;
  origin.saturating_add((clamped * span).round() as i32)
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub fn evaluate_app_guard(
  app_name: &str,
  app_id: &str,
  settings: &ComputerUseSettings,
) -> Result<(), String> {
  let name_l = app_name.trim().to_ascii_lowercase();
  let id_l = app_id.trim().to_ascii_lowercase();
  if name_l.is_empty() && id_l.is_empty() {
    return Ok(());
  }
  for blocked in &settings.app_blocklist {
    let b = blocked.trim().to_ascii_lowercase();
    if b.is_empty() {
      continue;
    }
    if (!name_l.is_empty() && name_l.contains(&b)) || (!id_l.is_empty() && id_l.contains(&b)) {
      return Err(format!(
        "前台应用「{app_name}」({app_id}) 命中安全黑名单「{blocked}」，已阻止操控"
      ));
    }
  }
  let non_empty_allows: Vec<String> = settings
    .app_allowlist
    .iter()
    .map(|s| s.trim().to_ascii_lowercase())
    .filter(|s| !s.is_empty())
    .collect();
  if !non_empty_allows.is_empty() {
    let matched = non_empty_allows.iter().any(|a| {
      (!name_l.is_empty() && name_l.contains(a)) || (!id_l.is_empty() && id_l.contains(a))
    });
    if !matched {
      return Err(format!(
        "前台应用「{app_name}」({app_id}) 不在允许操控白名单内，已阻止操控"
      ));
    }
  }
  Ok(())
}

// Family build: computer control is removed. The types and function
// signatures above/below are kept so existing callers compile unchanged,
// but every execution entry point refuses and no permission is granted.
pub fn check_permissions() -> DesktopPermissionStatus {
  DesktopPermissionStatus {
    screen_recording: false,
    accessibility: false,
    platform: std::env::consts::OS.to_string(),
  }
}

pub fn open_permission_settings(_kind: &str) -> Result<(), String> {
  Err("家族版已摘除电脑操控，不提供桌面控制权限设置".to_string())
}

#[allow(dead_code)]
pub async fn execute_desktop_tool(
  _name: &str,
  _args: &Value,
  _settings: &ComputerUseSettings,
) -> Result<DesktopToolOutput, String> {
  Err("家族版已摘除电脑操控".to_string())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn desktop_schemas_are_empty_in_family_build() {
    // Family build: computer control is removed, so no desktop tools
    // are advertised to models or MCP clients.
    assert!(desktop_tool_schemas().is_empty());
  }


  #[test]
  fn classify_risk_matches_safety_policy() {
    assert_eq!(
      classify_tool_risk("desktop_browser", &json!({"action": "fetch", "url": "https://example.com"})),
      DesktopToolRisk::ReadOnly
    );
    assert_eq!(
      classify_tool_risk("desktop_ui_tree", &json!({})),
      DesktopToolRisk::ReadOnly
    );
    assert_eq!(
      classify_tool_risk("desktop_screenshot", &json!({})),
      DesktopToolRisk::ReadOnly
    );
    assert_eq!(
      classify_tool_risk("desktop_clipboard", &json!({"action": "read"})),
      DesktopToolRisk::ReadOnly
    );
    assert_eq!(
      classify_tool_risk("desktop_clipboard", &json!({"action": "write"})),
      DesktopToolRisk::Gui
    );
    assert_eq!(
      classify_tool_risk("desktop_clipboard", &json!({"action": "write_image"})),
      DesktopToolRisk::Gui
    );
    assert_eq!(
      classify_tool_risk("desktop_mouse", &json!({"action": "click", "x": 100, "y": 200})),
      DesktopToolRisk::Gui
    );
    assert_eq!(
      classify_tool_risk("desktop_file", &json!({"action": "read", "path": "/tmp/a"})),
      DesktopToolRisk::ReadOnly
    );
    assert_eq!(
      classify_tool_risk("desktop_file", &json!({"action": "write", "path": "/tmp/a"})),
      DesktopToolRisk::HighRisk
    );
    assert_eq!(
      classify_tool_risk("desktop_shell", &json!({"command": "ls"})),
      DesktopToolRisk::HighRisk
    );
  }

  #[test]
  fn app_guard_enforces_blocklist_and_allowlist() {
    let mut settings = ComputerUseSettings::default();
    assert!(evaluate_app_guard("Keychain Access", "com.apple.keychainaccess", &settings).is_err());
    assert!(evaluate_app_guard("Safari", "com.apple.Safari", &settings).is_ok());

    settings.app_allowlist = vec!["Safari".to_string()];
    assert!(evaluate_app_guard("Safari", "com.apple.Safari", &settings).is_ok());
    assert!(evaluate_app_guard("Notes", "com.apple.Notes", &settings).is_err());
  }

  #[test]
  fn coordinate_normalization_maps_edges_and_origins() {
    assert_eq!(normalized_to_screen_coord(0.0, 0, 1440), 0);
    assert_eq!(normalized_to_screen_coord(1000.0, 0, 1440), 1439);
    assert_eq!(normalized_to_screen_coord(500.0, 100, 1001), 600);
    assert_eq!(normalized_to_screen_coord(-20.0, 10, 1000), 10);
    assert_eq!(normalized_to_screen_coord(1200.0, 10, 1000), 1009);
  }

  #[test]
  fn parse_desktop_action_blocks_supports_single_array_and_aliases() {
    let text = r#"先看下控件树：
```diehao-desktop
{"tool":"desktop_ui_tree","target":"Diehao macOS","args":{"max_nodes":40}}
```
忽略普通代码块：
```json
{"tool":"desktop_shell","args":{"command":"rm -rf /"}}
```
也支持数组：
```DIEHAO-DESKTOP
[
  {"name":"desktop_open","arguments":{"target":"Calculator"}},
  {"tool":"desktop_shell","args":{"command":"ls ~/Desktop"}}
]
```"#;
    let parsed = parse_desktop_action_blocks(text);
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[0].tool, "desktop_ui_tree");
    assert_eq!(parsed[0].target.as_deref(), Some("Diehao macOS"));
    assert_eq!(parsed[0].args["max_nodes"], 40);
    assert_eq!(parsed[1].tool, "desktop_open");
    assert_eq!(parsed[1].target, None);
    assert_eq!(parsed[1].args["target"], "Calculator");
    assert_eq!(parsed[2].tool, "desktop_shell");
    assert_eq!(parsed[2].args["command"], "ls ~/Desktop");
  }

  #[test]
  fn chat_desktop_step_caps_at_max_steps() {
    let key = "test:step:cap";
    reset_chat_desktop_session(key);
    assert_eq!(next_chat_desktop_step(key, 2), Some(1));
    assert_eq!(next_chat_desktop_step(key, 2), Some(2));
    assert_eq!(next_chat_desktop_step(key, 2), None);
    reset_chat_desktop_session(key);
    assert_eq!(next_chat_desktop_step(key, 0), Some(1));
    assert_eq!(next_chat_desktop_step(key, 0), Some(2));
    assert_eq!(next_chat_desktop_step(key, 0), Some(3));
  }
}
