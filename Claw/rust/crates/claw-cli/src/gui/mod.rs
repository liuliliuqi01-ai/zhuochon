//! GUI 桌宠模块（Tauri v2）- VPet 风格帧动画版
use claw_pet::pet::{FeedResponse, PatResponse, PetState, PlayResponse};
use claw_pet::status::{StatusSystem, StatusEvent};
use claw_pet::affinity::AffinitySystem;
use runtime::{ApiClient, ApiRequest, AssistantEvent, ConversationRuntime, PermissionMode, PermissionPolicy, Session, StaticToolExecutor, TokenUsage};
use api::{ClawApiClient, InputContentBlock, InputMessage, MessageRequest, StreamEvent as ApiStreamEvent};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};

pub struct PetHandle(pub Mutex<PetState>);
pub struct ChatHandle { pub session: Mutex<Session>, pub model: Mutex<String> }
impl Default for ChatHandle {
    fn default() -> Self { Self { session: Mutex::new(Session::new()), model: Mutex::new("claude-opus-4-6".to_string()) } }
}
pub struct StatusHandle(pub Mutex<StatusSystem>);
pub struct AffinityHandle(pub Mutex<AffinitySystem>);
pub struct FramesHandle(pub Mutex<HashMap<String, Vec<FrameInfo>>>);

//  帧动画管理 

/// 解析帧文件名，返回 (帧序号, 帧时长ms)
/// 格式: 任意前缀_序号_时长ms.png  例: 摸头_001_125.png 或 _000_250.png
fn parse_frame_filename(name: &str) -> Option<(u32, u32)> {
    let stem = name.strip_suffix(".png")?;
    let parts: Vec<&str> = stem.rsplitn(3, '_').collect();
    if parts.len() < 2 { return None; }
    let duration = parts[0].parse::<u32>().ok()?;
    let index = parts[1].parse::<u32>().ok()?;
    Some((index, duration))
}

/// 扫描目录，返回按帧序号排序的 [(文件名, 时长ms)]
fn scan_frames(dir: &Path) -> Vec<(String, u32)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut frames: Vec<(u32, String, u32)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let (idx, dur) = parse_frame_filename(&name)?;
            Some((idx, name, dur))
        })
        .collect();
    frames.sort_by_key(|(idx, _, _)| *idx);
    frames.into_iter().map(|(_, name, dur)| (name, dur)).collect()
}

/// 扫描扁平素材目录（所有 PNG 文件平铺在一个目录中）
/// 文件名格式: {anim_name}_{index}_{duration}.png  例: idle_000_150.png
/// 返回按动画名分组的 HashMap
fn scan_flat_frames_dir(dir: &Path) -> HashMap<String, Vec<(String, u32)>> {
    let Ok(entries) = std::fs::read_dir(dir) else { return HashMap::new() };
    let mut result: HashMap<String, Vec<(u32, String, u32)>> = HashMap::new();

    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".png") { continue; }

        // 解析文件名: 去掉 .png 后用 rsplitn(3, '_') 分离出 (序号, 时长)
        let (index, duration) = match parse_frame_filename(&name) {
            Some((idx, dur)) => (idx, dur),
            None => continue,
        };

        // 从文件名提取动画名称（最后一个 "{序号}_{时长}.png" 之前的部分）
        // 例: "idle_000_150.png" → stem = "idle_000_150" → rsplitn(3, '_') = ["150", "000", "idle"]
        // 动画名就是最后一部分
        let stem = name.strip_suffix(".png").unwrap_or(&name);
        let parts: Vec<&str> = stem.rsplitn(3, '_').collect();
        let anim_name = if parts.len() >= 3 {
            parts[2].to_string()
        } else if parts.len() >= 2 {
            parts[1].to_string()
        } else {
            stem.to_string()
        };

        result.entry(anim_name).or_default().push((index, name, duration));
    }

    // 对每个动画的帧按序号排序
    result.into_iter().map(|(anim, mut frames)| {
        frames.sort_by_key(|(idx, _, _)| *idx);
        (anim, frames.into_iter().map(|(_, name, dur)| (name, dur)).collect())
    }).collect()
}

/// 把 VPet 素材目录里的 PNG 帧复制到临时目录，返回帧信息 map
fn setup_frames(temp_dir: &Path) -> HashMap<String, Vec<FrameInfo>> {
    let exe_dir = std::env::current_exe().ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    let cwd = std::env::current_dir().unwrap_or_default();

    let candidates = [
        // ★ 优先级1：pet-sparkle-final（子目录结构，每个动画名一个子目录）
        cwd.join("generated-images/pet-sparkle-final"),
        cwd.join("../generated-images/pet-sparkle-final"),
        cwd.join("../../generated-images/pet-sparkle-final"),
        exe_dir.join("generated-images/pet-sparkle-final"),
        exe_dir.join("../generated-images/pet-sparkle-final"),
        exe_dir.join("../../generated-images/pet-sparkle-final"),
        exe_dir.join("../../../generated-images/pet-sparkle-final"),
        // ★ 优先级2：pet-sparkle-raw（扁平目录，所有帧PNG平铺在一起）
        cwd.join("generated-images/pet-sparkle-raw"),
        cwd.join("../generated-images/pet-sparkle-raw"),
        exe_dir.join("generated-images/pet-sparkle-raw"),
        exe_dir.join("../generated-images/pet-sparkle-raw"),
        PathBuf::from(r"C:\Users\14769\WorkBuddy\Claw\generated-images\pet-sparkle-raw"),
        // 降级：VPet 官方素材包
        PathBuf::from("VPet/mod/0000_core/pet/vup"),
        PathBuf::from("../VPet/mod/0000_core/pet/vup"),
    ];

    let anim_dirs: &[&str] = &[
        "idle", "idle_happy", "think", "touch_head", "eat", "levelup", "walk",
        "touch_body", "play",
    ];

    let frames_dir = temp_dir.join("frames");
    let _ = std::fs::create_dir_all(&frames_dir);

    let mut result = HashMap::new();

    // ── 第一阶段：尝试子目录结构（pet-sparkle-final 风格）────────
    for candidate in &candidates[..7] {
        if !candidate.exists() { continue; }
        eprintln!("[小爪] 找到子目录素材: {}", candidate.display());

        for anim_name in anim_dirs {
            let src = candidate.join(anim_name);
            if !src.exists() { continue; }
            if !src.is_dir() { continue; }

            let dest = frames_dir.join(anim_name);
            let _ = std::fs::create_dir_all(&dest);

            let frame_list = scan_frames(&src);
            if frame_list.is_empty() { continue; }

            let mut infos = Vec::new();
            for (fname, dur) in &frame_list {
                let src_file = src.join(fname);
                let dest_file = dest.join(fname);
                if src_file.exists() {
                    let _ = std::fs::copy(&src_file, &dest_file);
                    infos.push(FrameInfo {
                        path: format!("petapp://localhost/frames/{}/{}", anim_name, fname),
                        duration: *dur,
                    });
                }
            }
            if !infos.is_empty() {
                result.insert(anim_name.to_string(), infos);
            }
        }

        if !result.is_empty() {
            eprintln!("[小爪] 子目录模式加载了 {} 种动画", result.len());
            return result;
        }
    }

    // ── 第二阶段：尝试扁平目录（pet-sparkle-raw 风格）──────────────
    for candidate in &candidates[7..12] {
        if !candidate.exists() || !candidate.is_dir() { continue; }
        eprintln!("[小爪] 找到扁平素材目录: {}", candidate.display());

        let flat_map = scan_flat_frames_dir(candidate);
        if flat_map.is_empty() { continue; }

        for (anim_name, frame_list) in &flat_map {
            let dest = frames_dir.join(anim_name);
            let _ = std::fs::create_dir_all(&dest);

            let mut infos = Vec::new();
            for (fname, dur) in frame_list {
                let src_file = candidate.join(fname);
                let dest_file = dest.join(fname);
                if src_file.exists() {
                    let _ = std::fs::copy(&src_file, &dest_file);
                    infos.push(FrameInfo {
                        path: format!("petapp://localhost/frames/{}/{}", anim_name, fname),
                        duration: *dur,
                    });
                }
            }
            if !infos.is_empty() {
                result.insert(anim_name.clone(), infos);
            }
        }

        if !result.is_empty() {
            eprintln!("[小爪] 扁平目录模式加载了 {} 种动画", result.len());
            return result;
        }
    }

    // ── 第三阶段：降级到 VPet 官方素材包 ──────────────────────────
    let vup_root = candidates[12..].iter().find(|p| p.exists()).cloned()
        .unwrap_or_else(|| PathBuf::from("VPet/mod/0000_core/pet/vup"));

    let anim_map: &[(&str, &str)] = &[
        ("idle",       "Default/Nomal/1"),
        ("idle_happy", "Default/Happy/1"),
        ("think",      "Think/Nomal/B"),
        ("touch_head", "Touch_Head/B_Nomal"),
        ("touch_body", "Touch_Body/A_Happy/tb1"),
        ("eat",        "Eat/Nomal/front_lay"),
        ("levelup",    "LevelUP/Nomal"),
    ];

    for (anim_name, rel_path) in anim_map {
        let src = vup_root.join(rel_path);
        let dest = frames_dir.join(anim_name);
        let _ = std::fs::create_dir_all(&dest);

        let src_with_pngs = if scan_frames(&src).len() > 0 {
            src.clone()
        } else {
            find_first_png_dir(&src).unwrap_or(src.clone())
        };

        let frame_list = scan_frames(&src_with_pngs);
        if frame_list.is_empty() { continue; }

        let mut infos = Vec::new();
        for (fname, dur) in &frame_list {
            let src_file = src_with_pngs.join(fname);
            let dest_file = dest.join(fname);
            if src_file.exists() {
                let _ = std::fs::copy(&src_file, &dest_file);
                infos.push(FrameInfo {
                    path: format!("petapp://localhost/frames/{}/{}", anim_name, fname),
                    duration: *dur,
                });
            }
        }
        if !infos.is_empty() {
            result.insert(anim_name.to_string(), infos);
        }
    }
    result
}

fn find_first_png_dir(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_dir() {
            if scan_frames(&path).len() > 0 { return Some(path); }
            if let Some(sub) = find_first_png_dir(&path) { return Some(sub); }
        }
    }
    None
}

#[derive(Debug, Clone, Serialize)]
pub struct FrameInfo { pub path: String, pub duration: u32 }

//  Tauri 命令 

#[tauri::command]
pub fn pet_get_state(handle: State<'_, PetHandle>) -> PetStateSnapshot { PetStateSnapshot::from(&*handle.0.lock().unwrap()) }

#[tauri::command]
pub fn pet_get_status(handle: State<'_, StatusHandle>) -> StatusSnapshot {
    StatusSnapshot::from(&*handle.0.lock().unwrap())
}

#[tauri::command]
pub fn pet_get_affinity(handle: State<'_, AffinityHandle>) -> AffinitySnapshot {
    AffinitySnapshot::from(&*handle.0.lock().unwrap())
}

#[tauri::command]
pub fn pet_get_frames(handle: State<'_, FramesHandle>) -> HashMap<String, Vec<FrameInfo>> {
    handle.0.lock().unwrap().clone()
}

#[tauri::command]
pub fn pet_get_frame_image(anim_name: String, index: usize, handle: State<'_, FramesHandle>) -> Result<String, String> {
    let frames = handle.0.lock().unwrap();
    let frame_list = frames.get(&anim_name)
        .ok_or_else(|| format!("动画 '{}' 不存在", anim_name))?;
    let frame = frame_list.get(index)
        .ok_or_else(|| format!("帧 {} 不存在（共 {} 帧）", index, frame_list.len()))?;

    // path 格式: petapp://localhost/frames/{anim}/{file}
    // 从 path 中提取相对路径，再从 temp_dir 读取文件
    let rel = frame.path
        .strip_prefix("petapp://localhost/")
        .unwrap_or(&frame.path);
    let temp_dir = std::env::temp_dir().join("claw-pet-gui");
    let file_path = temp_dir.join(rel);

    let data = std::fs::read(&file_path)
        .map_err(|e| format!("读取帧文件失败: {} (路径: {})", e, file_path.display()))?;

    let b64 = base64_encode(&data);
    Ok(format!("data:image/png;base64,{}", b64))
}

fn base64_encode(data: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(CHARS[((n >> 18) & 63) as usize] as char);
        out.push(CHARS[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { CHARS[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { CHARS[(n & 63) as usize] as char } else { '=' });
    }
    out
}

#[tauri::command]
pub fn pet_sleep(
    status_handle: State<'_, StatusHandle>,
    _pet_handle: State<'_, PetHandle>,
    window: tauri::Window,
) -> u8 {
    let delta = status_handle.0.lock().unwrap().sleep();
    let _ = status_handle.0.lock().unwrap().save();
    let snapshot = StatusSnapshot::from(&*status_handle.0.lock().unwrap());
    let _ = window.emit("pet://status_update", snapshot);
    delta
}

#[tauri::command]
pub fn pet_pat(handle: State<'_, PetHandle>) -> PatResponse { let mut p = handle.0.lock().unwrap(); let r = p.pat(); let _ = p.save(); r }

#[tauri::command]
pub fn pet_feed(
    food: String,
    pet_handle: State<'_, PetHandle>,
    status_handle: State<'_, StatusHandle>,
    window: tauri::Window,
) -> FeedResponse {
    let mut p = pet_handle.0.lock().unwrap();
    let r = p.feed(&food);
    let _ = p.save();
    {
        let mut s = status_handle.0.lock().unwrap();
        s.feed(&food);
        let _ = s.save();
        let snapshot = StatusSnapshot::from(&*s);
        let _ = window.emit("pet://status_update", snapshot);
    }
    r
}

#[tauri::command]
pub fn pet_play(handle: State<'_, PetHandle>) -> PlayResponse { let mut p = handle.0.lock().unwrap(); let r = p.play(); let _ = p.add_exp(r.exp_gain); let _ = p.save(); r }

#[tauri::command]
pub fn pet_on_task_complete(
    input_tokens: u32,
    output_tokens: u32,
    pet_handle: State<'_, PetHandle>,
    affinity_handle: State<'_, AffinityHandle>,
    window: tauri::Window,
) -> PetStateSnapshot {
    let mut p = pet_handle.0.lock().unwrap();
    p.on_task_complete((input_tokens + output_tokens) as u64);
    let _ = p.save();

    let total_tokens = (input_tokens + output_tokens) as u64;
    let mut aff = affinity_handle.0.lock().unwrap();
    if let Some(new_level) = aff.on_tokens_consumed(total_tokens) {
        let style = aff.current_style();
        let _ = aff.save();
        let _ = window.emit("pet://affinity_levelup", AffinityLevelUpEvent {
            new_level,
            title: style.title,
            tier: format!("{:?}", style.tier),
            bubble_color: style.bubble_color,
            bubble_emoji: style.bubble_emoji,
        });
    } else {
        let _ = aff.save();
    }

    PetStateSnapshot::from(&*p)
}

#[tauri::command]
pub fn chat_send(message: String, window: tauri::Window, _pet_handle: State<'_, PetHandle>, chat_handle: State<'_, ChatHandle>) -> Result<(), String> {
    let session = chat_handle.session.lock().unwrap().clone();
    let model = chat_handle.model.lock().unwrap().clone();
    let win = window.clone();
    std::thread::spawn(move || {
        let api_client = match ClawApiClient::from_env() {
            Ok(c) => GuiApiClient { inner: c, model, window: win.clone() },
            Err(e) => { let _ = win.emit("chat://error", ChatError { message: e.to_string() }); return; }
        };
        let mut rt = ConversationRuntime::new(session, api_client, StaticToolExecutor::new(), PermissionPolicy::new(PermissionMode::DangerFullAccess), vec!["You are 小爪, a helpful cute AI assistant. Answer in the user's language.".to_string()]);
        match rt.run_turn(message, None) {
            Ok(s) => { let _ = win.emit("chat://done", ChatDone { input_tokens: s.usage.input_tokens, output_tokens: s.usage.output_tokens }); *win.app_handle().state::<ChatHandle>().session.lock().unwrap() = rt.into_session(); }
            Err(e) => { let _ = win.emit("chat://error", ChatError { message: e.to_string() }); }
        }
    });
    Ok(())
}

// ── 系统托盘 ──────────────────────────────────────────────

fn setup_tray(app: &tauri::App) -> Result<(), tauri::Error> {
    use tauri::tray::{TrayIconBuilder, MouseButton, MouseButtonState, TrayIconEvent};
    use tauri::menu::{MenuBuilder, MenuItemBuilder};

    let show_hide = MenuItemBuilder::with_id("show_hide", "显示/隐藏").build(app)?;
    let pat       = MenuItemBuilder::with_id("pat",       "摸摸头 🐾").build(app)?;
    let feed      = MenuItemBuilder::with_id("feed",      "喂食 🍖").build(app)?;
    let quit      = MenuItemBuilder::with_id("quit",      "退出").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&show_hide)
        .item(&pat)
        .item(&feed)
        .separator()
        .item(&quit)
        .build()?;

    TrayIconBuilder::new()
        .menu(&menu)
        .on_menu_event(move |app, event| {
            match event.id().as_ref() {
                "show_hide" => {
                    if let Some(win) = app.get_webview_window("main") {
                        if win.is_visible().unwrap_or(false) { let _ = win.hide(); }
                        else { let _ = win.show(); let _ = win.set_focus(); }
                    }
                }
                "pat" => {
                    let pet_h = app.state::<PetHandle>();
                    let mut p = pet_h.0.lock().unwrap();
                    let _ = p.pat();
                    let _ = p.save();
                    if let Some(win) = app.get_webview_window("main") {
                        let _ = win.emit("pet://tray_action", "pat");
                    }
                }
                "feed" => {
                    let pet_h = app.state::<PetHandle>();
                    let status_h = app.state::<StatusHandle>();
                    { let mut p = pet_h.0.lock().unwrap(); p.feed("零食"); let _ = p.save(); }
                    { let mut s = status_h.0.lock().unwrap(); s.feed("零食"); let _ = s.save(); }
                    let snapshot = StatusSnapshot::from(&*status_h.0.lock().unwrap());
                    if let Some(win) = app.get_webview_window("main") {
                        let _ = win.emit("pet://status_update", snapshot);
                        let _ = win.emit("pet://tray_action", "feed");
                    }
                }
                "quit" => { app.exit(0); }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("main") {
                    if win.is_visible().unwrap_or(false) { let _ = win.hide(); }
                    else { let _ = win.show(); let _ = win.set_focus(); }
                }
            }
        })
        .build(app)?;

    Ok(())
}

#[tauri::command] pub fn chat_reset(h: State<'_, ChatHandle>) { *h.session.lock().unwrap() = Session::new(); }
#[tauri::command] pub fn chat_set_model(model: String, h: State<'_, ChatHandle>) { *h.model.lock().unwrap() = model; }
#[tauri::command] pub fn window_minimize(w: tauri::Window) { let _ = w.minimize(); }
#[tauri::command] pub fn window_hide_to_tray(w: tauri::Window) { let _ = w.hide(); }
#[tauri::command] pub fn window_toggle_pin(w: tauri::Window) -> bool { let t = w.is_always_on_top().unwrap_or(false); let _ = w.set_always_on_top(!t); !t }
#[tauri::command] pub fn window_drag(w: tauri::Window) { let _ = w.start_dragging(); }
#[tauri::command] pub fn app_exit(app: tauri::AppHandle) { app.exit(0); }

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct DragMovePayload { pub dx: i32, pub dy: i32 }

#[tauri::command]
pub fn window_move_by(w: tauri::Window, dx: i32, dy: i32) {
    if let Ok(pos) = w.outer_position() {
        let _ = w.set_position(tauri::PhysicalPosition::new(pos.x + dx, pos.y + dy));
    }
}

//  数据结构 

#[derive(Debug, Serialize)] #[serde(rename_all = "camelCase")]
pub struct PetStateSnapshot { pub name: String, pub mood_label: String, pub mood_value: i8, pub affinity: u8, pub affinity_desc: String, pub level: u32, pub exp: u64, pub exp_to_next: u64, pub title: String, pub total_interactions: u64, pub total_tasks_completed: u64, pub online_duration: String }
impl From<&PetState> for PetStateSnapshot {
    fn from(p: &PetState) -> Self { Self { name: p.name.clone(), mood_label: p.mood().label().to_string(), mood_value: p.mood_value, affinity: p.affinity, affinity_desc: p.affinity_desc().to_string(), level: p.level, exp: p.exp, exp_to_next: p.exp_to_next_level(), title: p.current_title().name.to_string(), total_interactions: p.total_interactions, total_tasks_completed: p.total_tasks_completed, online_duration: p.online_duration() } }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusSnapshot {
    pub hunger: u8,
    pub health: u8,
    pub fatigue: u8,
    pub cleanliness: u8,
    pub warnings: Vec<String>,
}

impl From<&StatusSystem> for StatusSnapshot {
    fn from(s: &StatusSystem) -> Self {
        let mut warnings = vec![];
        if s.hunger < 10 { warnings.push("HungerCritical".to_string()); }
        else if s.hunger < 30 { warnings.push("HungerWarning".to_string()); }
        if s.fatigue > 70 { warnings.push("FatigueWarning".to_string()); }
        if s.health < 50 { warnings.push("HealthDecline".to_string()); }
        Self { hunger: s.hunger, health: s.health, fatigue: s.fatigue, cleanliness: s.cleanliness, warnings }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AffinitySnapshot {
    pub level: u8,
    pub exp: u64,
    pub exp_to_next: u64,
    pub progress: f32,
    pub total_exp: u64,
    pub total_tokens: u64,
    pub tier: String,
    pub title: String,
    pub bubble_color: String,
    pub bubble_emoji: String,
    pub anim_variant: String,
}

impl From<&AffinitySystem> for AffinitySnapshot {
    fn from(a: &AffinitySystem) -> Self {
        let style = a.current_style();
        Self {
            level: a.level,
            exp: a.exp,
            exp_to_next: a.exp_to_next(),
            progress: a.progress(),
            total_exp: a.total_exp,
            total_tokens: a.total_tokens_consumed,
            tier: format!("{:?}", style.tier),
            title: style.title,
            bubble_color: style.bubble_color,
            bubble_emoji: style.bubble_emoji,
            anim_variant: style.anim_variant,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AffinityLevelUpEvent {
    pub new_level: u8,
    pub title: String,
    pub tier: String,
    pub bubble_color: String,
    pub bubble_emoji: String,
}

#[derive(Debug, Clone, Serialize)] pub struct ChatDelta { pub text: String }
#[derive(Debug, Clone, Serialize)] pub struct ChatTool { pub name: String, pub phase: String }
#[derive(Debug, Clone, Serialize)] #[serde(rename_all = "camelCase")] pub struct ChatDone { pub input_tokens: u32, pub output_tokens: u32 }
#[derive(Debug, Clone, Serialize)] pub struct ChatError { pub message: String }

//  GuiApiClient 

struct GuiApiClient { inner: ClawApiClient, model: String, window: tauri::Window }
impl ApiClient for GuiApiClient {
    fn stream(&mut self, request: ApiRequest) -> Result<Vec<AssistantEvent>, runtime::RuntimeError> {
        let messages = request.messages.iter().map(conv_message).collect::<Vec<_>>();
        let api_req = MessageRequest { model: self.model.clone(), max_tokens: 8192, system: if request.system_prompt.is_empty() { None } else { Some(request.system_prompt.join("\n\n")) }, messages, tools: None, tool_choice: None, stream: true };
        let rt = tokio::runtime::Runtime::new().map_err(|e| runtime::RuntimeError::new(e.to_string()))?;
        let inner = self.inner.clone(); let window = self.window.clone();
        rt.block_on(async move {
            let mut stream = inner.stream_message(&api_req).await.map_err(|e| runtime::RuntimeError::new(e.to_string()))?;
            let mut events: Vec<AssistantEvent> = Vec::new();
            let mut tool_buf = String::new(); let mut cur_tool: Option<(String, String)> = None;
            loop {
                match stream.next_event().await {
                    Ok(None) => break,
                    Err(e) => return Err(runtime::RuntimeError::new(e.to_string())),
                    Ok(Some(ev)) => match ev {
                        ApiStreamEvent::ContentBlockStart(s) => { if let api::OutputContentBlock::ToolUse { id, name, .. } = s.content_block { let _ = window.emit("chat://tool", ChatTool { name: name.clone(), phase: "start".to_string() }); cur_tool = Some((id, name)); tool_buf.clear(); } }
                        ApiStreamEvent::ContentBlockDelta(d) => match d.delta {
                            api::ContentBlockDelta::TextDelta { text } => { let _ = window.emit("chat://delta", ChatDelta { text: text.clone() }); events.push(AssistantEvent::TextDelta(text)); }
                            api::ContentBlockDelta::InputJsonDelta { partial_json } => { tool_buf.push_str(&partial_json); }
                            _ => {}
                        },
                        ApiStreamEvent::ContentBlockStop(_) => { if let Some((id, name)) = cur_tool.take() { let _ = window.emit("chat://tool", ChatTool { name: name.clone(), phase: "done".to_string() }); events.push(AssistantEvent::ToolUse { id, name, input: std::mem::take(&mut tool_buf) }); } }
                        ApiStreamEvent::MessageDelta(d) => { events.push(AssistantEvent::Usage(TokenUsage { input_tokens: d.usage.input_tokens, output_tokens: d.usage.output_tokens, cache_creation_input_tokens: d.usage.cache_creation_input_tokens, cache_read_input_tokens: d.usage.cache_read_input_tokens })); }
                        ApiStreamEvent::MessageStop(_) => { events.push(AssistantEvent::MessageStop); }
                        _ => {}
                    },
                }
            }
            Ok(events)
        })
    }
}

fn conv_message(msg: &runtime::ConversationMessage) -> InputMessage {
    use runtime::{ContentBlock, MessageRole};
    let role = match msg.role { MessageRole::Assistant => "assistant", _ => "user" };
    let content = msg.blocks.iter().filter_map(|b| match b {
        ContentBlock::Text { text } => Some(InputContentBlock::Text { text: text.clone() }),
        ContentBlock::ToolUse { id, name, input } => Some(InputContentBlock::ToolUse { id: id.clone(), name: name.clone(), input: serde_json::from_str(input).unwrap_or(serde_json::Value::Null) }),
        ContentBlock::ToolResult { tool_use_id, output, is_error, .. } => Some(InputContentBlock::ToolResult { tool_use_id: tool_use_id.clone(), content: vec![api::ToolResultContentBlock::Text { text: output.clone() }], is_error: *is_error }),
    }).collect();
    InputMessage { role: role.to_string(), content }
}

// ── Tauri 入口 ────────────────────────────────────────────

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let html_content = include_str!("index.html");
    let temp_dir = std::env::temp_dir().join("claw-pet-gui");
    std::fs::create_dir_all(&temp_dir)?;

    // 复制帧素材并生成帧信息 JSON（存到 temp_dir/frames/）
    let frames_map = setup_frames(&temp_dir);
    let frames_json = serde_json::to_string(&frames_map).unwrap_or_else(|_| "{}".to_string());
    std::fs::write(temp_dir.join("frames.json"), &frames_json)?;

    // 把 HTML 写到 dist 目录，Tauri 通过 frontendDist 以 tauri://localhost 提供
    // 这样 IPC origin 是 tauri://localhost，Tauri v2 安全策略允许
    let dist_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/gui/dist");
    std::fs::create_dir_all(&dist_dir)?;
    std::fs::write(dist_dir.join("index.html"), html_content)?;

    // 注册 petapp:// 协议仅用于提供帧图片资源（不再用于加载主 HTML）
    let temp_dir_clone = temp_dir.clone();

    tauri::Builder::default()
        .register_uri_scheme_protocol("petapp", move |_app, request| {
            let path = request.uri().path();
            // 提供帧图片等静态资源
            let file_path = temp_dir_clone.join(path.trim_start_matches('/'));
            if let Ok(data) = std::fs::read(&file_path) {
                let mime = if path.ends_with(".png") { "image/png" }
                           else if path.ends_with(".json") { "application/json" }
                           else { "application/octet-stream" };
                tauri::http::Response::builder()
                    .header("Content-Type", mime)
                    .header("Access-Control-Allow-Origin", "*")
                    .body(data)
                    .unwrap()
            } else {
                tauri::http::Response::builder()
                    .status(404)
                    .body(b"Not Found".to_vec())
                    .unwrap()
            }
        })
        .manage(PetHandle(Mutex::new(PetState::load_or_create())))
        .manage(ChatHandle::default())
        .manage(StatusHandle(Mutex::new(StatusSystem::load_or_create())))
        .manage(AffinityHandle(Mutex::new(AffinitySystem::load_or_create())))
        .manage(FramesHandle(Mutex::new(frames_map.clone())))
        .invoke_handler(tauri::generate_handler![
            pet_get_state, pet_get_status, pet_get_affinity, pet_get_frames, pet_get_frame_image,
            pet_pat, pet_feed, pet_play, pet_sleep,
            pet_on_task_complete,
            chat_send, chat_reset, chat_set_model,
            window_minimize, window_hide_to_tray, window_toggle_pin, window_drag, app_exit, window_move_by
        ])
        .setup(move |app| {
            // 系统托盘
            setup_tray(app)?;

            let win = app.get_webview_window("main").ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Window 'main' not found"))?;

            // 定位到右下角
            let wp = win.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                if let Ok(Some(m)) = wp.current_monitor() {
                    let sz = *m.size();
                    let ws = wp.outer_size().unwrap_or(sz);
                    let _ = wp.set_position(tauri::PhysicalPosition::new(
                        sz.width.saturating_sub(ws.width + 20) as i32,
                        sz.height.saturating_sub(ws.height + 80) as i32,
                    ));
                }
            });

            // 60 秒状态衰减定时器
            let app_handle = app.handle().clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(60));
                    let status_handle = app_handle.state::<StatusHandle>();
                    let pet_handle = app_handle.state::<PetHandle>();

                    let events = {
                        let mut s = status_handle.0.lock().unwrap();
                        let evts = s.tick(60);
                        let _ = s.save();
                        evts
                    };

                    let penalty = status_handle.0.lock().unwrap().mood_penalty();
                    {
                        let mut p = pet_handle.0.lock().unwrap();
                        p.adjust_mood(penalty);
                        let _ = p.save();
                    }

                    let snapshot = StatusSnapshot::from(&*status_handle.0.lock().unwrap());
                    let _ = app_handle.emit("pet://status_update", snapshot);

                    for event in &events {
                        let _ = app_handle.emit("pet://status_event", event.as_str());
                    }
                }
            });

            // 关闭 → 直接退出
            let app_h = app.handle().clone();
            win.on_window_event(move |ev| {
                if let tauri::WindowEvent::CloseRequested { .. } = ev {
                    app_h.exit(0);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error>)
}
