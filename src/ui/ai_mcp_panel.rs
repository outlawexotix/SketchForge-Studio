use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::engine::file_io::decode_image_bytes;
use crate::state::{ActiveDialog, StudioState};
use crate::types::{FxKind, FxLayerData, PixelBuffer};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone)]
pub enum ComfyJobStatus {
    Idle,
    Busy(String),
    Connected(String),
    ImageReady { name: String, buffer: PixelBuffer },
    Error(String),
}

pub struct AiMcpPanelState {
    pub comfy_url: String,
    pub checkpoint: String,
    pub prompt: String,
    pub negative_prompt: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg: f32,
    pub status: Arc<Mutex<ComfyJobStatus>>,
}

impl Default for AiMcpPanelState {
    fn default() -> Self {
        Self {
            comfy_url: "http://127.0.0.1:8188".to_string(),
            checkpoint: "v1-5-pruned-emaonly.safetensors".to_string(),
            prompt: "detailed digital illustration, vibrant studio lighting, crisp linework"
                .to_string(),
            negative_prompt: "blurry, watermark, low quality".to_string(),
            width: 512,
            height: 512,
            steps: 20,
            cfg: 7.0,
            status: Arc::new(Mutex::new(ComfyJobStatus::Idle)),
        }
    }
}

fn curl_cmd() -> Command {
    let mut cmd = Command::new("curl.exe");
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.arg("--ssl-revoke-best-effort");
    }
    cmd
}

fn test_comfy_connection(base_url: String, status: Arc<Mutex<ComfyJobStatus>>) {
    if let Ok(mut s) = status.lock() {
        *s = ComfyJobStatus::Busy("Connecting to ComfyUI...".to_string());
    }
    thread::spawn(move || {
        let url = format!("{}/system_stats", base_url.trim_end_matches('/'));
        let out = curl_cmd()
            .args(["-fsSL", "--connect-timeout", "5", "--max-time", "10", &url])
            .output();
        let next = match out {
            Ok(o) if o.status.success() => {
                let text = String::from_utf8_lossy(&o.stdout);
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    let dev = v["devices"][0]["name"]
                        .as_str()
                        .unwrap_or("Local ComfyUI");
                    ComfyJobStatus::Connected(format!("Connected: {dev}"))
                } else {
                    ComfyJobStatus::Connected("Connected to ComfyUI".to_string())
                }
            }
            Ok(o) => ComfyJobStatus::Error(format!(
                "ComfyUI unreachable: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            )),
            Err(e) => ComfyJobStatus::Error(format!("Failed to run curl.exe: {e}")),
        };
        if let Ok(mut s) = status.lock() {
            *s = next;
        }
    });
}

fn run_comfy_generate(
    base_url: String,
    checkpoint: String,
    prompt: String,
    negative: String,
    width: u32,
    height: u32,
    steps: u32,
    cfg: f32,
    status: Arc<Mutex<ComfyJobStatus>>,
) {
    if let Ok(mut s) = status.lock() {
        *s = ComfyJobStatus::Busy("Submitting prompt to ComfyUI...".to_string());
    }
    thread::spawn(move || {
        let base = base_url.trim_end_matches('/').to_string();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            % 1_000_000_000;

        let workflow = json!({
            "prompt": {
                "3": {
                    "class_type": "KSampler",
                    "inputs": {
                        "seed": seed,
                        "steps": steps.clamp(4, 60),
                        "cfg": cfg.clamp(1.0, 20.0),
                        "sampler_name": "euler",
                        "scheduler": "normal",
                        "denoise": 1.0,
                        "model": ["4", 0],
                        "positive": ["6", 0],
                        "negative": ["7", 0],
                        "latent_image": ["5", 0]
                    }
                },
                "4": {
                    "class_type": "CheckpointLoaderSimple",
                    "inputs": { "ckpt_name": checkpoint }
                },
                "5": {
                    "class_type": "EmptyLatentImage",
                    "inputs": { "width": width.clamp(256, 2048), "height": height.clamp(256, 2048), "batch_size": 1 }
                },
                "6": {
                    "class_type": "CLIPTextEncode",
                    "inputs": { "text": prompt, "clip": ["4", 1] }
                },
                "7": {
                    "class_type": "CLIPTextEncode",
                    "inputs": { "text": negative, "clip": ["4", 1] }
                },
                "8": {
                    "class_type": "VAEDecode",
                    "inputs": { "samples": ["3", 0], "vae": ["4", 2] }
                },
                "9": {
                    "class_type": "SaveImage",
                    "inputs": { "filename_prefix": "SketchForge", "images": ["8", 0] }
                }
            }
        });

        let payload_str = workflow.to_string();
        let post_out = curl_cmd()
            .args([
                "-fsSL",
                "--connect-timeout",
                "8",
                "--max-time",
                "30",
                "-H",
                "Content-Type: application/json",
                "-d",
                &payload_str,
                &format!("{base}/prompt"),
            ])
            .output();

        let prompt_id = match post_out {
            Ok(o) if o.status.success() => {
                let body = String::from_utf8_lossy(&o.stdout);
                match serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| v["prompt_id"].as_str().map(str::to_string))
                {
                    Some(id) => id,
                    None => {
                        if let Ok(mut s) = status.lock() {
                            *s = ComfyJobStatus::Error(format!("Unexpected ComfyUI response: {body}"));
                        }
                        return;
                    }
                }
            }
            Ok(o) => {
                if let Ok(mut s) = status.lock() {
                    *s = ComfyJobStatus::Error(format!(
                        "ComfyUI /prompt failed: {}",
                        String::from_utf8_lossy(&o.stderr).trim()
                    ));
                }
                return;
            }
            Err(e) => {
                if let Ok(mut s) = status.lock() {
                    *s = ComfyJobStatus::Error(format!("Failed to call curl.exe: {e}"));
                }
                return;
            }
        };

        if let Ok(mut s) = status.lock() {
            *s = ComfyJobStatus::Busy(format!("Rendering in ComfyUI ({prompt_id})..."));
        }

        // Poll /history/<prompt_id> up to 120 seconds
        let mut image_info: Option<(String, String, String)> = None;
        for _ in 0..120 {
            thread::sleep(Duration::from_secs(1));
            let hist = curl_cmd()
                .args([
                    "-fsSL",
                    "--connect-timeout",
                    "5",
                    "--max-time",
                    "10",
                    &format!("{base}/history/{prompt_id}"),
                ])
                .output();
            if let Ok(o) = hist {
                if o.status.success() {
                    if let Ok(v) = serde_json::from_slice::<Value>(&o.stdout) {
                        if let Some(imgs) = v[&prompt_id]["outputs"]["9"]["images"].as_array() {
                            if let Some(first) = imgs.first() {
                                let fname = first["filename"].as_str().unwrap_or("").to_string();
                                let sub = first["subfolder"].as_str().unwrap_or("").to_string();
                                let ftype = first["type"].as_str().unwrap_or("output").to_string();
                                if !fname.is_empty() {
                                    image_info = Some((fname, sub, ftype));
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        let Some((fname, sub, ftype)) = image_info else {
            if let Ok(mut s) = status.lock() {
                *s = ComfyJobStatus::Error("Timed out waiting for ComfyUI output.".to_string());
            }
            return;
        };

        let view_url = format!("{base}/view?filename={fname}&subfolder={sub}&type={ftype}");
        match curl_cmd()
            .args(["-fsSL", "--connect-timeout", "10", "--max-time", "30", &view_url])
            .output()
        {
            Ok(o) if o.status.success() => match decode_image_bytes(&o.stdout) {
                Ok(buffer) => {
                    if let Ok(mut s) = status.lock() {
                        *s = ComfyJobStatus::ImageReady {
                            name: format!("AI: {fname}"),
                            buffer,
                        };
                    }
                }
                Err(e) => {
                    if let Ok(mut s) = status.lock() {
                        *s = ComfyJobStatus::Error(format!("Decode PNG failed: {e}"));
                    }
                }
            },
            _ => {
                if let Ok(mut s) = status.lock() {
                    *s = ComfyJobStatus::Error("Could not download rendered image from ComfyUI.".to_string());
                }
            }
        }
    });
}

/// Renders the floating AI / MCP Assistant panel (`Window → AI / MCP Assistant`).
pub fn show_ai_mcp_panel(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut AiMcpPanelState,
) {
    // Always check if a background ComfyUI render finished and import it into a new layer
    let ready_img = if let Ok(mut guard) = ui_state.status.lock() {
        if let ComfyJobStatus::ImageReady { name, buffer } = guard.clone() {
            *guard = ComfyJobStatus::Connected(format!("Imported '{name}' to new layer!"));
            Some((name, buffer))
        } else {
            None
        }
    } else {
        None
    };
    if let Some((name, buffer)) = ready_img {
        state.add_image_buffer_as_layer(&name, buffer);
    }

    let current_status = ui_state
        .status
        .lock()
        .map(|s| s.clone())
        .unwrap_or(ComfyJobStatus::Idle);
    if matches!(current_status, ComfyJobStatus::Busy(_)) {
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    if !state.panels.ai_assistant || state.ui_hidden || state.presentation_mode || state.auto_hiding_now
    {
        return;
    }

    let mut open = state.panels.ai_assistant;
    egui::Window::new("AI & MCP Studio Assistant")
        .id(egui::Id::new(("sf_ai_mcp_assistant", state.workspace_layout_rev)))
        .open(&mut open)
        .constrain(true)
        .default_pos(egui::pos2(360.0, 96.0))
        .default_size(egui::vec2(340.0, 440.0))
        .resizable(true)
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new("One-Click Studio Pipelines")
                    .strong()
                    .color(egui::Color32::from_rgb(130, 215, 250)),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("Comic Ink + Glow").clicked() {
                    state.add_fx_layer("Extract Ink", FxLayerData::default_for(FxKind::ExtractOutline));
                    state.add_fx_layer("Bloom Glow", FxLayerData::default_for(FxKind::Glow));
                }
                if ui.button("Gradient Map").clicked() {
                    state.add_fx_layer("Gradient Map", FxLayerData::default_for(FxKind::GradientMap));
                }
                if ui.button("Remove BG...").clicked() {
                    state.active_dialog = ActiveDialog::RemoveBackground;
                }
                if ui.button("Comic Bubbles...").clicked() {
                    state.active_dialog = ActiveDialog::ComicTools;
                }
                if ui.button("Validate Doc").clicked() {
                    state.validate_document_and_toast();
                }
            });

            ui.separator();
            ui.label(
                egui::RichText::new("Local ComfyUI → New Layer")
                    .strong()
                    .color(egui::Color32::from_rgb(130, 235, 195)),
            );
            ui.horizontal(|ui| {
                ui.label("URL:");
                ui.add(egui::TextEdit::singleline(&mut ui_state.comfy_url).desired_width(170.0));
                if ui.small_button("Test").clicked() {
                    test_comfy_connection(ui_state.comfy_url.clone(), Arc::clone(&ui_state.status));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Model:");
                ui.text_edit_singleline(&mut ui_state.checkpoint);
            });
            ui.label(egui::RichText::new("Prompt:").small().weak());
            ui.add(
                egui::TextEdit::multiline(&mut ui_state.prompt)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.label(egui::RichText::new("Negative Prompt:").small().weak());
            ui.text_edit_singleline(&mut ui_state.negative_prompt);
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut ui_state.width).range(256..=2048).speed(64).prefix("W:"));
                ui.add(egui::DragValue::new(&mut ui_state.height).range(256..=2048).speed(64).prefix("H:"));
                ui.add(egui::DragValue::new(&mut ui_state.steps).range(4..=60).prefix("Steps:"));
                ui.add(egui::DragValue::new(&mut ui_state.cfg).range(1.0..=20.0).speed(0.5).prefix("CFG:"));
            });

            let busy = matches!(current_status, ComfyJobStatus::Busy(_));
            ui.horizontal(|ui| {
                let gen_btn = egui::Button::new(
                    egui::RichText::new("✦ Generate to New Layer")
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgb(20, 150, 165));
                if ui.add_enabled(!busy, gen_btn).clicked() {
                    run_comfy_generate(
                        ui_state.comfy_url.clone(),
                        ui_state.checkpoint.clone(),
                        ui_state.prompt.clone(),
                        ui_state.negative_prompt.clone(),
                        ui_state.width,
                        ui_state.height,
                        ui_state.steps,
                        ui_state.cfg,
                        Arc::clone(&ui_state.status),
                    );
                }
            });

            match &current_status {
                ComfyJobStatus::Idle => {}
                ComfyJobStatus::Busy(msg) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new(msg).small());
                    });
                }
                ComfyJobStatus::Connected(msg) => {
                    ui.label(
                        egui::RichText::new(format!("✓ {msg}"))
                            .small()
                            .color(egui::Color32::from_rgb(90, 225, 165)),
                    );
                }
                ComfyJobStatus::Error(msg) => {
                    ui.label(
                        egui::RichText::new(format!("⚠ {msg}"))
                            .small()
                            .color(egui::Color32::from_rgb(255, 125, 115)),
                    );
                }
                ComfyJobStatus::ImageReady { .. } => {}
            }

            ui.separator();
            ui.label(
                egui::RichText::new("Embedded MCP Server (23 Native Tools)")
                    .strong()
                    .small(),
            );
            ui.horizontal(|ui| {
                if ui.button("Copy MCP Client JSON").clicked() {
                    let exe = std::env::current_exe()
                        .map(|p| p.to_string_lossy().replace('\\', "\\\\"))
                        .unwrap_or_else(|_| "SketchForgeStudio.exe".to_string());
                    let cfg = format!(
                        "{{\n  \"mcpServers\": {{\n    \"sketchforge\": {{\n      \"command\": \"{exe}\",\n      \"args\": [\"--mcp\"]\n    }}\n  }}\n}}"
                    );
                    ctx.copy_text(cfg);
                    state.show_toast("Copied MCP JSON config to clipboard");
                }
                if ui.button("MCP Info...").clicked() {
                    state.active_dialog = ActiveDialog::McpServerInfo;
                }
            });
        });
    state.panels.ai_assistant = open;
}
