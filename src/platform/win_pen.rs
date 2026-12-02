use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

/// User-configurable stylus & pen calibration settings (persisted with preferences).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StylusCalibration {
    /// Shifts raw pressure before curve/clamping (`-0.5..=0.5`).
    pub pressure_offset: f32,
    /// Soft-to-firm response curve (`-1.0..=1.0`; `0.0` = linear, positive = softer/more responsive, negative = firmer).
    pub stylus_responsiveness: f32,
    /// Minimum pressure floor / deadzone (`0.0..=0.9`).
    pub pressure_min: f32,
    /// Maximum pressure ceiling (`0.1..=1.0`).
    pub pressure_max: f32,
    /// Scales pen tilt X/Y effect on brush squish/angle/size (`0.0..=2.0`).
    pub tilt_sensitivity: f32,
    /// Automatically switches active stroke to eraser when the pen tail / eraser end is inverted.
    pub auto_eraser_on_invert: bool,
    /// Optional velocity-based pressure curve when drawing with a regular mouse.
    pub simulate_mouse_pressure: bool,
}

impl Default for StylusCalibration {
    fn default() -> Self {
        Self {
            pressure_offset: 0.0,
            stylus_responsiveness: 0.0,
            pressure_min: 0.05,
            pressure_max: 1.0,
            tilt_sensitivity: 1.0,
            auto_eraser_on_invert: true,
            simulate_mouse_pressure: false,
        }
    }
}

impl StylusCalibration {
    /// Maps a raw normalized hardware pressure (`0.0..=1.0`) through offset,
    /// responsiveness curve, and `[pressure_min, pressure_max]` clamping.
    pub fn map_pressure(&self, raw_pressure: f32) -> f32 {
        if !raw_pressure.is_finite() {
            return self.pressure_min.clamp(0.0, 0.9);
        }
        let offset = self.pressure_offset.clamp(-0.5, 0.5);
        let shifted = (raw_pressure.clamp(0.0, 1.0) + offset).clamp(0.0, 1.0);

        let resp = self.stylus_responsiveness.clamp(-1.0, 1.0);
        // resp = 0 -> gamma 1.0 (linear); resp > 0 -> gamma < 1 (softer/higher output); resp < 0 -> gamma > 1 (firmer)
        let gamma = 2.0_f32.powf(-resp);
        let curved = if shifted <= 0.0 {
            0.0
        } else {
            shifted.powf(gamma)
        };

        let min_p = self.pressure_min.clamp(0.0, 0.9);
        let max_p = self.pressure_max.clamp(min_p.max(0.1), 1.0);
        (min_p + curved * (max_p - min_p)).clamp(0.0, 1.0)
    }

    /// Scales a hardware pen tilt angle in degrees (`-90..=90`) by `tilt_sensitivity`.
    pub fn scale_tilt(&self, tilt_deg: f32) -> f32 {
        if !tilt_deg.is_finite() {
            return 0.0;
        }
        (tilt_deg * self.tilt_sensitivity.clamp(0.0, 2.0)).clamp(-90.0, 90.0)
    }

    /// Computes a simulated pressure value for mouse strokes based on pointer velocity.
    /// Returns `1.0` when `simulate_mouse_pressure` is disabled.
    pub fn mouse_velocity_pressure(&self, distance_px: f32, dt_secs: f32) -> f32 {
        if !self.simulate_mouse_pressure {
            return 1.0;
        }
        let dist = if distance_px.is_finite() {
            distance_px.max(0.0)
        } else {
            0.0
        };
        let dt = if dt_secs.is_finite() {
            dt_secs.max(0.004)
        } else {
            0.016
        };
        let speed_px_per_sec = dist / dt;
        // Slow deliberate strokes -> ~0.95, fast flicks (>1600 px/s) -> ~0.22
        let normalized_speed = (speed_px_per_sec / 1600.0).clamp(0.0, 1.0);
        let raw = 0.95 - 0.73 * normalized_speed;
        self.map_pressure(raw)
    }
}

/// Live hardware stylus/pen telemetry polled each frame by `CanvasViewport`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LivePenState {
    pub is_pen: bool,
    pub in_contact: bool,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub rotation: f32,
    pub is_inverted_eraser: bool,
    pub barrel_button: bool,
    pub pointer_id: u32,
    pub last_update_ms: u64,
}

const PEN_FLAG_BARREL_BIT: u32 = 0x0000_0001;
const PEN_FLAG_INVERTED_BIT: u32 = 0x0000_0002;
const PEN_FLAG_ERASER_BIT: u32 = 0x0000_0004;

/// Decodes Win32 `PEN_FLAGS` into `(is_inverted_eraser, barrel_button)`.
#[inline]
pub fn decode_pen_flags(pen_flags: u32) -> (bool, bool) {
    let is_inverted_eraser = (pen_flags & (PEN_FLAG_INVERTED_BIT | PEN_FLAG_ERASER_BIT)) != 0;
    let barrel_button = (pen_flags & PEN_FLAG_BARREL_BIT) != 0;
    (is_inverted_eraser, barrel_button)
}

fn pen_state_store() -> &'static Mutex<LivePenState> {
    static STORE: OnceLock<Mutex<LivePenState>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(LivePenState::default()))
}

fn now_millis() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Polls the latest hardware pen state. Automatically clears `is_pen` if no pen
/// message has arrived recently while not in contact.
pub fn poll_live_pen_state() -> LivePenState {
    let Ok(mut guard) = pen_state_store().lock() else {
        return LivePenState::default();
    };
    let now = now_millis();
    if guard.is_pen && !guard.in_contact && now.saturating_sub(guard.last_update_ms) > 1500 {
        guard.is_pen = false;
    }
    *guard
}

/// Resets contact state (e.g. when focus is lost).
pub fn clear_pen_down_state() {
    if let Ok(mut guard) = pen_state_store().lock() {
        guard.in_contact = false;
    }
}

#[cfg(target_os = "windows")]
mod win32_impl {
    use std::sync::atomic::{AtomicIsize, Ordering};

    use super::{decode_pen_flags, now_millis, pen_state_store};

    type Hwnd = isize;
    type Wparam = usize;
    type Lparam = isize;
    type Lresult = isize;
    type Bool = i32;

    const GWLP_WNDPROC: i32 = -4;
    const WM_POINTERUPDATE: u32 = 0x0245;
    const WM_POINTERDOWN: u32 = 0x0246;
    const WM_POINTERUP: u32 = 0x0247;
    const WM_POINTERLEAVE: u32 = 0x024A;

    const PT_PEN: u32 = 3;
    const POINTER_FLAG_INCONTACT: u32 = 0x0000_0004;

    const PEN_MASK_PRESSURE: u32 = 0x0000_0001;
    const PEN_MASK_ROTATION: u32 = 0x0000_0002;
    const PEN_MASK_TILT_X: u32 = 0x0000_0004;
    const PEN_MASK_TILT_Y: u32 = 0x0000_0008;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct PointerInfo {
        pointer_type: u32,
        pointer_id: u32,
        frame_id: u32,
        pointer_flags: u32,
        source_device: isize,
        hwnd_target: Hwnd,
        pt_pixel_location: Point,
        pt_himetric_location: Point,
        pt_pixel_location_raw: Point,
        pt_himetric_location_raw: Point,
        dw_time: u32,
        history_count: u32,
        input_data: i32,
        dw_key_states: u32,
        performance_count: u64,
        button_change_type: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct PointerPenInfo {
        pointer_info: PointerInfo,
        pen_flags: u32,
        pen_mask: u32,
        pressure: u32,
        rotation: u32,
        tilt_x: i32,
        tilt_y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetPointerType(pointer_id: u32, pointer_type: *mut u32) -> Bool;
        fn GetPointerPenInfo(pointer_id: u32, pen_info: *mut PointerPenInfo) -> Bool;
        fn SetWindowLongPtrW(hwnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
        fn CallWindowProcW(
            lp_prev_wnd_func: isize,
            hwnd: Hwnd,
            msg: u32,
            wparam: Wparam,
            lparam: Lparam,
        ) -> Lresult;
        fn GetActiveWindow() -> Hwnd;
        fn GetForegroundWindow() -> Hwnd;
    }

    static HOOKED_HWND: AtomicIsize = AtomicIsize::new(0);
    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "system" fn pen_wndproc(
        hwnd: Hwnd,
        msg: u32,
        wparam: Wparam,
        lparam: Lparam,
    ) -> Lresult {
        match msg {
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERLEAVE => {
                let pointer_id = (wparam & 0xFFFF) as u32;
                let mut ptype: u32 = 0;
                if GetPointerType(pointer_id, &mut ptype) != 0 && ptype == PT_PEN {
                    let mut info = PointerPenInfo::default();
                    if GetPointerPenInfo(pointer_id, &mut info) != 0 {
                        let (is_inverted_eraser, barrel_button) = decode_pen_flags(info.pen_flags);
                        let in_contact = match msg {
                            WM_POINTERUP | WM_POINTERLEAVE => false,
                            _ => (info.pointer_info.pointer_flags & POINTER_FLAG_INCONTACT) != 0,
                        };
                        let pressure = if (info.pen_mask & PEN_MASK_PRESSURE) != 0 {
                            (info.pressure as f32 / 1024.0).clamp(0.0, 1.0)
                        } else if in_contact {
                            1.0
                        } else {
                            0.0
                        };
                        let tilt_x = if (info.pen_mask & PEN_MASK_TILT_X) != 0 {
                            (info.tilt_x as f32).clamp(-90.0, 90.0)
                        } else {
                            0.0
                        };
                        let tilt_y = if (info.pen_mask & PEN_MASK_TILT_Y) != 0 {
                            (info.tilt_y as f32).clamp(-90.0, 90.0)
                        } else {
                            0.0
                        };
                        let rotation = if (info.pen_mask & PEN_MASK_ROTATION) != 0 {
                            (info.rotation as f32).rem_euclid(360.0)
                        } else {
                            0.0
                        };

                        if let Ok(mut guard) = pen_state_store().lock() {
                            guard.is_pen = msg != WM_POINTERLEAVE;
                            guard.in_contact = in_contact;
                            guard.pressure = pressure;
                            guard.tilt_x = tilt_x;
                            guard.tilt_y = tilt_y;
                            guard.rotation = rotation;
                            guard.is_inverted_eraser = is_inverted_eraser;
                            guard.barrel_button = barrel_button;
                            guard.pointer_id = pointer_id;
                            guard.last_update_ms = now_millis();
                        }
                    }
                }
            }
            _ => {}
        }

        let prev = ORIG_WNDPROC.load(Ordering::Acquire);
        if prev != 0 {
            CallWindowProcW(prev, hwnd, msg, wparam, lparam)
        } else {
            0
        }
    }

    pub fn install_for_hwnd(hwnd: isize) -> bool {
        if hwnd == 0 {
            return false;
        }
        let already = HOOKED_HWND.load(Ordering::Acquire);
        if already == hwnd {
            return true;
        }
        // Only hook once per window lifecycle.
        if HOOKED_HWND
            .compare_exchange(0, hwnd, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }

        unsafe {
            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, pen_wndproc as *const () as isize);
            if prev == 0 {
                HOOKED_HWND.store(0, Ordering::Release);
                return false;
            }
            ORIG_WNDPROC.store(prev, Ordering::Release);
        }
        true
    }

    pub fn install_for_active_window() -> bool {
        if HOOKED_HWND.load(Ordering::Acquire) != 0 {
            return true;
        }
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd != 0 {
                return install_for_hwnd(hwnd);
            }
            let fg = GetForegroundWindow();
            if fg != 0 {
                return install_for_hwnd(fg);
            }
        }
        false
    }
}

/// Installs the native Win32 `WM_POINTER` WndProc hook on the given `HWND`.
/// Safe to call repeatedly; no-op on non-Windows targets.
pub fn install_pen_hook_for_hwnd(hwnd: isize) -> bool {
    #[cfg(target_os = "windows")]
    {
        win32_impl::install_for_hwnd(hwnd)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
        false
    }
}

/// Installs the native Win32 `WM_POINTER` WndProc hook on the current active/foreground window.
/// Safe to call repeatedly; no-op on non-Windows targets.
pub fn install_pen_hook_for_active_window() -> bool {
    #[cfg(target_os = "windows")]
    {
        win32_impl::install_for_active_window()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_calibration_maps_pressure_linearly_into_min_max() {
        let cal = StylusCalibration::default();
        assert!((cal.map_pressure(0.0) - 0.05).abs() < 1e-5);
        assert!((cal.map_pressure(1.0) - 1.0).abs() < 1e-5);
        assert!((cal.map_pressure(0.5) - 0.525).abs() < 1e-5);
    }

    #[test]
    fn pressure_offset_and_responsiveness_curve_behave_correctly() {
        let soft = StylusCalibration {
            pressure_offset: 0.0,
            stylus_responsiveness: 1.0, // gamma = 0.5 (sqrt)
            pressure_min: 0.0,
            pressure_max: 1.0,
            ..Default::default()
        };
        let firm = StylusCalibration {
            pressure_offset: 0.0,
            stylus_responsiveness: -1.0, // gamma = 2.0 (square)
            pressure_min: 0.0,
            pressure_max: 1.0,
            ..Default::default()
        };
        assert!((soft.map_pressure(0.25) - 0.5).abs() < 1e-4);
        assert!((firm.map_pressure(0.5) - 0.25).abs() < 1e-4);

        let shifted = StylusCalibration {
            pressure_offset: 0.2,
            stylus_responsiveness: 0.0,
            pressure_min: 0.1,
            pressure_max: 0.9,
            ..Default::default()
        };
        // raw 0.3 + 0.2 = 0.5 -> 0.1 + 0.5 * 0.8 = 0.5
        assert!((shifted.map_pressure(0.3) - 0.5).abs() < 1e-5);
        // clamped at max
        assert!((shifted.map_pressure(0.95) - 0.9).abs() < 1e-5);
    }

    #[test]
    fn tilt_scaling_and_pen_flags_decode_properly() {
        let cal = StylusCalibration {
            tilt_sensitivity: 1.5,
            ..Default::default()
        };
        assert!((cal.scale_tilt(20.0) - 30.0).abs() < 1e-5);
        assert!((cal.scale_tilt(80.0) - 90.0).abs() < 1e-5);
        assert!((cal.scale_tilt(-80.0) - (-90.0)).abs() < 1e-5);

        assert_eq!(decode_pen_flags(0), (false, false));
        assert_eq!(decode_pen_flags(PEN_FLAG_BARREL_BIT), (false, true));
        assert_eq!(decode_pen_flags(PEN_FLAG_INVERTED_BIT), (true, false));
        assert_eq!(
            decode_pen_flags(PEN_FLAG_ERASER_BIT | PEN_FLAG_BARREL_BIT),
            (true, true)
        );
    }

    #[test]
    fn mouse_velocity_pressure_tapers_on_fast_strokes() {
        let mut cal = StylusCalibration {
            simulate_mouse_pressure: false,
            ..Default::default()
        };
        assert!((cal.mouse_velocity_pressure(100.0, 0.016) - 1.0).abs() < 1e-5);

        cal.simulate_mouse_pressure = true;
        let slow = cal.mouse_velocity_pressure(1.0, 0.016);
        let fast = cal.mouse_velocity_pressure(40.0, 0.016);
        assert!(slow > fast, "slow={slow} should exceed fast={fast}");
    }
}
