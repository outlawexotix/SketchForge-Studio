#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const APP_EXE_BYTES: &[u8] = include_bytes!("../../target/release/sketchforge_native.exe");
const APP_ICO_BYTES: &[u8] = include_bytes!("../../assets/sketchforge.ico");
const APP_PNG_BYTES: &[u8] = include_bytes!("../../assets/sketchforge_icon_256.png");
const PLUGIN_COMIC: &[u8] = include_bytes!("../../plugins/comic-panels/plugin.json");
const PLUGIN_NEON: &[u8] = include_bytes!("../../plugins/neon-outline-glow/plugin.json");
const PLUGIN_VINTAGE: &[u8] = include_bytes!("../../plugins/vintage-vignette/plugin.json");

const APP_NAME: &str = "SketchForge Studio";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_PUBLISHER: &str = "SketchForge Studio";
const APP_EXE_NAME: &str = "SketchForgeStudio.exe";
const UNINSTALL_REG_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SketchForgeStudio";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn run_hidden_powershell(script: &str) -> Result<(), String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script]);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed to invoke PowerShell: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("PowerShell command failed: {}", stderr.trim()));
    }
    Ok(())
}

fn default_install_dir() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app)
            .join("Programs")
            .join("SketchForge Studio")
    } else {
        PathBuf::from(r"C:\SketchForge Studio")
    }
}

fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

#[derive(Clone)]
struct InstallOptions {
    install_dir: PathBuf,
    desktop_shortcut: bool,
    start_menu_shortcut: bool,
    register_uninstall: bool,
    file_associations: bool,
    bundled_plugins: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            install_dir: default_install_dir(),
            desktop_shortcut: true,
            start_menu_shortcut: true,
            register_uninstall: true,
            file_associations: true,
            bundled_plugins: true,
        }
    }
}

fn create_shortcut(
    lnk_path: &Path,
    target_exe: &Path,
    args: &str,
    work_dir: &Path,
    icon_path: &Path,
    description: &str,
) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create shortcut dir failed: {e}"))?;
    }
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.Arguments = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.IconLocation = '{},0'; \
         $s.Description = '{}'; \
         $s.Save()",
        ps_escape(&lnk_path.to_string_lossy()),
        ps_escape(&target_exe.to_string_lossy()),
        ps_escape(args),
        ps_escape(&work_dir.to_string_lossy()),
        ps_escape(&icon_path.to_string_lossy()),
        ps_escape(description),
    );
    run_hidden_powershell(&script)
}

fn write_file_with_retry(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut last_err = None;
    for attempt in 0..24 {
        match fs::write(path, bytes) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 23 {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            }
        }
    }
    Err(format!(
        "Could not write {}: {}",
        path.display(),
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "unknown I/O error".to_string())
    ))
}

fn wait_for_pid_exit(pid: u32) {
    let script = format!(
        "for ($i = 0; $i -lt 60; $i++) {{ \
           if (-not (Get-Process -Id {pid} -ErrorAction SilentlyContinue)) {{ break }} \
           Start-Sleep -Milliseconds 250 \
         }}"
    );
    let _ = run_hidden_powershell(&script);
}

fn perform_install(opts: &InstallOptions) -> Result<Vec<String>, String> {
    let mut log = Vec::new();
    let dir = &opts.install_dir;
    fs::create_dir_all(dir).map_err(|e| format!("Could not create install directory: {e}"))?;

    // 1. Write main executable & icon (with brief retry in case updater parent process is still exiting)
    let app_exe = dir.join(APP_EXE_NAME);
    let app_ico = dir.join("sketchforge.ico");
    write_file_with_retry(&app_exe, APP_EXE_BYTES)?;
    write_file_with_retry(&app_ico, APP_ICO_BYTES)?;
    log.push(format!("Installed {}", app_exe.display()));

    // Copy self as Uninstall.exe inside install folder so Add/Remove Programs works standalone
    let uninstall_exe = dir.join("Uninstall.exe");
    if let Ok(self_exe) = std::env::current_exe() {
        if self_exe != uninstall_exe {
            let _ = fs::copy(&self_exe, &uninstall_exe);
        }
    }

    // 2. Write bundled plugins
    if opts.bundled_plugins {
        let plugins_root = dir.join("plugins");
        let items: &[(&str, &[u8])] = &[
            ("comic-panels", PLUGIN_COMIC),
            ("neon-outline-glow", PLUGIN_NEON),
            ("vintage-vignette", PLUGIN_VINTAGE),
        ];
        for (folder, bytes) in items {
            let pdir = plugins_root.join(folder);
            fs::create_dir_all(&pdir)
                .map_err(|e| format!("Could not create plugin folder {folder}: {e}"))?;
            fs::write(pdir.join("plugin.json"), bytes)
                .map_err(|e| format!("Could not write plugin {folder}: {e}"))?;
        }
        log.push("Installed 3 bundled plugins (Comic Panels, Neon Outline+Glow, Vintage Vignette)".into());
    }

    // 3. Desktop shortcut
    if opts.desktop_shortcut {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let desktop_lnk = PathBuf::from(profile)
                .join("Desktop")
                .join(format!("{APP_NAME}.lnk"));
            create_shortcut(
                &desktop_lnk,
                &app_exe,
                "",
                dir,
                &app_ico,
                "SketchForge Studio — Digital Illustration & 2D FlipBook",
            )?;
            log.push(format!("Created Desktop shortcut: {}", desktop_lnk.display()));
        }
    }

    // 4. Start Menu shortcuts
    if opts.start_menu_shortcut {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let sm_dir = PathBuf::from(appdata)
                .join(r"Microsoft\Windows\Start Menu\Programs")
                .join(APP_NAME);
            create_shortcut(
                &sm_dir.join(format!("{APP_NAME}.lnk")),
                &app_exe,
                "",
                dir,
                &app_ico,
                "SketchForge Studio — Digital Illustration & 2D FlipBook",
            )?;
            if uninstall_exe.exists() {
                create_shortcut(
                    &sm_dir.join(format!("Uninstall {APP_NAME}.lnk")),
                    &uninstall_exe,
                    &format!("--uninstall \"{}\"", dir.display()),
                    dir,
                    &app_ico,
                    "Uninstall SketchForge Studio",
                )?;
            }
            log.push("Created Start Menu shortcuts".into());
        }
    }

    // 5. Register in Windows Apps & Features (HKCU Uninstall key)
    if opts.register_uninstall {
        let est_kb = (APP_EXE_BYTES.len() / 1024).max(1);
        let uninstall_cmd = format!(
            "\"{}\" --uninstall \"{}\"",
            uninstall_exe.display(),
            dir.display()
        );
        let reg_script = format!(
            "New-Item -Path 'Registry::{}' -Force | Out-Null; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'DisplayName' -Value '{}'; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'DisplayVersion' -Value '{}'; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'Publisher' -Value '{}'; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'InstallLocation' -Value '{}'; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'DisplayIcon' -Value '{},0'; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'UninstallString' -Value '{}'; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'EstimatedSize' -Type DWord -Value {}; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'NoModify' -Type DWord -Value 1; \
             Set-ItemProperty -Path 'Registry::{}' -Name 'NoRepair' -Type DWord -Value 1",
            ps_escape(UNINSTALL_REG_KEY),
            ps_escape(UNINSTALL_REG_KEY),
            ps_escape(APP_NAME),
            ps_escape(UNINSTALL_REG_KEY),
            ps_escape(APP_VERSION),
            ps_escape(UNINSTALL_REG_KEY),
            ps_escape(APP_PUBLISHER),
            ps_escape(UNINSTALL_REG_KEY),
            ps_escape(&dir.to_string_lossy()),
            ps_escape(UNINSTALL_REG_KEY),
            ps_escape(&app_ico.to_string_lossy()),
            ps_escape(UNINSTALL_REG_KEY),
            ps_escape(&uninstall_cmd),
            ps_escape(UNINSTALL_REG_KEY),
            est_kb,
            ps_escape(UNINSTALL_REG_KEY),
            ps_escape(UNINSTALL_REG_KEY),
        );
        run_hidden_powershell(&reg_script)?;
        log.push("Registered in Windows Installed Apps (Add/Remove Programs)".into());
    }

    // 6. File associations (.sfb and .skba) in HKCU\Software\Classes
    if opts.file_associations {
        let assoc_script = format!(
            "New-Item -Path 'HKCU:\\Software\\Classes\\.sfb' -Force | Out-Null; \
             Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\.sfb' -Name '(default)' -Value 'SketchForge.Project'; \
             New-Item -Path 'HKCU:\\Software\\Classes\\.skba' -Force | Out-Null; \
             Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\.skba' -Name '(default)' -Value 'SketchForge.Project'; \
             New-Item -Path 'HKCU:\\Software\\Classes\\SketchForge.Project\\DefaultIcon' -Force | Out-Null; \
             Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\SketchForge.Project' -Name '(default)' -Value 'SketchForge Studio Project'; \
             Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\SketchForge.Project\\DefaultIcon' -Name '(default)' -Value '{},0'; \
             New-Item -Path 'HKCU:\\Software\\Classes\\SketchForge.Project\\shell\\open\\command' -Force | Out-Null; \
             Set-ItemProperty -Path 'HKCU:\\Software\\Classes\\SketchForge.Project\\shell\\open\\command' -Name '(default)' -Value '\"{}\" \"%1\"'",
            ps_escape(&app_ico.to_string_lossy()),
            ps_escape(&app_exe.to_string_lossy()),
        );
        run_hidden_powershell(&assoc_script)?;
        log.push("Registered .sfb & .skba file associations".into());
    }

    Ok(log)
}

fn perform_uninstall(target_dir: &Path) -> Result<(), String> {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let _ = fs::remove_file(
            PathBuf::from(profile)
                .join("Desktop")
                .join(format!("{APP_NAME}.lnk")),
        );
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let _ = fs::remove_dir_all(
            PathBuf::from(appdata)
                .join(r"Microsoft\Windows\Start Menu\Programs")
                .join(APP_NAME),
        );
    }
    let clean_reg = format!(
        "Remove-Item -Path 'Registry::{}' -Recurse -Force -ErrorAction SilentlyContinue; \
         Remove-Item -Path 'HKCU:\\Software\\Classes\\.sfb' -Recurse -Force -ErrorAction SilentlyContinue; \
         Remove-Item -Path 'HKCU:\\Software\\Classes\\.skba' -Recurse -Force -ErrorAction SilentlyContinue; \
         Remove-Item -Path 'HKCU:\\Software\\Classes\\SketchForge.Project' -Recurse -Force -ErrorAction SilentlyContinue",
        ps_escape(UNINSTALL_REG_KEY),
    );
    let _ = run_hidden_powershell(&clean_reg);

    // Remove installed payload files (schedule self-delete for Uninstall.exe after exit)
    let _ = fs::remove_file(target_dir.join(APP_EXE_NAME));
    let _ = fs::remove_file(target_dir.join("sketchforge.ico"));
    let _ = fs::remove_dir_all(target_dir.join("plugins"));
    let cleanup_cmd = format!(
        "Start-Sleep -Seconds 1; Remove-Item -LiteralPath '{}' -Recurse -Force -ErrorAction SilentlyContinue",
        ps_escape(&target_dir.to_string_lossy())
    );
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &cleanup_cmd]);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = cmd.spawn();
    Ok(())
}

fn load_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(APP_PNG_BYTES).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

#[derive(PartialEq, Eq)]
enum WizardStep {
    Configure,
    Done,
    Error,
}

struct InstallerApp {
    opts: InstallOptions,
    dir_text: String,
    step: WizardStep,
    log: Vec<String>,
    error_msg: String,
    launch_after: bool,
    logo_tex: Option<egui::TextureHandle>,
}

impl InstallerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = egui::Color32::from_rgb(16, 20, 26);
        visuals.panel_fill = egui::Color32::from_rgb(16, 20, 26);
        visuals.selection.bg_fill = egui::Color32::from_rgb(20, 155, 168);
        cc.egui_ctx.set_visuals(visuals);

        let logo_tex = image::load_from_memory(APP_PNG_BYTES).ok().map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            cc.egui_ctx
                .load_texture("setup_brand_logo", color_img, egui::TextureOptions::LINEAR)
        });

        let opts = InstallOptions::default();
        let dir_text = opts.install_dir.to_string_lossy().to_string();
        Self {
            opts,
            dir_text,
            step: WizardStep::Configure,
            log: Vec::new(),
            error_msg: String::new(),
            launch_after: true,
            logo_tex,
        }
    }
}

impl eframe::App for InstallerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::from_rgb(15, 19, 25))
                    .inner_margin(egui::Margin::same(22.0)),
            )
            .show(ctx, |ui| {
                // Header with brand icon
                ui.horizontal(|ui| {
                    if let Some(ref tex) = self.logo_tex {
                        ui.image((tex.id(), egui::vec2(72.0, 72.0)));
                    }
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!("{APP_NAME} Setup"))
                                .size(22.0)
                                .strong()
                                .color(egui::Color32::from_rgb(232, 246, 250)),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "Version {APP_VERSION}  •  Native GPU Illustration, FX Layers, Stylus & MCP"
                            ))
                            .size(12.5)
                            .color(egui::Color32::from_rgb(80, 195, 205)),
                        );
                    });
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(10.0);

                match self.step {
                    WizardStep::Configure => {
                        ui.label(
                            egui::RichText::new("Destination Folder:")
                                .strong()
                                .color(egui::Color32::from_rgb(210, 224, 232)),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.dir_text)
                                    .desired_width(430.0),
                            );
                            if resp.changed() {
                                self.opts.install_dir = PathBuf::from(self.dir_text.trim());
                            }
                            if ui.button("Browse...").clicked() {
                                if let Some(folder) = rfd::FileDialog::new()
                                    .set_directory(&self.opts.install_dir)
                                    .pick_folder()
                                {
                                    self.opts.install_dir = folder;
                                    self.dir_text =
                                        self.opts.install_dir.to_string_lossy().to_string();
                                }
                            }
                        });

                        ui.add_space(14.0);
                        ui.label(
                            egui::RichText::new("Installation Options:")
                                .strong()
                                .color(egui::Color32::from_rgb(210, 224, 232)),
                        );
                        ui.add_space(4.0);
                        ui.checkbox(&mut self.opts.desktop_shortcut, "Create Desktop shortcut");
                        ui.checkbox(
                            &mut self.opts.start_menu_shortcut,
                            "Create Start Menu shortcuts (App + Uninstaller)",
                        );
                        ui.checkbox(
                            &mut self.opts.bundled_plugins,
                            "Install 3 bundled plugins (Comic Panels, Neon Outline+Glow, Vintage Vignette)",
                        );
                        ui.checkbox(
                            &mut self.opts.register_uninstall,
                            "Register in Windows Installed Apps (Add/Remove Programs)",
                        );
                        ui.checkbox(
                            &mut self.opts.file_associations,
                            "Associate .sfb & .skba project files with SketchForge Studio",
                        );

                        ui.add_space(18.0);
                        ui.separator();
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Required disk space: ~{:.1} MB",
                                    (APP_EXE_BYTES.len() as f64 / (1024.0 * 1024.0)) + 1.0
                                ))
                                .weak(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let install_btn = egui::Button::new(
                                    egui::RichText::new("  Install Now  ")
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(egui::Color32::from_rgb(20, 150, 165));
                                if ui.add(install_btn).clicked() {
                                    self.opts.install_dir = PathBuf::from(self.dir_text.trim());
                                    match perform_install(&self.opts) {
                                        Ok(log) => {
                                            self.log = log;
                                            self.step = WizardStep::Done;
                                        }
                                        Err(err) => {
                                            self.error_msg = err;
                                            self.step = WizardStep::Error;
                                        }
                                    }
                                }
                                if ui.button("Cancel").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                    }
                    WizardStep::Done => {
                        ui.label(
                            egui::RichText::new("Installation Complete!")
                                .size(17.0)
                                .strong()
                                .color(egui::Color32::from_rgb(90, 230, 175)),
                        );
                        ui.add_space(8.0);
                        egui::Frame::none()
                            .fill(egui::Color32::from_rgb(22, 27, 35))
                            .rounding(6.0)
                            .inner_margin(egui::Margin::same(10.0))
                            .show(ui, |ui| {
                                for line in &self.log {
                                    ui.label(
                                        egui::RichText::new(format!("✓  {line}"))
                                            .size(12.0)
                                            .color(egui::Color32::from_rgb(210, 232, 238)),
                                    );
                                }
                            });
                        ui.add_space(10.0);
                        ui.checkbox(&mut self.launch_after, "Launch SketchForge Studio now");
                        ui.add_space(12.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let finish_btn = egui::Button::new(
                                egui::RichText::new("  Finish  ")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(20, 150, 165));
                            if ui.add(finish_btn).clicked() {
                                if self.launch_after {
                                    let exe = self.opts.install_dir.join(APP_EXE_NAME);
                                    let _ = Command::new(&exe)
                                        .current_dir(&self.opts.install_dir)
                                        .spawn();
                                }
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                    WizardStep::Error => {
                        ui.label(
                            egui::RichText::new("Installation Failed")
                                .size(17.0)
                                .strong()
                                .color(egui::Color32::from_rgb(255, 110, 110)),
                        );
                        ui.add_space(8.0);
                        ui.label(&self.error_msg);
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Back").clicked() {
                                self.step = WizardStep::Configure;
                            }
                            if ui.button("Close").clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                }
            });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(pos) = args.iter().position(|a| a == "--wait-pid") {
        if let Some(pid_str) = args.get(pos + 1) {
            if let Ok(pid) = pid_str.parse::<u32>() {
                wait_for_pid_exit(pid);
            }
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--uninstall") {
        let dir = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(default_install_dir);
        let _ = perform_uninstall(&dir);
        return;
    }
    if args.iter().any(|a| a == "--silent") {
        let mut opts = InstallOptions::default();
        if let Some(pos) = args.iter().position(|a| a == "--dir") {
            if let Some(d) = args.get(pos + 1) {
                opts.install_dir = PathBuf::from(d);
            }
        }
        if let Err(err) = perform_install(&opts) {
            eprintln!("Silent install failed: {err}");
            std::process::exit(1);
        }
        if args.iter().any(|a| a == "--relaunch") {
            let exe = opts.install_dir.join(APP_EXE_NAME);
            let _ = Command::new(&exe).current_dir(&opts.install_dir).spawn();
        }
        return;
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("{APP_NAME} {APP_VERSION} Setup"))
        .with_inner_size([590.0, 415.0])
        .with_resizable(false);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "SketchForge Studio Setup",
        native_options,
        Box::new(|cc| Ok(Box::new(InstallerApp::new(cc)))),
    );
}
