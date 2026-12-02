//! Live system metrics for the Metrics widget.
//!
//! * CPU / RAM / per-app CPU+memory ... `sysinfo`
//! * GPU usage + per-app GPU ......... Windows "GPU Engine" performance counters (PDH),
//!   the same source Task Manager uses (any vendor)
//! * CPU / GPU temperature ........... read from LibreHardwareMonitor's built-in web server
//!   (`http://127.0.0.1:<port>/data.json`), if it is running

use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use sysinfo::{Pid, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::Store;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct TopApp {
    pub name: String,
    pub value: f64,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub cpu: f64,
    pub ram_pct: f64,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub gpu: Option<f64>,
    #[serde(rename = "gpu3d")]
    pub gpu_3d: Option<f64>,
    pub gpu_codec: Option<f64>,
    pub gpu_engine_types: Vec<String>,
    pub cpu_temp: Option<f64>,
    pub gpu_temp: Option<f64>,
    /// true when LibreHardwareMonitor's web server answered
    pub lhm: bool,
    /// % of total CPU
    pub top_cpu: Vec<TopApp>,
    /// % GPU engine utilisation
    pub top_gpu: Vec<TopApp>,
    /// bytes
    pub top_mem: Vec<TopApp>,
}

static LAST: Mutex<Option<Snapshot>> = Mutex::new(None);
static HISTORY: Mutex<VecDeque<Snapshot>> = Mutex::new(VecDeque::new());
pub fn history() -> Vec<Snapshot> {
    HISTORY.lock().unwrap().iter().cloned().collect()
}
static STARTED: AtomicBool = AtomicBool::new(false);

pub fn last() -> Option<Snapshot> {
    LAST.lock().unwrap().clone()
}

/// Starts the sampler thread once. It idles (no work) while no Metrics widget exists.
pub fn start(app: AppHandle) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        let mut tick: u32 = 0;
        let mut last_port: u16 = 0;
        let mut temps: (Option<f64>, Option<f64>, bool) = (None, None, false);
        // "Top apps" lists need a scan of every process. Keep the last lists and only rescan
        // while something that shows them is open (a popup, Home, a Start Companion panel),
        // plus every ~5 s so they are fresh when one opens.
        let mut tops: (Vec<TopApp>, Vec<TopApp>, Vec<TopApp>) = Default::default();

        loop {
            let (has_metrics, has_ram, display, port) = {
                let store = app.state::<Store>();
                let s = store.state.lock().unwrap();
                let m = s.widgets.iter().find(|w| w.kind == "metrics" && w.enabled);
                let port = m
                    .and_then(|w| w.config.get("lhmPort").and_then(|v| v.as_u64()))
                    .unwrap_or(8085)
                    .clamp(1, 65535) as u16;
                let has_ram = s.widgets.iter().any(|w| w.kind == "ram" && w.enabled);
                (
                    m.is_some(),
                    has_ram,
                    if s.settings.dock {
                        "appbar"
                    } else if s.settings.undocked_mode == "hidden" {
                        "hidden"
                    } else {
                        "floating"
                    },
                    port,
                )
            };
            let surface_visible = |label: &str| {
                app.get_webview_window(label)
                    .map(|w| w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false))
                    .unwrap_or(false)
            };
            let visible = display == "appbar"
                || (display == "floating" && surface_visible("floating"))
                || surface_visible("hub");
            if !has_metrics {
                HISTORY.lock().unwrap().clear();
            }
            if !(visible && (has_metrics || has_ram)) {
                if !has_metrics && !has_ram {
                    *LAST.lock().unwrap() = None;
                }
                std::thread::sleep(Duration::from_millis(1500));
                continue;
            }

            sys.refresh_cpu_usage();
            sys.refresh_memory();
            let details_open = surface_visible("popup")
                || surface_visible("hub")
                || app
                    .webview_windows()
                    .iter()
                    .any(|(label, w)| label.starts_with("companion") && w.is_visible().unwrap_or(false));
            let scan = details_open || tick.is_multiple_of(8);
            if scan {
                sys.refresh_processes(ProcessesToUpdate::All, true);
            }
            let ncpu = sys.cpus().len().max(1) as f64;

            let (gpu_total, gpu_3d, gpu_codec, gpu_by, gpu_engine_types) = if has_metrics {
                gpu_usage(&sys)
            } else {
                (None, None, None, HashMap::new(), Vec::new())
            };
            if scan {
                let mut cpu_by: HashMap<String, f64> = HashMap::new();
                let mut mem_by: HashMap<String, f64> = HashMap::new();
                for p in sys.processes().values() {
                    let name = display_name(&p.name().to_string_lossy());
                    if name.is_empty() || name.eq_ignore_ascii_case("System Idle Process") {
                        continue;
                    }
                    *cpu_by.entry(name.clone()).or_default() += p.cpu_usage() as f64 / ncpu;
                    *mem_by.entry(name).or_default() += p.memory() as f64;
                }
                tops = (top(cpu_by, 0.1), top(gpu_by, 0.5), top(mem_by, 1.0));
            }

            if has_metrics
                && (last_port != port || tick.is_multiple_of(if temps.2 { 2 } else { 10 }))
            {
                last_port = port;
                temps = match fetch_lhm(port) {
                    Some(json) => {
                        let (c, g) = parse_temps(&json);
                        (c, g, true)
                    }
                    None => (None, None, false),
                };
            }
            tick = tick.wrapping_add(1);

            let total = sys.total_memory() as f64;
            let used = sys.used_memory() as f64;
            let gb = 1024.0 * 1024.0 * 1024.0;
            let snap = Snapshot {
                cpu: sys.global_cpu_usage() as f64,
                ram_pct: if total > 0.0 {
                    used / total * 100.0
                } else {
                    0.0
                },
                ram_used_gb: used / gb,
                ram_total_gb: total / gb,
                gpu: gpu_total,
                gpu_3d,
                gpu_codec,
                gpu_engine_types,
                cpu_temp: has_metrics.then_some(temps.0).flatten(),
                gpu_temp: has_metrics.then_some(temps.1).flatten(),
                lhm: has_metrics && temps.2,
                top_cpu: tops.0.clone(),
                top_gpu: tops.1.clone(),
                top_mem: tops.2.clone(),
            };
            *LAST.lock().unwrap() = Some(snap.clone());
            if has_metrics {
                let mut history = HISTORY.lock().unwrap();
                if history.len() >= 60 {
                    history.pop_front();
                }
                history.push_back(snap.clone());
            }
            let _ = app.emit("metrics", snap);
            std::thread::sleep(Duration::from_millis(if has_metrics { 650 } else { 1000 }));
        }
    });
}

fn display_name(raw: &str) -> String {
    let t = raw.trim();
    let lower = t.to_lowercase();
    if lower.ends_with(".exe") {
        t[..t.len() - 4].to_string()
    } else {
        t.to_string()
    }
}

fn top(map: HashMap<String, f64>, min: f64) -> Vec<TopApp> {
    let mut v: Vec<TopApp> = map
        .into_iter()
        .filter(|(_, val)| *val >= min)
        .map(|(name, value)| TopApp { name, value })
        .collect();
    v.sort_by(|a, b| {
        b.value
            .partial_cmp(&a.value)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    v.truncate(5);
    v
}

// ───────────────────────── GPU (PDH "GPU Engine") ─────────────────────────

fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    let rest = &s[i..];
    let j = rest.find(b)?;
    Some(&rest[..j])
}

/// Busiest engine %, 3D %, video-codec %, per-app GPU % and the top GPU apps.
type GpuUsage = (
    Option<f64>,
    Option<f64>,
    Option<f64>,
    HashMap<String, f64>,
    Vec<String>,
);

/// Returns the GPU usage; the percentages are None when the counters are unavailable.
fn gpu_usage(sys: &System) -> GpuUsage {
    let rows = gpu_engines();
    if rows.is_empty() {
        return (None, None, None, HashMap::new(), vec![]);
    }
    let mut engine_totals: HashMap<String, f64> = HashMap::new();
    let mut per_pid: HashMap<u32, f64> = HashMap::new();

    for (name, val) in rows {
        let Some((_, engine)) = name.split_once("_luid_") else {
            continue;
        };
        if !val.is_finite() || val < 0.0 {
            continue;
        }
        *engine_totals
            .entry(engine.to_ascii_lowercase())
            .or_default() += val;
        if let Some(pid) = between(&name, "pid_", "_luid").and_then(|s| s.parse::<u32>().ok()) {
            *per_pid.entry(pid).or_default() += val;
        }
    }

    // Like Task Manager: the busiest engine decides the overall GPU percentage.
    let total = engine_totals
        .values()
        .cloned()
        .fold(0.0_f64, f64::max)
        .min(100.0);

    let mut by_name: HashMap<String, f64> = HashMap::new();
    for (pid, v) in per_pid {
        if let Some(p) = sys.process(Pid::from_u32(pid)) {
            let name = display_name(&p.name().to_string_lossy());
            if !name.is_empty() {
                *by_name.entry(name).or_default() += v.min(100.0);
            }
        }
    }
    let peak = |types: &[&str]| {
        engine_totals
            .iter()
            .filter_map(|(key, v)| {
                let ty = key.split("engtype_").nth(1)?.split('#').next()?;
                types.contains(&ty).then_some(v.min(100.0))
            })
            .reduce(f64::max)
    };
    let mut kinds: Vec<String> = engine_totals
        .keys()
        .filter_map(|k| {
            k.split("engtype_")
                .nth(1)
                .map(|s| s.split('#').next().unwrap_or("").to_string())
        })
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect();
    kinds.sort();
    kinds.dedup();
    (
        Some(total),
        peak(&["3d"]),
        peak(&["videocodec", "videoencode", "videodecode"]),
        by_name,
        kinds,
    )
}

#[cfg(windows)]
fn pdh_values(counter_path: &str, rate: bool) -> Vec<(String, f64)> {
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
    };

    unsafe fn wide_to_string(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0usize;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }

    unsafe {
        let mut query: isize = 0;
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
            return vec![];
        }
        // A fresh query each time re-expands the wildcard, so newly started apps are included.
        let path: Vec<u16> = counter_path
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut counter: isize = 0;
        if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
            PdhCloseQuery(query);
            return vec![];
        }
        if PdhCollectQueryData(query) != 0 {
            PdhCloseQuery(query);
            return vec![];
        }
        if rate {
            std::thread::sleep(Duration::from_millis(300));
            if PdhCollectQueryData(query) != 0 {
                PdhCloseQuery(query);
                return vec![];
            }
        }

        let format_flags = if rate {
            PDH_FMT_DOUBLE
        } else {
            PDH_FMT_DOUBLE | 0x00008000
        }; // PDH_FMT_NOCAP100 for byte counters
        let mut size: u32 = 0;
        let mut count: u32 = 0;
        // First call only reports the required buffer size (PDH_MORE_DATA).
        PdhGetFormattedCounterArrayW(
            counter,
            format_flags,
            &mut size,
            &mut count,
            std::ptr::null_mut(),
        );

        let mut out: Vec<(String, f64)> = Vec::new();
        if size > 0 {
            // u64 elements keep the buffer 8-byte aligned for the PDH item structs.
            let mut buf: Vec<u64> = vec![0; (size as usize) / 8 + 1];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(counter, format_flags, &mut size, &mut count, items)
                == 0
            {
                for i in 0..count as usize {
                    let it = &*items.add(i);
                    // 0 = valid data, 1 = new data
                    if it.FmtValue.CStatus != 0 && it.FmtValue.CStatus != 1 {
                        continue;
                    }
                    out.push((wide_to_string(it.szName), it.FmtValue.Anonymous.doubleValue));
                }
            }
        }
        PdhCloseQuery(query);
        out
    }
}

#[cfg(windows)]
fn gpu_engines() -> Vec<(String, f64)> {
    pdh_values("\\GPU Engine(*)\\Utilization Percentage", true)
}
#[cfg(not(windows))]
fn gpu_engines() -> Vec<(String, f64)> {
    vec![]
}

// ───────────────────────── temperatures (LibreHardwareMonitor) ─────────────────────────

/// Minimal HTTP/1.0 GET so we need no HTTP client dependency (LHM serves plain HTTP).
fn fetch_lhm(port: u16) -> Option<Value> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(150)).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
    s.write_all(b"GET /data.json HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .ok()?;
    let mut buf = Vec::new();
    s.take(4 * 1024 * 1024).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    if !text
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)
        .is_some_and(|v| v == "200")
    {
        return None;
    }
    let i = text.find("\r\n\r\n")? + 4;
    serde_json::from_str(&text[i..]).ok()
}

#[derive(Clone, Copy, PartialEq)]
enum Hw {
    Cpu,
    Gpu,
}

fn parse_num(s: &str) -> Option<f64> {
    let t: String = s
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == '-')
        .collect();
    t.replace(',', ".").parse().ok()
}

fn walk(
    n: &Value,
    hw: Option<Hw>,
    in_temps: bool,
    cpu: &mut Vec<(String, f64)>,
    gpu: &mut Vec<(String, f64)>,
) {
    let text = n.get("Text").and_then(|v| v.as_str()).unwrap_or("");
    let img = n
        .get("ImageURL")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let lower = text.to_lowercase();

    let mut hw = hw;
    if img.contains("cpu") {
        hw = Some(Hw::Cpu);
    } else if img.contains("nvidia") || img.contains("ati") || img.contains("gpu") {
        hw = Some(Hw::Gpu);
    } else if lower.contains("ryzen") || lower.contains("intel core") || lower.contains("xeon") {
        hw = Some(Hw::Cpu);
    } else if lower.contains("geforce") || lower.contains("radeon") || lower.contains("rtx") {
        hw = Some(Hw::Gpu);
    }

    let in_temps = in_temps || lower == "temperatures";

    if in_temps {
        if let Some(val) = n.get("Value").and_then(|v| v.as_str()) {
            if let Some(f) = parse_num(val) {
                match hw {
                    Some(Hw::Cpu) => cpu.push((text.to_string(), f)),
                    Some(Hw::Gpu) => gpu.push((text.to_string(), f)),
                    None => {}
                }
            }
        }
    }

    if let Some(children) = n.get("Children").and_then(|v| v.as_array()) {
        for c in children {
            walk(c, hw, in_temps, cpu, gpu);
        }
    }
}

fn pick(list: &[(String, f64)], prefer: &[&str]) -> Option<f64> {
    if list.is_empty() {
        return None;
    }
    for p in prefer {
        let best = list
            .iter()
            .filter(|(n, _)| n.to_lowercase().contains(p))
            .map(|(_, v)| *v)
            .fold(f64::MIN, f64::max);
        if best > f64::MIN {
            return Some(best);
        }
    }
    Some(list.iter().map(|(_, v)| *v).fold(f64::MIN, f64::max))
}

fn parse_temps(root: &Value) -> (Option<f64>, Option<f64>) {
    let mut cpu = Vec::new();
    let mut gpu = Vec::new();
    walk(root, None, false, &mut cpu, &mut gpu);
    (
        pick(&cpu, &["tctl", "tdie", "package"]),
        pick(&gpu, &["gpu core"]),
    )
}
