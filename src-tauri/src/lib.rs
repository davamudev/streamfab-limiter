mod autostart;
mod config;
mod engine;
mod history;
mod limiter;
mod packet;
mod schedule;
mod shaper;
mod sni;
mod streamfab;
mod windivert;

use config::Config;
use engine::{ConnTraffic, Engine, HostInfo, Sampler, ServiceDef};
use schedule::{Effective, GLOBAL, NextChange};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder, WindowEvent, Wry};
use tauri_plugin_notification::NotificationExt as _;

/// Idioma actual de los textos generados en Rust (avisos, bandeja, errores).
static LANG_EN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn set_lang(lang: &str) {
    LANG_EN.store(lang == "en", std::sync::atomic::Ordering::Relaxed);
}

/// Devuelve el texto en el idioma elegido.
pub(crate) fn tr(es: &'static str, en: &'static str) -> &'static str {
    if LANG_EN.load(std::sync::atomic::Ordering::Relaxed) { en } else { es }
}

const HISTORY_LEN: usize = 240; // 2 minutos a 500 ms
const TICK: Duration = Duration::from_millis(500);
const PRESETS: [u64; 5] = [1_000_000, 2_000_000, 5_000_000, 10_000_000, 20_000_000];

// ---------------------------------------------------------------------------
// Estado
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
struct SfStatus {
    running: bool,
    dir: Option<String>,
    processes: usize,
    /// StreamFab sigue apuntando al proxy de la versión anterior.
    old_proxy: bool,
    can_restore: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineStatus {
    /// "running" | "idle" | "error"
    state: &'static str,
    error: Option<String>,
    admin: bool,
    flows: usize,
    dropped: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServiceTick {
    id: String,
    down: u64,
    limit: Option<u64>,
    rule_id: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Tick {
    t: i64,
    down: u64,
    up: u64,
    active_conns: usize,
    enabled: bool,
    global: Effective,
    /// Límite que se está aplicando de verdad al tráfico actual (global o de módulo).
    applied: Applied,
    next: Option<NextChange>,
    services: Vec<ServiceTick>,
    conns: Vec<ConnTraffic>,
    streamfab: SfStatus,
    engine: EngineStatus,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Applied {
    limit: Option<u64>,
    /// true si el límite viene de uno o varios módulos y no del general.
    from_services: bool,
    /// Módulos que están limitando ahora (con su límite).
    services: Vec<AppliedService>,
    rule_id: Option<String>,
    /// Velocidad del tráfico sujeto a este límite (para la barra de uso).
    down: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppliedService {
    id: String,
    limit: Option<u64>,
    rule_id: Option<String>,
}

/// Velocidad media mínima (bytes/s) para considerar que un módulo está descargando.
const ACTIVE_SERVICE_BPS: f64 = 50_000.0;
/// El tráfico sin módulo sólo cuenta si supera esto y una parte relevante del total.
const UNCLASSIFIED_MIN_BPS: f64 = 150_000.0;
const UNCLASSIFIED_MIN_SHARE: f64 = 0.25;
/// Muestras (de 500 ms) que se promedian: 4 segundos. Una ventana fija, a diferencia
/// de una media exponencial, olvida del todo una descarga 4 s después de acabar.
const ACTIVITY_WINDOW: usize = 8;

#[derive(Default)]
struct Window(VecDeque<u64>);

impl Window {
    fn push(&mut self, v: u64) {
        self.0.push_back(v);
        while self.0.len() > ACTIVITY_WINDOW {
            self.0.pop_front();
        }
    }
    fn mean(&self) -> f64 {
        if self.0.is_empty() { 0.0 } else { self.0.iter().sum::<u64>() as f64 / self.0.len() as f64 }
    }
}

/// Actualiza las medias de actividad usadas para decidir qué límite se muestra.
fn update_activity(inner: &mut Inner, sample: &engine::TrafficSample) {
    let ids: Vec<String> = inner.cfg.services.iter().map(|s| s.id.clone()).collect();
    inner.activity.retain(|id, _| ids.contains(id));
    for id in ids {
        let v = sample.services.get(&id).copied().unwrap_or(0);
        inner.activity.entry(id).or_default().push(v);
    }
    let classified: u64 = sample.services.values().sum();
    inner.unclassified.push(sample.down.saturating_sub(classified));
    inner.total.push(sample.down);
}

/// Calcula el límite efectivo sobre el tráfico actual: si todo lo que se descarga
/// pertenece a módulos con límite propio más bajo que el general, manda la suma
/// de esos límites; si no, el general.
fn applied_limit(inner: &Inner, sample: &engine::TrafficSample) -> Applied {
    if !inner.cfg.enabled {
        return Applied { limit: None, from_services: false, services: Vec::new(), rule_id: None, down: sample.down };
    }
    let active: Vec<(&String, &Effective)> = inner
        .activity
        .iter()
        .filter(|(_, w)| w.mean() >= ACTIVE_SERVICE_BPS)
        .filter_map(|(id, _)| inner.service_eff.get(id).map(|e| (id, e)))
        .collect();
    // Módulos descargando ahora, en el orden de la lista (también los que van sin límite).
    let mut services: Vec<AppliedService> = active
        .iter()
        .map(|(id, e)| AppliedService { id: (*id).clone(), limit: e.limit, rule_id: e.rule_id.clone() })
        .collect();
    let pos = |id: &str| inner.cfg.services.iter().position(|s| s.id == id).unwrap_or(usize::MAX);
    services.sort_by_key(|s| pos(&s.id));

    let global = Applied {
        limit: inner.global_eff.limit,
        from_services: false,
        services: services.clone(),
        rule_id: inner.global_eff.rule_id.clone(),
        down: sample.down,
    };
    let unclassified = inner.unclassified.mean();
    let unclassified_matters =
        unclassified >= UNCLASSIFIED_MIN_BPS && unclassified >= UNCLASSIFIED_MIN_SHARE * inner.total.mean();
    if active.is_empty() || unclassified_matters || active.iter().any(|(_, e)| e.limit.is_none()) {
        return global;
    }
    let sum: u64 = active.iter().filter_map(|(_, e)| e.limit).sum();
    if global.limit.is_some_and(|g| g <= sum) {
        return global;
    }
    let single = active.len() == 1;
    let down = services.iter().map(|s| sample.services.get(&s.id).copied().unwrap_or(0)).sum();
    Applied {
        limit: Some(sum),
        from_services: true,
        rule_id: if single { active[0].1.rule_id.clone() } else { None },
        services,
        down,
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistPoint {
    t: i64,
    down: u64,
    limit: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    config: Config,
    tick: Option<Tick>,
    history: Vec<HistPoint>,
    /// Dominios predeterminados de cada módulo (no se guardan en la configuración).
    builtin_domains: HashMap<String, Vec<String>>,
}

struct Inner {
    cfg: Config,
    divert: Option<shaper::DivertEngine>,
    engine_error: Option<String>,
    last_start_attempt: Option<std::time::Instant>,
    lib: Option<Arc<windivert::Lib>>,
    elevated: bool,
    global_eff: Effective,
    service_eff: HashMap<String, Effective>,
    next: Option<NextChange>,
    sf: SfStatus,
    history: VecDeque<HistPoint>,
    last_tick: Option<Tick>,
    /// Velocidades recientes por módulo, sin módulo y total.
    activity: HashMap<String, Window>,
    unclassified: Window,
    total: Window,
    tray_hint_shown: bool,
}

struct AppState {
    inner: Mutex<Inner>,
    engine: Arc<Engine>,
    cfg_path: PathBuf,
    toggle_item: Mutex<Option<CheckMenuItem<Wry>>>,
    /// Historial por minuto (aparte de `inner` para no alargar ese bloqueo).
    recorder: Mutex<history::Recorder>,
}

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------

fn fmt_rate(limit: Option<u64>) -> String {
    match limit {
        None => tr("sin límite", "unlimited").into(),
        Some(b) => {
            let mb = b as f64 / 1_000_000.0;
            let s = if mb >= 10.0 || (mb.fract()).abs() < 0.05 {
                format!("{:.0}", mb)
            } else {
                format!("{:.1}", mb)
            };
            if LANG_EN.load(std::sync::atomic::Ordering::Relaxed) {
                format!("{s} MB/s")
            } else {
                format!("{} MB/s", s.replace('.', ","))
            }
        }
    }
}

fn fmt_speed(b: u64) -> String {
    let mb = b as f64 / 1_000_000.0;
    let s = format!("{:.1} MB/s", mb);
    if LANG_EN.load(std::sync::atomic::Ordering::Relaxed) { s } else { s.replace('.', ",") }
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    if let Some(conf) = app.config().app.windows.iter().find(|w| w.label == "main") {
        if let Ok(w) = WebviewWindowBuilder::from_config(app, conf).and_then(|b| b.build()) {
            let _ = w.set_focus();
        }
    }
}

fn sync_engine_services(engine: &Engine, cfg: &Config) {
    let domains: Vec<Vec<String>> = cfg.services.iter().map(|s| s.effective_domains()).collect();
    let defs: Vec<ServiceDef> = cfg
        .services
        .iter()
        .zip(&domains)
        .map(|(s, d)| ServiceDef { id: &s.id, domains: d })
        .collect();
    engine.set_services(&defs);
}

/// Recalcula límites efectivos y los aplica al motor. Devuelve los cambios
/// (para avisar) si `report` es true.
fn apply_limits(app: &AppHandle, report: bool) {
    let st = app.state::<AppState>();
    let now = chrono::Local::now().naive_local();
    let mut messages = Vec::new();
    {
        let mut inner = st.inner.lock().unwrap();
        let cfg = inner.cfg.clone();
        let seed = cfg.seed();
        let g = schedule::effective(&cfg.rules, GLOBAL, cfg.global_default, &now, seed);
        // Sólo se avisa al entrar o salir de una franja, no en cada salto de una aleatoria.
        if report && g.limit != inner.global_eff.limit && g.rule_id != inner.global_eff.rule_id {
            messages.push(format!("{} {}", tr("StreamFab limitado a", "StreamFab limited to"), fmt_rate(g.limit)));
        }
        st.engine.global.set_limit(if cfg.enabled { g.limit } else { None });
        inner.global_eff = g;
        inner.next = schedule::next_change(&cfg.rules, GLOBAL, cfg.global_default, &now, seed);

        let mut map = HashMap::new();
        for s in &cfg.services {
            let e = schedule::effective(&cfg.rules, &s.id, cfg.limit_for(&s.id), &now, seed);
            if report {
                if let Some(prev) = inner.service_eff.get(&s.id) {
                    if prev.limit != e.limit && prev.rule_id != e.rule_id {
                        messages.push(format!("{}: {}", s.name, fmt_rate(e.limit)));
                    }
                }
            }
            st.engine.set_service_limit(&s.id, if cfg.enabled { e.limit } else { None });
            map.insert(s.id.clone(), e);
        }
        inner.service_eff = map;
        if !(cfg.notify_changes && cfg.enabled) {
            messages.clear();
        }
    }
    if !messages.is_empty() {
        let time = chrono::Local::now().format("%H:%M").to_string();
        notify(app, &format!("{time} · {}", tr("Cambio de franja", "Schedule change")), &messages.join("\n"));
    }
}

fn save_cfg(st: &AppState, cfg: &Config) {
    let _ = config::save(&st.cfg_path, cfg);
}

fn sync_tray(app: &AppHandle) {
    let st = app.state::<AppState>();
    let enabled = st.inner.lock().unwrap().cfg.enabled;
    if let Some(item) = st.toggle_item.lock().unwrap().as_ref() {
        let _ = item.set_checked(enabled);
    }
}

fn sync_autostart(wanted: bool) {
    if cfg!(debug_assertions) || !streamfab::is_elevated() {
        return; // no registrar el ejecutable de desarrollo
    }
    if wanted {
        // Se recrea siempre para que apunte a la ruta actual del programa
        // (cambia, por ejemplo, al pasar de la instalación de usuario a Archivos de programa).
        let _ = autostart::enable();
    } else if autostart::is_enabled() {
        autostart::disable();
    }
}

/// Cambia la configuración desde la bandeja (sin pasar por la interfaz).
fn update_config(app: &AppHandle, f: impl FnOnce(&mut Config)) {
    let st = app.state::<AppState>();
    let cfg = {
        let mut inner = st.inner.lock().unwrap();
        f(&mut inner.cfg);
        inner.cfg.clone()
    };
    save_cfg(&st, &cfg);
    apply_limits(app, false);
    sync_tray(app);
    let _ = app.emit("config", &cfg);
}

// ---------------------------------------------------------------------------
// Bucle principal
// ---------------------------------------------------------------------------

/// Detecta StreamFab, arranca o para el motor y actualiza sus procesos.
/// Devuelve true si StreamFab se acaba de abrir.
fn check_streamfab(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    let known_dir = st.inner.lock().unwrap().cfg.streamfab_dir.clone();
    let snap = streamfab::snapshot(known_dir.as_deref());
    let proxy_value = streamfab::read_netproxy();
    let old_proxy = proxy_value.as_deref().is_some_and(|v| v.contains("127.0.0.1"));

    let mut changed_cfg = None;
    let mut to_stop = None;
    let just_started;
    {
        let mut inner = st.inner.lock().unwrap();
        if snap.dir.is_some() && snap.dir != inner.cfg.streamfab_dir {
            inner.cfg.streamfab_dir = snap.dir.clone();
            changed_cfg = Some(inner.cfg.clone());
        }
        just_started = snap.running && !inner.sf.running;
        inner.sf = SfStatus {
            running: snap.running,
            dir: snap.dir.clone(),
            processes: snap.pids.len(),
            old_proxy,
            can_restore: old_proxy && !snap.running,
        };

        if snap.running {
            if let Some(d) = &inner.divert {
                if d.is_alive() {
                    d.set_targets(snap.pids.clone());
                } else {
                    to_stop = inner.divert.take();
                    // Termina en «…» para reconocerlo al limpiar el error.
                    inner.engine_error = Some(
                        tr("El limitador se detuvo inesperadamente; reiniciando…", "The limiter stopped unexpectedly; restarting…").into(),
                    );
                }
            }
            let retry = inner.last_start_attempt.is_none_or(|t| t.elapsed() > Duration::from_secs(20));
            if inner.divert.is_none() && to_stop.is_none() && retry {
                inner.last_start_attempt = Some(std::time::Instant::now());
                let lib = match inner.lib.clone() {
                    Some(l) => Ok(l),
                    None => windivert::Lib::load().inspect(|l| inner.lib = Some(l.clone())),
                };
                match lib.and_then(|l| shaper::DivertEngine::start(st.engine.clone(), &l, snap.pids.clone())) {
                    Ok(d) => {
                        inner.divert = Some(d);
                        inner.engine_error = None;
                    }
                    Err(e) => inner.engine_error = Some(e),
                }
            }
        } else {
            to_stop = inner.divert.take();
            inner.last_start_attempt = None;
            if inner.engine_error.as_deref().is_some_and(|e| e.ends_with('…')) {
                inner.engine_error = None;
            }
        }
    }
    if let Some(d) = to_stop {
        d.stop();
        if !snap.running {
            // StreamFab cerrado: el driver no hace falta hasta la próxima vez.
            windivert::unload_driver();
        }
    }
    if let Some(cfg) = changed_cfg {
        save_cfg(&st, &cfg);
    }
    just_started
}

fn build_tick(app: &AppHandle, sample: engine::TrafficSample) -> Tick {
    let st = app.state::<AppState>();
    let mut inner = st.inner.lock().unwrap();
    let services = inner
        .cfg
        .services
        .iter()
        .map(|s| {
            let e = inner.service_eff.get(&s.id);
            ServiceTick {
                id: s.id.clone(),
                down: sample.services.get(&s.id).copied().unwrap_or(0),
                limit: e.and_then(|e| e.limit),
                rule_id: e.and_then(|e| e.rule_id.clone()),
            }
        })
        .collect();
    update_activity(&mut inner, &sample);
    let applied = applied_limit(&inner, &sample);
    let tick = Tick {
        applied,
        t: chrono::Local::now().timestamp_millis(),
        down: sample.down,
        up: sample.up,
        active_conns: sample.active_conns,
        enabled: inner.cfg.enabled,
        global: inner.global_eff.clone(),
        next: inner.next.clone(),
        services,
        conns: sample.conns,
        streamfab: inner.sf.clone(),
        engine: EngineStatus {
            state: if inner.divert.is_some() {
                "running"
            } else if inner.engine_error.is_some() && inner.sf.running {
                "error"
            } else {
                "idle"
            },
            error: inner.engine_error.clone(),
            admin: inner.elevated,
            flows: inner.divert.as_ref().map_or(0, |d| d.flows()),
            dropped: inner.divert.as_ref().map_or(0, |d| d.dropped()),
        },
    };
    // Para el historial: el límite que debía tener cada módulo (el suyo o el general, el más bajo).
    let lower = |a: Option<u64>, b: Option<u64>| match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let on = inner.cfg.enabled;
    let mut entries: Vec<(String, u64, Option<u64>)> = tick
        .services
        .iter()
        .map(|s| (s.id.clone(), s.down, if on { lower(s.limit, inner.global_eff.limit) } else { None }))
        .collect();
    entries.push((history::TOTAL.to_string(), tick.down, if on { tick.applied.limit } else { None }));

    let limit = tick.applied.limit;
    inner.history.push_back(HistPoint { t: tick.t, down: tick.down, limit });
    while inner.history.len() > HISTORY_LEN {
        inner.history.pop_front();
    }
    inner.last_tick = Some(tick.clone());
    drop(inner);
    let refs: Vec<(&str, u64, Option<u64>)> = entries.iter().map(|(id, d, l)| (id.as_str(), *d, *l)).collect();
    st.recorder.lock().unwrap().record(tick.t, &refs);
    tick
}

async fn run_loop(app: AppHandle) {
    let engine = app.state::<AppState>().engine.clone();
    let mut sampler = Sampler::new(&engine);
    let mut interval = tokio::time::interval(TICK);
    let mut n: u64 = 0;
    check_streamfab(&app);
    loop {
        interval.tick().await;
        n += 1;
        if n % 2 == 0 {
            apply_limits(&app, true);
        }
        if n % 4 == 0 && check_streamfab(&app) {
            let (notify_on, open, limit, enabled) = {
                let st = app.state::<AppState>();
                let i = st.inner.lock().unwrap();
                (i.cfg.notify_streamfab, i.cfg.open_on_streamfab, i.global_eff.limit, i.cfg.enabled)
            };
            if notify_on {
                let body = if enabled {
                    format!("{} {}", tr("Límite actual:", "Current limit:"), fmt_rate(limit))
                } else {
                    tr("El limitador está en pausa", "The limiter is paused").into()
                };
                notify(&app, tr("StreamFab detectado", "StreamFab detected"), &body);
            }
            if open {
                show_main(&app);
            }
        }
        let sample = sampler.sample(&engine, 60);
        let tick = build_tick(&app, sample);
        if n % 2 == 0 {
            if let Some(tray) = app.tray_by_id("main") {
                let lim = if tick.enabled { fmt_rate(tick.applied.limit) } else { tr("en pausa", "paused").into() };
                let _ = tray.set_tooltip(Some(format!(
                    "StreamFab Limiter\n{} {lim}\n{} {}",
                    tr("Límite:", "Limit:"),
                    tr("Ahora:", "Now:"),
                    fmt_speed(tick.down)
                )));
            }
        }
        let _ = app.emit("tick", &tick);
    }
}

// ---------------------------------------------------------------------------
// Comandos
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_snapshot(state: tauri::State<'_, AppState>) -> Snapshot {
    let inner = state.inner.lock().unwrap();
    Snapshot {
        config: inner.cfg.clone(),
        tick: inner.last_tick.clone(),
        history: inner.history.iter().cloned().collect(),
        builtin_domains: config::builtin_domain_map(),
    }
}

/// Velocidad por minuto de un módulo (o de todo StreamFab con `"*"`) en las últimas `hours` horas.
#[tauri::command]
fn get_usage_history(state: tauri::State<'_, AppState>, service: String, hours: u32) -> Vec<history::UsagePoint> {
    let hours = hours.clamp(1, history::RETENTION_DAYS as u32 * 24) as i64;
    let from = chrono::Local::now().timestamp_millis() - hours * 3_600_000;
    state.recorder.lock().unwrap().query(&service, from)
}

#[tauri::command]
async fn save_config(app: AppHandle, config: Config) -> Result<Config, String> {
    let cfg = config.normalize()?;
    let st = app.state::<AppState>();
    let mut lang_changed = false;
    let autostart_changed = {
        let mut inner = st.inner.lock().unwrap();
        let old = std::mem::replace(&mut inner.cfg, cfg.clone());
        // Estos campos los gestiona el backend.
        inner.cfg.streamfab_dir = old.streamfab_dir.clone();
        inner.cfg.streamfab_previous_line = old.streamfab_previous_line.clone();
        inner.cfg.first_run_done = old.first_run_done;
        inner.cfg.defaults_version = old.defaults_version;
        inner.cfg.random_seed = old.random_seed.clone();
        if old.language != cfg.language {
            set_lang(&cfg.language);
            lang_changed = true;
        }
        old.autostart != cfg.autostart
    };
    let cfg = st.inner.lock().unwrap().cfg.clone();
    config::save(&st.cfg_path, &cfg).map_err(|e| format!("{} {e}", tr("No se pudo guardar:", "Could not save:")))?;
    sync_engine_services(&st.engine, &cfg);
    let result = cfg.clone();
    if autostart_changed {
        tauri::async_runtime::spawn_blocking(move || sync_autostart(cfg.autostart));
    }
    apply_limits(&app, false);
    if lang_changed {
        refresh_tray_menu(&app);
    }
    sync_tray(&app);
    Ok(result)
}

#[tauri::command]
fn get_hosts(state: tauri::State<'_, AppState>) -> Vec<HostInfo> {
    state.engine.hosts()
}

/// Quita de StreamFab el proxy que configuraba la versión anterior.
#[tauri::command]
fn streamfab_restore(app: AppHandle) -> Result<(), String> {
    if streamfab::is_running() {
        return Err(tr("Cierra StreamFab antes de cambiar su configuración.", "Close StreamFab before changing its settings.").into());
    }
    let st = app.state::<AppState>();
    let previous = st.inner.lock().unwrap().cfg.streamfab_previous_line.clone();
    let value = previous
        .filter(|v| !v.contains("127.0.0.1"))
        .unwrap_or_else(|| streamfab::DIRECT_LINE.to_string());
    streamfab::write_netproxy(&value).map_err(|e| format!("{} {e}", tr("No se pudo escribir StreamFab.ini:", "Could not write StreamFab.ini:")))?;
    check_streamfab(&app);
    Ok(())
}

#[tauri::command]
fn open_window(app: AppHandle) {
    show_main(&app);
}

// ---------------------------------------------------------------------------
// Bandeja
// ---------------------------------------------------------------------------

fn build_menu(app: &AppHandle, enabled: bool) -> tauri::Result<Menu<Wry>> {
    let open = MenuItem::with_id(app, "open", tr("Abrir StreamFab Limiter", "Open StreamFab Limiter"), true, None::<&str>)?;
    let toggle = CheckMenuItem::with_id(app, "toggle", tr("Limitador activo", "Limiter active"), true, enabled, None::<&str>)?;
    let mut preset_items = Vec::new();
    for p in PRESETS {
        preset_items.push(MenuItem::with_id(app, format!("preset:{p}"), fmt_rate(Some(p)), true, None::<&str>)?);
    }
    preset_items.push(MenuItem::with_id(app, "preset:none", tr("Sin límite", "Unlimited"), true, None::<&str>)?);
    let refs: Vec<&dyn tauri::menu::IsMenuItem<Wry>> =
        preset_items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<Wry>).collect();
    let presets = Submenu::with_id_and_items(app, "presets", tr("Límite por defecto", "Default limit"), true, &refs)?;
    let quit = MenuItem::with_id(app, "quit", tr("Salir", "Quit"), true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &sep1, &toggle, &presets, &sep2, &quit])?;

    *app.state::<AppState>().toggle_item.lock().unwrap() = Some(toggle);
    Ok(menu)
}

/// Rehace el menú de la bandeja (p. ej. tras cambiar el idioma).
fn refresh_tray_menu(app: &AppHandle) {
    let enabled = app.state::<AppState>().inner.lock().unwrap().cfg.enabled;
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), build_menu(app, enabled)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn build_tray(app: &AppHandle, enabled: bool) -> tauri::Result<()> {
    let menu = build_menu(app, enabled)?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("StreamFab Limiter")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id.as_ref();
            match id {
                "open" => show_main(app),
                "quit" => app.exit(0),
                "toggle" => update_config(app, |c| c.enabled = !c.enabled),
                _ => {
                    if let Some(p) = id.strip_prefix("preset:") {
                        let limit = p.parse::<u64>().ok();
                        update_config(app, |c| {
                            c.global_default = limit;
                            c.enabled = true;
                        });
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Arranque
// ---------------------------------------------------------------------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let minimized = std::env::args().any(|a| a == "--minimized");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let cfg_path = app.path().app_config_dir()?.join("config.json");
            let recorder = history::Recorder::load(
                Some(cfg_path.with_file_name("history.jsonl")),
                chrono::Local::now().timestamp_millis(),
            );
            let mut cfg = config::load(&cfg_path);
            let first_run = !cfg.first_run_done;
            cfg.first_run_done = true;
            let _ = config::save(&cfg_path, &cfg);

            let engine = Arc::new(Engine::new());
            sync_engine_services(&engine, &cfg);
            let enabled = cfg.enabled;
            let autostart = cfg.autostart;
            set_lang(&cfg.language);
            app.manage(AppState {
                inner: Mutex::new(Inner {
                    cfg,
                    divert: None,
                    engine_error: None,
                    last_start_attempt: None,
                    lib: None,
                    elevated: streamfab::is_elevated(),
                    global_eff: Effective { limit: None, rule_id: None },
                    service_eff: HashMap::new(),
                    next: None,
                    sf: SfStatus::default(),
                    history: VecDeque::new(),
                    last_tick: None,
                    activity: HashMap::new(),
                    unclassified: Window::default(),
                    total: Window::default(),
                    tray_hint_shown: false,
                }),
                engine,
                cfg_path,
                toggle_item: Mutex::new(None),
                recorder: Mutex::new(recorder),
            });

            apply_limits(&handle, false);
            build_tray(&handle, enabled)?;
            std::thread::spawn(move || {
                autostart::remove_legacy_run_key();
                // Primera ejecución, o la tarea se perdió (p. ej. tras reinstalar).
                if first_run || autostart {
                    sync_autostart(autostart);
                }
            });

            let h = handle.clone();
            tauri::async_runtime::spawn(run_loop(h));

            if !minimized {
                show_main(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                let app = window.app_handle();
                let st = app.state::<AppState>();
                let (to_tray, hint) = {
                    let mut i = st.inner.lock().unwrap();
                    let hint = i.cfg.close_to_tray && !i.tray_hint_shown;
                    i.tray_hint_shown = true;
                    (i.cfg.close_to_tray, hint)
                };
                if !to_tray {
                    app.exit(0);
                } else if hint {
                    notify(
                        app,
                        tr("StreamFab Limiter sigue activo", "StreamFab Limiter is still running"),
                        tr(
                            "Sigue limitando desde la bandeja del sistema. Usa «Salir» en su menú para cerrarlo.",
                            "It keeps limiting from the system tray. Use “Quit” in its menu to close it.",
                        ),
                    );
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_config,
            get_hosts,
            get_usage_history,
            streamfab_restore,
            open_window
        ])
        .build(tauri::generate_context!())
        .expect("error al iniciar StreamFab Limiter");

    app.run(|app, event| match event {
        RunEvent::ExitRequested { code: None, api, .. } => {
            // Cerrar la ventana no cierra la app: sigue en la bandeja.
            api.prevent_exit();
        }
        RunEvent::Exit => {
            app.state::<AppState>().recorder.lock().unwrap().flush();
            let d = app.state::<AppState>().inner.lock().unwrap().divert.take();
            if let Some(d) = d {
                d.stop();
            }
            windivert::unload_driver();
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inner(global: Option<u64>, netflix: Option<u64>, disney: Option<u64>) -> Inner {
        let mut cfg = Config::default();
        cfg.global_default = global;
        let mut service_eff = HashMap::new();
        service_eff.insert("netflix".to_string(), Effective { limit: netflix, rule_id: None });
        service_eff.insert("disney".to_string(), Effective { limit: disney, rule_id: None });
        Inner {
            cfg,
            divert: None,
            engine_error: None,
            last_start_attempt: None,
            lib: None,
            elevated: true,
            global_eff: Effective { limit: global, rule_id: None },
            service_eff,
            next: None,
            sf: SfStatus::default(),
            history: VecDeque::new(),
            last_tick: None,
            tray_hint_shown: false,
            activity: HashMap::new(),
            unclassified: Window::default(),
            total: Window::default(),
        }
    }

    fn sample(netflix: u64, disney: u64, other: u64) -> engine::TrafficSample {
        let mut s = engine::TrafficSample { down: netflix + disney + other, ..Default::default() };
        s.services.insert("netflix".into(), netflix);
        s.services.insert("disney".into(), disney);
        s
    }

    fn feed(i: &mut Inner, s: &engine::TrafficSample, n: usize) -> Applied {
        for _ in 0..n {
            update_activity(i, s);
        }
        applied_limit(i, s)
    }

    #[test]
    fn netflix_alone_shows_module_limit() {
        let mut i = inner(None, Some(1_000_000), None);
        let a = feed(&mut i, &sample(1_000_000, 0, 60_000), 8);
        assert!(a.from_services);
        assert_eq!(a.limit, Some(1_000_000));
        assert_eq!(a.services.len(), 1);
    }

    #[test]
    fn mixed_with_unlimited_lists_both_modules() {
        let mut i = inner(None, Some(1_000_000), None);
        let a = feed(&mut i, &sample(1_000_000, 40_000_000, 0), 8);
        assert!(!a.from_services);
        assert_eq!(a.limit, None);
        let ids: Vec<&str> = a.services.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["netflix", "disney"]);
    }

    #[test]
    fn returns_to_module_limit_within_4s_after_other_ends() {
        let mut i = inner(None, Some(1_000_000), None);
        feed(&mut i, &sample(1_000_000, 40_000_000, 0), 60);
        // Disney termina: en 4 s (8 muestras) vuelve a mostrarse el límite de Netflix.
        let a = feed(&mut i, &sample(1_000_000, 0, 0), ACTIVITY_WINDOW);
        assert!(a.from_services);
        assert_eq!(a.limit, Some(1_000_000));
    }

    #[test]
    fn small_unclassified_traffic_does_not_hide_module() {
        let mut i = inner(Some(5_000_000), None, Some(1_000_000));
        let a = feed(&mut i, &sample(0, 1_000_000, 120_000), 8);
        assert!(a.from_services);
        assert_eq!(a.limit, Some(1_000_000));
    }
}
