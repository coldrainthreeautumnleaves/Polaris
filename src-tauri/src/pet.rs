use crate::AppState;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

const PET_STATE_KEY: &str = "pet_window_state";
const PET_WINDOW_LABEL: &str = "pet";
const DEFAULT_PET_SIZE: u32 = 176;
const MIN_PET_SIZE: u32 = 112;
const MAX_PET_SIZE: u32 = 320;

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
        let area = monitor.size();
        let origin = monitor.position();
        return PhysicalPosition::new(
            origin.x + area.width as i32 - pixel_size - (24.0 * scale) as i32,
            origin.y + area.height as i32 - pixel_size - (72.0 * scale) as i32,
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
    let origin = monitor.position();
    let area = monitor.size();
    let margin = (12.0 * monitor.scale_factor()).round() as i32;
    let min_x = origin.x + margin;
    let min_y = origin.y + margin;
    let max_x = origin.x + area.width as i32 - width - margin;
    let max_y = origin.y + area.height as i32 - height - margin;
    position.x = if max_x >= min_x {
        position.x.clamp(min_x, max_x)
    } else {
        origin.x
    };
    position.y = if max_y >= min_y {
        position.y.clamp(min_y, max_y)
    } else {
        origin.y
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
            let origin = monitor.position();
            let area = monitor.size();
            let margin = (12.0 * monitor.scale_factor()).round() as i32;
            let max_right = origin.x + area.width as i32 - margin;
            let max_bottom = origin.y + area.height as i32 - margin;
            let mut x = position.x;
            let mut y = position.y;
            if x + outer.width as i32 > max_right {
                x = max_right - outer.width as i32;
            }
            if y + outer.height as i32 > max_bottom {
                y = max_bottom - outer.height as i32;
            }
            if x != position.x || y != position.y {
                window
                    .set_position(PhysicalPosition::new(x, y))
                    .map_err(|e| format!("修正桌宠位置失败：{e}"))?;
                prefs.x = Some(x);
                prefs.y = Some(y);
            }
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
        let origin = monitor.position();
        let area = monitor.size();
        let scale = monitor.scale_factor();
        let margin = (12.0 * scale).round() as i32;
        let min_x = origin.x + margin;
        let max_x = origin.x + area.width as i32 - outer.width as i32 - margin;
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
}
