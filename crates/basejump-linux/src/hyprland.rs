use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use basejump_core::platform::{
    AxElement, AxFocusSummary, CoordinateTransform, HudState, MouseButton, PixelFormat, Platform,
    PlatformAction, PlatformError, RawFrame, Rect,
};
use serde::Deserialize;
use tracing::debug;

use crate::ctl::Annotation;

/// Omarchy (Arch + Hyprland/Wayland) Platform Adapter.
/// Phase 1 implementation uses Hyprland IPC (`hyprctl`), `grim` capture, window-rect privacy
/// redaction for excluded classes, and `ydotool` / `hyprctl dispatch` input.
pub struct HyprlandPlatform {
    aborted: AtomicBool,
    hud_sink: Mutex<Option<HudSink>>,
    annotations: Mutex<Vec<Annotation>>,
    annotations_sink: Mutex<Option<AnnotationsSink>>,
}

/// Listener for HUD state transitions (the Linux stand-in for the macOS
/// menu-bar K.I.T.T. bar). Called on every agent step.
pub type HudSink = Arc<dyn Fn(HudState) + Send + Sync>;
/// Listener for the current coach-mode annotation set, called on every change.
pub type AnnotationsSink = Arc<dyn Fn(Vec<Annotation>) + Send + Sync>;

/// Coach mode draws over the desktop instead of clicking, so keep a bounded set
/// rather than growing one per step of a long turn.
const MAX_ANNOTATIONS: usize = 8;

impl HyprlandPlatform {
    pub fn new() -> Self {
        Self {
            aborted: AtomicBool::new(false),
            hud_sink: Mutex::new(None),
            annotations: Mutex::new(Vec::new()),
            annotations_sink: Mutex::new(None),
        }
    }

    /// Install a listener for HUD state transitions (the Linux stand-in for the
    /// macOS menu-bar K.I.T.T. bar). Called on every agent step.
    pub fn set_hud_sink(&self, sink: HudSink) {
        *self.hud_sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink);
    }

    /// Install a listener for the coach-mode annotation set.
    pub fn set_annotations_sink(&self, sink: AnnotationsSink) {
        *self
            .annotations_sink
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(sink);
    }

    /// Drop every coach-mode annotation.
    pub fn clear_annotations(&self) {
        self.annotations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.publish_annotations();
    }

    fn publish_annotations(&self) {
        let snapshot = self
            .annotations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(sink) = self
            .annotations_sink
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            sink(snapshot);
        }
    }

    /// Raise the cooperative abort flag (the same one `Esc+Esc`/mouse-takeover sets on macOS).
    /// The agent loop polls `is_aborted()` between steps and stops issuing input.
    pub fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
    }
}

impl Default for HyprlandPlatform {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
struct HyprMonitor {
    name: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
    focused: bool,
    #[serde(rename = "activeWorkspace")]
    active_workspace: HyprWorkspaceRef,
}

#[derive(Debug, Deserialize)]
struct HyprWorkspaceRef {
    id: i32,
}

#[derive(Debug, Deserialize)]
struct HyprWindow {
    #[serde(default)]
    class: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    at: [i32; 2],
    #[serde(default)]
    size: [i32; 2],
    #[serde(default)]
    mapped: bool,
    #[serde(default)]
    hidden: bool,
    workspace: Option<HyprWorkspaceRef>,
}

fn hyprctl_json<T: for<'de> Deserialize<'de>>(subcmd: &str) -> Result<T, PlatformError> {
    let out = Command::new("hyprctl")
        .args([subcmd, "-j"])
        .output()
        .map_err(|e| PlatformError::Capture(format!("failed to run hyprctl {subcmd}: {e}")))?;
    if !out.status.success() {
        return Err(PlatformError::Capture(format!(
            "hyprctl {subcmd} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| PlatformError::Capture(format!("invalid hyprctl {subcmd} JSON: {e}")))
}

/// Window class of the focused window, for app-scoped brain notes and gate context.
pub fn active_window_class() -> Option<String> {
    let win: HyprWindow = hyprctl_json("activewindow").ok()?;
    let class = win.class.trim();
    if class.is_empty() {
        None
    } else {
        Some(class.to_string())
    }
}

/// Focused output scale factor (device pixel ratio).
fn output_scale() -> f64 {
    hyprctl_json::<Vec<HyprMonitor>>("monitors")
        .ok()
        .and_then(|ms| {
            ms.iter()
                .find(|m| m.focused)
                .or_else(|| ms.first())
                .map(|m| m.scale)
        })
        .filter(|s| *s > 0.0)
        .unwrap_or(1.0)
}

/// Hyprland maps ydotool's absolute uinput coordinates through the output
/// scale, so on HiDPI outputs (scale != 1) a logical pixel value lands `scale`
/// times too far — and anything past the halfway point clamps to the screen
/// edge. Convert logical -> ydotool units by dividing by the scale.
fn ydotool_coord(logical: f64, scale: f64) -> i32 {
    (logical / scale).round() as i32
}

impl Platform for HyprlandPlatform {
    fn capture(&self, excluded_apps: &[String]) -> Result<RawFrame, PlatformError> {
        if self.is_aborted() {
            return Err(PlatformError::Aborted);
        }

        let monitors: Vec<HyprMonitor> = hyprctl_json("monitors")?;
        let mon = monitors
            .iter()
            .find(|m| m.focused)
            .or_else(|| monitors.first())
            .ok_or_else(|| PlatformError::Capture("no Hyprland monitors found".into()))?;

        let logical_w = (mon.width as f64) / mon.scale.max(0.1);
        let logical_h = (mon.height as f64) / mon.scale.max(0.1);

        // Capture focused output via `grim -o <name> -t png -`
        let out = Command::new("grim")
            .args(["-o", &mon.name, "-t", "png", "-"])
            .output()
            .map_err(|e| PlatformError::Capture(format!("failed to run grim: {e}")))?;
        if !out.status.success() {
            return Err(PlatformError::Capture(format!(
                "grim failed: {}",
                String::from_utf8_lossy(&out.stderr)
            )));
        }

        let img = image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Png)
            .map_err(|e| PlatformError::Capture(format!("failed to decode grim PNG: {e}")))?
            .to_rgba8();
        let (raw_width, raw_height) = img.dimensions();

        let transform = CoordinateTransform {
            display_origin_x: mon.x as f64,
            display_origin_y: mon.y as f64,
            logical_width: logical_w,
            logical_height: logical_h,
            raw_width,
            raw_height,
        };

        // Black out excluded apps visible on the active workspace using Hyprland client geometry.
        let mut redact_rects: Vec<Rect> = Vec::new();
        if let Ok(clients) = hyprctl_json::<Vec<HyprWindow>>("clients") {
            for win in clients {
                if !win.mapped || win.hidden {
                    continue;
                }
                let on_active_ws = win
                    .workspace
                    .as_ref()
                    .map(|w| w.id == mon.active_workspace.id)
                    .unwrap_or(false);
                if !on_active_ws {
                    continue;
                }
                let excluded = excluded_apps.iter().any(|ex| {
                    win.class.eq_ignore_ascii_case(ex)
                        || win
                            .class
                            .to_ascii_lowercase()
                            .contains(&ex.to_ascii_lowercase())
                });
                if excluded
                    && let Some(rect) = transform.logical_rect_to_normalized(
                        win.at[0] as f64,
                        win.at[1] as f64,
                        win.size[0] as f64,
                        win.size[1] as f64,
                    )
                {
                    redact_rects.push(rect);
                }
            }
        }

        let focus = hyprctl_json::<HyprWindow>("activewindow")
            .ok()
            .map(|w| AxFocusSummary {
                app_name: w.class.clone(),
                app_id: w.class,
                window_title: w.title,
                focused_role: None,
                focused_title: None,
                url: None,
            });

        Ok(RawFrame {
            pixels: img.into_raw(),
            format: PixelFormat::Rgba8,
            transform,
            redact_rects,
            focus,
        })
    }

    fn inspect_point(
        &self,
        _transform: &CoordinateTransform,
        _norm_x: f64,
        _norm_y: f64,
    ) -> Option<AxElement> {
        // Wayland compositors do not reliably expose point-level AX labels.
        // Basejump-core gracefully degrades to window title + action rules + optional [gate].
        None
    }

    fn execute(&self, action: &PlatformAction) -> Result<(), PlatformError> {
        if self.is_aborted() {
            return Err(PlatformError::Aborted);
        }

        // Logical coordinates -> ydotool's scaled absolute space.
        let scale = output_scale();

        match action {
            PlatformAction::Click {
                x,
                y,
                button,
                count,
            } => {
                run_cmd(
                    "ydotool",
                    &[
                        "mousemove",
                        "--absolute",
                        "-x",
                        &format!("{}", ydotool_coord(*x, scale)),
                        "-y",
                        &format!("{}", ydotool_coord(*y, scale)),
                    ],
                )?;
                let btn_code = match button {
                    MouseButton::Left => "0xC0",
                    MouseButton::Right => "0xC1",
                    MouseButton::Middle => "0xC2",
                };
                for _ in 0..(*count).max(1) {
                    run_cmd("ydotool", &["click", btn_code])?;
                }
                Ok(())
            }
            PlatformAction::Drag { x1, y1, x2, y2 } => {
                run_cmd(
                    "ydotool",
                    &[
                        "mousemove",
                        "--absolute",
                        "-x",
                        &format!("{}", ydotool_coord(*x1, scale)),
                        "-y",
                        &format!("{}", ydotool_coord(*y1, scale)),
                    ],
                )?;
                run_cmd("ydotool", &["click", "0x40"])?; // left down
                run_cmd(
                    "ydotool",
                    &[
                        "mousemove",
                        "--absolute",
                        "-x",
                        &format!("{}", ydotool_coord(*x2, scale)),
                        "-y",
                        &format!("{}", ydotool_coord(*y2, scale)),
                    ],
                )?;
                run_cmd("ydotool", &["click", "0x80"])?; // left up
                Ok(())
            }
            PlatformAction::Scroll { x, y, dx, dy } => {
                run_cmd(
                    "ydotool",
                    &[
                        "mousemove",
                        "--absolute",
                        "-x",
                        &format!("{}", ydotool_coord(*x, scale)),
                        "-y",
                        &format!("{}", ydotool_coord(*y, scale)),
                    ],
                )?;
                run_cmd(
                    "ydotool",
                    &[
                        "mousemove",
                        "--wheel",
                        "-x",
                        &dx.to_string(),
                        "-y",
                        &dy.to_string(),
                    ],
                )
            }
            PlatformAction::TypeText { text } => run_cmd("ydotool", &["type", "--", text]),
            PlatformAction::PressKey { combo } => {
                debug!(combo, "pressing key combo via hyprctl/ydotool");
                run_cmd("wtype", &["-k", combo])
            }
            PlatformAction::OpenApp { name } => {
                // Hyprland 0.57+ runs the Lua dispatcher; the legacy
                // `dispatch exec <cmd>` form is rejected with a Lua parse
                // error there. Try Lua first, fall back for older builds.
                let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
                let expr = format!("hl.dsp.exec_cmd(\"{escaped}\")");
                run_cmd("hyprctl", &["dispatch", &expr])
                    .or_else(|_| run_cmd("hyprctl", &["dispatch", "exec", name]))
            }
            PlatformAction::Annotate {
                x,
                y,
                width,
                height,
                label,
                shape,
                to_x,
                to_y,
            } => {
                // Coach mode: no clicking, just draw. The overlay is the Omarchy
                // shell's job; the coordinates are logical, the same space the
                // planner picked them in.
                {
                    let mut list = self.annotations.lock().unwrap_or_else(|e| e.into_inner());
                    list.push(Annotation {
                        x: *x,
                        y: *y,
                        width: *width,
                        height: *height,
                        label: label.clone(),
                        shape: shape.clone(),
                        to_x: *to_x,
                        to_y: *to_y,
                    });
                    if list.len() > MAX_ANNOTATIONS {
                        let excess = list.len() - MAX_ANNOTATIONS;
                        list.drain(..excess);
                    }
                }
                self.publish_annotations();
                Ok(())
            }
            PlatformAction::ClearAnnotations => {
                self.clear_annotations();
                Ok(())
            }
        }
    }

    fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::SeqCst)
    }

    fn clear_abort(&self) {
        self.aborted.store(false, Ordering::SeqCst);
    }

    fn set_hud(&self, state: HudState) {
        debug!(?state, "hud state");
        if let Some(sink) = self
            .hud_sink
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            sink(state);
        }
    }
}

fn run_cmd(program: &str, args: &[&str]) -> Result<(), PlatformError> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| PlatformError::Input(format!("failed to spawn {program}: {e}")))?;
    if !out.status.success() {
        return Err(PlatformError::Input(format!(
            "{program} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(())
}
