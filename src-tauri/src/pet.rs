use crate::AppState;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

const PET_STATE_KEY: &str = "pet_window_state";
const PET_WINDOW_LABEL: &str = "pet";
const DEFAULT_PET_SIZE: u32 = 176;
const MIN_PET_SIZE: u32 = 112;
const MAX_PET_SIZE: u32 = 320;
/// Incremented to cancel an in-flight fall (a new fall or a fresh grab wins).
static FALL_SEQ: AtomicU64 = AtomicU64::new(0);

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(v_key: i32) -> i16;
    fn GetCursorPos(lp_point: *mut CursorPoint) -> i32;
    fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        insert_after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
}

#[cfg(windows)]
#[repr(C)]
struct CursorPoint {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(windows)]
fn left_button_down() -> bool {
    // VK_LBUTTON = 0x01; the high bit means the key is currently held.
    unsafe { ((GetAsyncKeyState(0x01) as u16) & 0x8000) != 0 }
}

#[cfg(not(windows))]
fn left_button_down() -> bool {
    false
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragState {
    pub active: bool,
    pub done: bool,
    pub revolutions: f64,
    pub signed_degrees: f64,
    pub direction: i32,
}

const EMPTY_DRAG: DragState = DragState {
    active: false,
    done: false,
    revolutions: 0.0,
    signed_degrees: 0.0,
    direction: 0,
};
/// Incremented to cancel/restart the pointer-following drag worker.
static DRAG_SEQ: AtomicU64 = AtomicU64::new(0);
static DRAG_STATE: Mutex<DragState> = Mutex::new(EMPTY_DRAG);

fn drag_lock() -> std::sync::MutexGuard<'static, DragState> {
    DRAG_STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Snapshot of the background pointer-following drag (for live spin speech/action).
#[tauri::command]
pub fn pet_drag_state() -> DragState {
    *drag_lock()
}

/// Begin following the real pointer on a background thread. Using direct Win32
/// reads + `SetWindowPos` keeps the webview/event loop free while dragging, so live
/// spin progress can be polled and the release reliably starts gravity.
#[tauri::command]
pub fn pet_drag_start(app: AppHandle) -> Result<(), String> {
    let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) else {
        return Ok(());
    };
    let token = DRAG_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    #[cfg(windows)]
    {
        let hwnd = window
            .hwnd()
            .map_err(|e| format!("读取桌宠窗口句柄失败：{e}"))?
            .0 as *mut c_void;
        let mut rect = WinRect::default();
        let mut cursor = CursorPoint { x: 0, y: 0 };
        let ok = unsafe { GetWindowRect(hwnd, &mut rect) != 0 && GetCursorPos(&mut cursor) != 0 };
        if !ok || !left_button_down() {
            let mut state = drag_lock();
            if DRAG_SEQ.load(Ordering::SeqCst) == token {
                *state = DragState { done: true, ..EMPTY_DRAG };
            }
            return Ok(());
        }
        {
            let mut state = drag_lock();
            *state = DragState { active: true, ..EMPTY_DRAG };
        }
        // Raw pointers are not Send; pass the HWND as an integer into the worker.
        let hwnd_addr = hwnd as usize;
        std::thread::Builder::new()
            .name("pet-drag".into())
            .spawn(move || {
                let hwnd = hwnd_addr as *mut c_void;
                const SWP_NOSIZE: u32 = 0x0001;
                const SWP_NOZORDER: u32 = 0x0004;
                const SWP_NOACTIVATE: u32 = 0x0010;
                let mut last_pos: Option<(i32, i32)> = None;
                let mut last_heading: Option<f64> = None;
                let mut signed_degrees = 0.0f64;
                while left_button_down() && DRAG_SEQ.load(Ordering::SeqCst) == token {
                    let mut point = CursorPoint { x: 0, y: 0 };
                    if unsafe { GetCursorPos(&mut point) != 0 } {
                        let dx = point.x - cursor.x;
                        let dy = point.y - cursor.y;
                        unsafe {
                            SetWindowPos(
                                hwnd,
                                std::ptr::null_mut(),
                                rect.left + dx,
                                rect.top + dy,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                        if let Some((last_x, last_y)) = last_pos {
                            let mx = (point.x - last_x) as f64;
                            let my = (point.y - last_y) as f64;
                            if mx * mx + my * my >= 6.25 {
                                // The window follows the pointer, so circles are measured from
                                // the rotation of the pointer's own movement heading.
                                let heading = my.atan2(mx);
                                if let Some(previous) = last_heading {
                                    let mut delta = heading - previous;
                                    while delta > std::f64::consts::PI {
                                        delta -= std::f64::consts::TAU;
                                    }
                                    while delta < -std::f64::consts::PI {
                                        delta += std::f64::consts::TAU;
                                    }
                                    // Straight/back-and-forth jitter flips heading by ~π; a real
                                    // circle turns it gradually, so only count small turns.
                                    if delta.abs() <= 2.6 {
                                        signed_degrees += delta.to_degrees();
                                    }
                                }
                                last_heading = Some(heading);
                                last_pos = Some((point.x, point.y));
                            }
                        } else {
                            last_pos = Some((point.x, point.y));
                        }
                        let mut state = drag_lock();
                        if DRAG_SEQ.load(Ordering::SeqCst) != token {
                            break;
                        }
                        state.active = true;
                        state.done = false;
                        state.revolutions = signed_degrees.abs() / 360.0;
                        state.signed_degrees = signed_degrees;
                        state.direction = if signed_degrees > 15.0 {
                            1
                        } else if signed_degrees < -15.0 {
                            -1
                        } else {
                            0
                        };
                    }
                    std::thread::sleep(Duration::from_millis(8));
                }
                if DRAG_SEQ.load(Ordering::SeqCst) == token {
                    let mut state = drag_lock();
                    state.active = false;
                    state.done = true;
                }
            })
            .map_err(|e| format!("启动拖动线程失败：{e}"))?;
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        let mut state = drag_lock();
        if DRAG_SEQ.load(Ordering::SeqCst) == token {
            *state = DragState { done: true, ..EMPTY_DRAG };
        }
    }
    Ok(())
}

/// The usable desktop rectangle (taskbar excluded) in physical pixels:
/// `(left, top, right, bottom)`.
fn work_area_bounds(monitor: &tauri::Monitor) -> (i32, i32, i32, i32) {
    let work = monitor.work_area();
    if work.size.width > 0 && work.size.height > 0 {
        return (
            work.position.x,
            work.position.y,
            work.position.x + work.size.width as i32,
            work.position.y + work.size.height as i32,
        );
    }
    let origin = monitor.position();
    let area = monitor.size();
    (
        origin.x,
        origin.y,
        origin.x + area.width as i32,
        origin.y + area.height as i32,
    )
}

fn ground_y_from_rect(work_area: (i32, i32, i32, i32), outer_height: i32) -> i32 {
    let (_, top, _, bottom) = work_area;
    (bottom - outer_height.max(0)).max(top)
}

fn ground_y_for(monitor: &tauri::Monitor, outer_height: i32) -> i32 {
    ground_y_from_rect(work_area_bounds(monitor), outer_height)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PetLanding {
    /// Physical pixels fallen before hitting the ground.
    height: f64,
    /// Fallen height divided by the pet window height.
    ratio: f64,
    /// Physical impact speed (px/s) at touch-down.
    speed: f64,
    level: &'static str,
    settle_ms: u32,
    /// Number of full turns the cursor made while the pet was held.
    spin_revolutions: f64,
}

fn landing_level(ratio: f64) -> (&'static str, u32) {
    if ratio < 0.30 {
        ("soft", 500)
    } else if ratio < 0.85 {
        ("medium", 1600)
    } else if ratio < 1.55 {
        ("hard", 2800)
    } else {
        ("extreme", 3400)
    }
}

/// Combine fall height with how many full circles the pet was swung through while held.
/// A little spin adds pain; a full circle+ adds dizziness (extreme); more circles keep
/// extending the dizzy recovery so each extra spin is felt.
fn landing_level_with_spin(ratio: f64, spin_revolutions: f64) -> (&'static str, u32) {
    let (base_level, _) = landing_level(ratio);
    let base_rank = match base_level {
        "soft" => 0,
        "medium" => 1,
        "hard" => 2,
        _ => 3,
    };
    let spins = if spin_revolutions.is_finite() { spin_revolutions.abs() } else { 0.0 };
    let mut rank = base_rank;
    if spins >= 0.25 {
        rank = rank.max(1);
    }
    // Already sore from the fall + any spin at all → completely dizzy.
    if spins >= 0.35 && base_rank >= 2 {
        rank = 3;
    }
    if spins >= 0.75 {
        rank = 3;
    }
    let (level, base_settle) = match rank {
        0 => ("soft", 500),
        1 => ("medium", 1600),
        2 => ("hard", 2800),
        _ => ("extreme", 3400),
    };
    let settle_ms = if rank == 3 {
        let extra_turns = (spins / 0.75 - 1.0).max(0.0);
        (base_settle + (extra_turns * 350.0) as u32).min(6500)
    } else {
        base_settle
    };
    (level, settle_ms)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetWindowPrefs {
    #[serde(default = "default_pet_size")]
    pub size: u32,
    #[serde(default)]
    pub visible: bool,
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    #[serde(default)]
    pub click_through: bool,
    #[serde(default = "default_move_frequency")]
    pub move_frequency: String,
    #[serde(default = "default_pet_skin")]
    pub skin: String,
}

fn default_pet_size() -> u32 {
    DEFAULT_PET_SIZE
}

fn default_move_frequency() -> String {
    "medium".to_string()
}

fn default_pet_skin() -> String {
    "star".to_string()
}

fn normalize_pet_skin(skin: &str) -> String {
    match skin {
        "star" | "dafeiyu" => skin.to_string(),
        _ => default_pet_skin(),
    }
}

fn normalize_move_frequency(frequency: &str) -> String {
    match frequency {
        "low" | "medium" | "high" => frequency.to_string(),
        _ => default_move_frequency(),
    }
}

impl Default for PetWindowPrefs {
    fn default() -> Self {
        Self {
            size: DEFAULT_PET_SIZE,
            visible: false,
            x: None,
            y: None,
            click_through: false,
            move_frequency: default_move_frequency(),
            skin: default_pet_skin(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetWindowState {
    pub visible: bool,
    pub size: u32,
    pub click_through: bool,
    pub move_frequency: String,
    pub skin: String,
}

fn read_prefs(conn: &Connection) -> Result<PetWindowPrefs, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![PET_STATE_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(raw) = raw else {
        return Ok(PetWindowPrefs::default());
    };
    let mut prefs: PetWindowPrefs = serde_json::from_str(&raw).unwrap_or_default();
    prefs.size = prefs.size.clamp(MIN_PET_SIZE, MAX_PET_SIZE);
    prefs.move_frequency = normalize_move_frequency(&prefs.move_frequency);
    prefs.skin = normalize_pet_skin(&prefs.skin);
    Ok(prefs)
}

fn write_prefs(conn: &Connection, prefs: &PetWindowPrefs) -> Result<(), String> {
    let value = serde_json::to_string(prefs).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![PET_STATE_KEY, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn lock_db<'a>(
    state: &'a State<'a, AppState>,
) -> Result<std::sync::MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| "数据库状态已损坏（锁被污染）".to_string())
}

fn default_pet_position(app: &AppHandle, size: u32) -> PhysicalPosition<i32> {
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let pixel_size = (size as f64 * scale).round() as i32;
        let (_, _, right, bottom) = work_area_bounds(&monitor);
        return PhysicalPosition::new(
            right - pixel_size - (24.0 * scale) as i32,
            (bottom - pixel_size).max(monitor.work_area().position.y),
        );
    }
    PhysicalPosition::new(960, 640)
}

fn clamp_pet_position(
    monitor: &tauri::Monitor,
    width: i32,
    height: i32,
    mut position: PhysicalPosition<i32>,
) -> PhysicalPosition<i32> {
    let (left, top, right, bottom) = work_area_bounds(monitor);
    let margin = (12.0 * monitor.scale_factor()).round() as i32;
    let min_x = left + margin;
    let min_y = top + margin;
    let max_x = right - width - margin;
    // 地面 = 可用桌面（任务栏之上）的最低处，窗口底边贴着地面。
    let max_y = bottom - height;
    position.x = if max_x >= min_x {
        position.x.clamp(min_x, max_x)
    } else {
        left
    };
    position.y = if max_y >= min_y {
        position.y.clamp(min_y, max_y)
    } else {
        top
    };
    position
}

fn contains_point(origin_x: i32, origin_y: i32, width: i32, height: i32, x: i32, y: i32) -> bool {
    x >= origin_x && x < origin_x + width && y >= origin_y && y < origin_y + height
}

fn monitor_for_position(
    app: &AppHandle,
    position: PhysicalPosition<i32>,
) -> Option<tauri::Monitor> {
    if let Ok(monitors) = app.available_monitors() {
        for monitor in monitors {
            let origin = monitor.position();
            let area = monitor.size();
            if contains_point(
                origin.x,
                origin.y,
                area.width as i32,
                area.height as i32,
                position.x,
                position.y,
            ) {
                return Some(monitor);
            }
        }
    }
    app.primary_monitor().ok().flatten()
}

fn ensure_pet_window(app: &AppHandle, prefs: &PetWindowPrefs) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        return Ok(window);
    }
    let window =
        WebviewWindowBuilder::new(app, PET_WINDOW_LABEL, WebviewUrl::App("pet.html".into()))
            .title("Polaris Pet")
            .inner_size(prefs.size as f64, prefs.size as f64)
            .min_inner_size(MIN_PET_SIZE as f64, MIN_PET_SIZE as f64)
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .visible(false)
            .focused(false)
            .build()
            .map_err(|e| format!("创建桌宠窗口失败：{e}"))?;
    let mut position = match (prefs.x, prefs.y) {
        (Some(x), Some(y)) => PhysicalPosition::new(x, y),
        _ => default_pet_position(app, prefs.size),
    };
    if let Some(monitor) = monitor_for_position(app, position) {
        let pixel_size = (prefs.size as f64 * monitor.scale_factor()).round() as i32;
        position = clamp_pet_position(&monitor, pixel_size, pixel_size, position);
        // 宠物属于地面：每次窗口创建/恢复都落在可用桌面底部，而不是悬在半空。
        position.y = ground_y_for(&monitor, pixel_size);
    }
    window
        .set_position(position)
        .map_err(|e| format!("设置桌宠位置失败：{e}"))?;
    window
        .set_ignore_cursor_events(prefs.click_through)
        .map_err(|e| format!("设置桌宠鼠标穿透失败：{e}"))?;
    Ok(window)
}

fn current_state(app: &AppHandle, prefs: &PetWindowPrefs) -> PetWindowState {
    let visible = app
        .get_webview_window(PET_WINDOW_LABEL)
        .map(|window| window.is_visible().unwrap_or(false))
        .unwrap_or(false);
    PetWindowState {
        visible,
        size: prefs.size,
        click_through: prefs.click_through,
        move_frequency: prefs.move_frequency.clone(),
        skin: prefs.skin.clone(),
    }
}

#[tauri::command]
pub async fn pet_get_state(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PetWindowState, String> {
    let prefs = {
        let conn = lock_db(&state)?;
        read_prefs(&conn)?
    };
    Ok(current_state(&app, &prefs))
}

#[tauri::command]
pub async fn pet_set_visible(
    app: AppHandle,
    state: State<'_, AppState>,
    visible: bool,
) -> Result<PetWindowState, String> {
    let mut prefs = {
        let conn = lock_db(&state)?;
        read_prefs(&conn)?
    };
    if visible {
        let window = ensure_pet_window(&app, &prefs)?;
        window
            .show()
            .map_err(|e| format!("显示桌宠窗口失败：{e}"))?;
        let _ = window.set_focus();
    } else if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        window
            .hide()
            .map_err(|e| format!("隐藏桌宠窗口失败：{e}"))?;
    }
    prefs.visible = visible;
    {
        let conn = lock_db(&state)?;
        write_prefs(&conn, &prefs)?;
    }
    // The pet window can hide itself with its own close button; let the settings panel
    // (and any other listener) learn the new visibility immediately.
    let _ = app.emit("pet-visibility-changed", visible);
    Ok(current_state(&app, &prefs))
}

#[tauri::command]
pub async fn pet_set_size(
    app: AppHandle,
    state: State<'_, AppState>,
    size: u32,
) -> Result<PetWindowState, String> {
    let size = size.clamp(MIN_PET_SIZE, MAX_PET_SIZE);
    let mut prefs = {
        let conn = lock_db(&state)?;
        read_prefs(&conn)?
    };
    prefs.size = size;
    if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        window
            .set_size(LogicalSize::new(size as f64, size as f64))
            .map_err(|e| format!("调整桌宠大小失败：{e}"))?;
        if let (Ok(Some(monitor)), Ok(position), Ok(outer)) = (
            window.current_monitor(),
            window.outer_position(),
            window.outer_size(),
        ) {
            let mut clamped = clamp_pet_position(
                &monitor,
                outer.width as i32,
                outer.height as i32,
                position,
            );
            // Resizing keeps the pet on the ground; it never leaves it floating mid-air.
            clamped.y = ground_y_for(&monitor, outer.height as i32);
            if clamped.x != position.x || clamped.y != position.y {
                window
                    .set_position(clamped)
                    .map_err(|e| format!("修正桌宠位置失败：{e}"))?;
            }
            prefs.x = Some(clamped.x);
            prefs.y = Some(clamped.y);
        }
    }
    {
        let conn = lock_db(&state)?;
        write_prefs(&conn, &prefs)?;
    }
    Ok(current_state(&app, &prefs))
}

#[tauri::command]
pub async fn pet_save_position(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) else {
        return Ok(());
    };
    let position = window
        .outer_position()
        .map_err(|e| format!("读取桌宠位置失败：{e}"))?;
    let position = if let Ok(Some(monitor)) = window.current_monitor()
        && let Ok(outer) = window.outer_size()
    {
        let clamped =
            clamp_pet_position(&monitor, outer.width as i32, outer.height as i32, position);
        if clamped.x != position.x || clamped.y != position.y {
            window
                .set_position(clamped)
                .map_err(|e| format!("修正桌宠位置失败：{e}"))?;
        }
        clamped
    } else {
        position
    };
    let mut prefs = {
        let conn = lock_db(&state)?;
        read_prefs(&conn)?
    };
    prefs.x = Some(position.x);
    prefs.y = Some(position.y);
    {
        let conn = lock_db(&state)?;
        write_prefs(&conn, &prefs)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn pet_set_click_through(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<PetWindowState, String> {
    let mut prefs = {
        let conn = lock_db(&state)?;
        read_prefs(&conn)?
    };
    if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        window
            .set_ignore_cursor_events(enabled)
            .map_err(|e| format!("设置桌宠鼠标穿透失败：{e}"))?;
    }
    prefs.click_through = enabled;
    {
        let conn = lock_db(&state)?;
        write_prefs(&conn, &prefs)?;
    }
    Ok(current_state(&app, &prefs))
}

#[tauri::command]
pub async fn pet_set_move_frequency(
    app: AppHandle,
    state: State<'_, AppState>,
    frequency: String,
) -> Result<PetWindowState, String> {
    if !matches!(frequency.as_str(), "low" | "medium" | "high") {
        return Err("移动频率无效".to_string());
    }
    let mut prefs = {
        let conn = lock_db(&state)?;
        read_prefs(&conn)?
    };
    prefs.move_frequency = frequency.clone();
    {
        let conn = lock_db(&state)?;
        write_prefs(&conn, &prefs)?;
    }
    app.emit("pet-motion-changed", &frequency)
        .map_err(|e| format!("广播移动频率失败：{e}"))?;
    Ok(current_state(&app, &prefs))
}

#[tauri::command]
pub async fn pet_set_skin(
    app: AppHandle,
    state: State<'_, AppState>,
    skin: String,
) -> Result<PetWindowState, String> {
    if !matches!(skin.as_str(), "star" | "dafeiyu") {
        return Err("伙伴形象无效".to_string());
    }
    let mut prefs = {
        let conn = lock_db(&state)?;
        read_prefs(&conn)?
    };
    prefs.skin = skin.clone();
    {
        let conn = lock_db(&state)?;
        write_prefs(&conn, &prefs)?;
    }
    app.emit("pet-skin-changed", &skin)
        .map_err(|e| format!("广播伙伴形象失败：{e}"))?;
    Ok(current_state(&app, &prefs))
}

#[tauri::command]
pub async fn pet_set_dialogue(app: AppHandle, state: String) -> Result<(), String> {
    if !matches!(
        state.as_str(),
        "idle" | "listening" | "thinking" | "talking" | "done" | "error" | "waiting"
    ) {
        return Err("桌宠对话状态无效".to_string());
    }
    app.emit("pet-dialogue-changed", &state)
        .map_err(|e| format!("广播对话状态失败：{e}"))?;
    Ok(())
}

fn next_walk_x(x: i32, min_x: i32, max_x: i32, direction: i32, step: i32) -> (i32, i32) {
    let direction = if direction < 0 { -1 } else { 1 };
    let mut next_x = x + direction * step;
    if next_x <= min_x {
        next_x = min_x;
        return (next_x, 1);
    }
    if next_x >= max_x {
        next_x = max_x;
        return (next_x, -1);
    }
    (next_x, direction)
}

#[tauri::command]
pub async fn pet_walk_step(
    app: AppHandle,
    direction: i32,
    step: Option<f64>,
) -> Result<i32, String> {
    let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) else {
        return Ok(direction);
    };
    if !window.is_visible().unwrap_or(false) {
        return Ok(direction);
    }
    let Some(monitor) = window.current_monitor().ok().flatten() else {
        return Ok(direction);
    };
    if let (Ok(position), Ok(outer)) = (window.outer_position(), window.outer_size()) {
        let (left, _, right, _) = work_area_bounds(&monitor);
        let scale = monitor.scale_factor();
        let margin = (12.0 * scale).round() as i32;
        let min_x = left + margin;
        let max_x = right - outer.width as i32 - margin;
        let logical_step = step.unwrap_or(2.0).clamp(0.0, 24.0);
        if logical_step <= 0.0 {
            return Ok(direction);
        }
        let physical_step = (logical_step * scale).round().max(1.0) as i32;
        let (next_x, next_direction) =
            next_walk_x(position.x, min_x, max_x, direction, physical_step);
        if next_x != position.x {
            window
                .set_position(PhysicalPosition::new(next_x, position.y))
                .map_err(|e| format!("桌宠走动失败：{e}"))?;
        }
        return Ok(next_direction);
    }
    Ok(direction)
}

/// Cancel an in-flight fall (called when the pet is grabbed again).
#[tauri::command]
pub fn pet_cancel_fall() {
    FALL_SEQ.fetch_add(1, Ordering::SeqCst);
}

/// Gravity drop: after the pet is released in mid-air, its bottom edge falls
/// straight down to the bottom of the monitor's usable work area (the ground).
/// The motion is driven here in physical pixels so the window itself moves;
/// on landing the final position is persisted and `pet-landed` is emitted.
#[tauri::command]
pub async fn pet_start_fall(app: AppHandle, spin_revolutions: Option<f64>) -> Result<bool, String> {
    let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) else {
        return Ok(false);
    };
    if !window.is_visible().unwrap_or(false) {
        return Ok(false);
    }
    let Some(monitor) = window.current_monitor().ok().flatten() else {
        return Ok(false);
    };
    let (Ok(position), Ok(outer)) = (window.outer_position(), window.outer_size()) else {
        return Ok(false);
    };
    // This call becomes the only active fall; any earlier loop exits silently.
    let seq = FALL_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let (left, top, right, _) = work_area_bounds(&monitor);
    let scale = monitor.scale_factor();
    let margin = (12.0 * scale).round() as i32;
    let width = outer.width as i32;
    let height = outer.height as i32;
    let min_x = left + margin;
    let max_x = right - width - margin;
    let target_x = if max_x >= min_x {
        position.x.clamp(min_x, max_x)
    } else {
        left
    };
    let target_y = ground_y_for(&monitor, height).max(top);
    let fall_distance = (target_y - position.y).max(0) as f64;
    let gravity = (5200.0 * scale).max(1200.0); // physical px / s²
    let started = Instant::now();
    let mut last_y = position.y;

    if fall_distance < 0.5 {
        // Already on the ground: just clamp horizontally and report a tiny landing.
        let _ = window.set_position(PhysicalPosition::new(target_x, target_y));
    } else {
        loop {
            // A short tick keeps the fall near display refresh rate; the trajectory
            // uses elapsed time, so timer/tween overhead never accumulates.
            tokio::time::sleep(Duration::from_millis(8)).await;
            if FALL_SEQ.load(Ordering::SeqCst) != seq {
                return Ok(false);
            }
            let t = started.elapsed().as_secs_f64();
            let y = ((position.y as f64 + 0.5 * gravity * t * t).min(target_y as f64)) as i32;
            let progress = (((y - position.y) as f64) / fall_distance).clamp(0.0, 1.0);
            let x = position.x + ((target_x - position.x) as f64 * progress).round() as i32;
            if y != last_y || x != position.x {
                let _ = window.set_position(PhysicalPosition::new(x, y));
                last_y = y;
            }
            if y >= target_y || t > 6.0 {
                break;
            }
        }
    }
    if FALL_SEQ.load(Ordering::SeqCst) != seq {
        return Ok(false);
    }
    let _ = window.set_position(PhysicalPosition::new(target_x, target_y));
    {
        let state = app.state::<AppState>();
        let mut prefs = {
            let conn = lock_db(&state)?;
            read_prefs(&conn)?
        };
        prefs.x = Some(target_x);
        prefs.y = Some(target_y);
        let conn = lock_db(&state)?;
        write_prefs(&conn, &prefs)?;
    }
    let ratio = fall_distance / (height.max(1) as f64);
    let spins = spin_revolutions
        .filter(|value| value.is_finite())
        .map(|value| value.abs().min(8.0))
        .unwrap_or(0.0);
    let (level, settle_ms) = landing_level_with_spin(ratio, spins);
    let landing = PetLanding {
        height: fall_distance.round(),
        ratio,
        speed: (2.0 * gravity * fall_distance).sqrt(),
        level,
        settle_ms,
        spin_revolutions: spins,
    };
    let _ = app.emit("pet-landed", landing);
    Ok(true)
}

pub fn restore_on_startup(app: &AppHandle) -> Result<(), String> {
    let prefs = {
        let state = app.state::<AppState>();
        let conn = lock_db(&state)?;
        read_prefs(&conn)?
    };
    if !prefs.visible {
        return Ok(());
    }
    let window = ensure_pet_window(app, &prefs)?;
    window
        .show()
        .map_err(|e| format!("恢复桌宠窗口失败：{e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pet_preferences_default_and_clamp() {
        let default = PetWindowPrefs::default();
        assert_eq!(default.size, DEFAULT_PET_SIZE);
        assert_eq!(default.move_frequency, "medium");
        assert_eq!(default.skin, "star");
        assert!(!default.visible);
        let old_state: PetWindowPrefs = serde_json::from_str("{}").unwrap();
        assert_eq!(old_state.move_frequency, "medium");
        assert_eq!(old_state.skin, "star");
        assert_eq!(normalize_pet_skin("dafeiyu"), "dafeiyu");
        assert_eq!(normalize_pet_skin("unknown"), "star");
        assert_eq!(normalize_move_frequency("low"), "low");
        assert_eq!(normalize_move_frequency("high"), "high");
        assert_eq!(normalize_move_frequency("unknown"), "medium");
        let mut prefs = PetWindowPrefs {
            size: 8,
            ..Default::default()
        };
        prefs.size = prefs.size.clamp(MIN_PET_SIZE, MAX_PET_SIZE);
        assert_eq!(prefs.size, MIN_PET_SIZE);
    }

    #[test]
    fn pet_walk_reverses_at_monitor_edges() {
        assert_eq!(next_walk_x(100, 12, 1000, 1, 3), (103, 1));
        assert_eq!(next_walk_x(100, 12, 1000, -1, 3), (97, -1));
        assert_eq!(next_walk_x(999, 12, 1000, 1, 3), (1000, -1));
        assert_eq!(next_walk_x(12, 12, 1000, -1, 3), (12, 1));
    }

    #[test]
    fn monitor_point_matching_supports_left_side_monitors() {
        assert!(contains_point(-1920, 0, 1920, 1080, -100, 50));
        assert!(contains_point(0, 0, 2560, 1600, 2559, 1599));
        assert!(!contains_point(0, 0, 2560, 1600, 2560, 1599));
        assert!(!contains_point(0, 0, 2560, 1600, 100, -1));
    }

    #[test]
    fn ground_is_the_bottom_of_the_work_area() {
        // 1920×1080 monitor with a 40px taskbar: usable desktop ends at y=1040.
        assert_eq!(ground_y_from_rect((0, 0, 1920, 1040), 280), 760);
        // A window taller than the desktop is pinned to the work-area top.
        assert_eq!(ground_y_from_rect((0, 0, 800, 600), 700), 0);
        // Secondary monitor to the left: ground uses its own physical coordinates.
        assert_eq!(ground_y_from_rect((-1920, 0, 0, 1080), 240), 840);
    }

    #[test]
    fn higher_falls_pick_harder_pain_tiers() {
        assert_eq!(landing_level(0.0), ("soft", 500));
        assert_eq!(landing_level(0.29), ("soft", 500));
        assert_eq!(landing_level(0.30), ("medium", 1600));
        assert_eq!(landing_level(0.84), ("medium", 1600));
        assert_eq!(landing_level(0.85), ("hard", 2800));
        assert_eq!(landing_level(1.54), ("hard", 2800));
        assert_eq!(landing_level(1.55), ("extreme", 3400));
        assert_eq!(landing_level(2.8), ("extreme", 3400));
    }

    #[test]
    fn spinning_while_held_adds_pain_and_turns_more_dizzy() {
        // Same low drop: no spin stays soft; a bit of spin hurts more.
        assert_eq!(landing_level_with_spin(0.1, 0.0).0, "soft");
        assert_eq!(landing_level_with_spin(0.1, 0.25).0, "medium");
        // One full circle or more → dizzy, even from a low height.
        assert_eq!(landing_level_with_spin(0.1, 0.75).0, "extreme");
        assert_eq!(landing_level_with_spin(0.1, -1.4).0, "extreme");
        // Already hard fall + spin → extreme.
        assert_eq!(landing_level_with_spin(1.0, 0.35).0, "extreme");
        // More turns keep adding dizzy recovery time (capped).
        let one = landing_level_with_spin(0.1, 0.75).1;
        let two = landing_level_with_spin(0.1, 1.5).1;
        let three = landing_level_with_spin(0.1, 2.25).1;
        assert!(one < two && two < three);
        assert_eq!(landing_level_with_spin(0.1, 2.25).1, 4100);
        assert_eq!(landing_level_with_spin(0.1, 99.0).1, 6500);
        // Non-finite input never corrupts the tier.
        assert_eq!(landing_level_with_spin(0.1, f64::NAN).0, "soft");
    }
}
