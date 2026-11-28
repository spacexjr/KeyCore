//! KeyCore — interface gráfica (egui) para o MonsGeek FUN60 PRO.
//!
//! A interface lê o estado atual ao abrir, edita cópias locais e só envia pacotes
//! quando o botão **Aplicar** correspondente é pressionado. Antes de cada escrita
//! um backup JSON do estado escalar é salvo em `~/.config/keycore/`.

use std::rc::Rc;

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, TextStyle};

use keycore::config::storage;
use keycore::features::hall_effect::{self, HallState};
use keycore::features::keymap::{self, KeymapLayer};
use keycore::features::profiles::{Settings, REPORT_RATES};
use keycore::features::rgb::{self, LightState, SideLightState};
use keycore::Device;

const BG: Color32 = Color32::from_rgb(12, 12, 18);
const PANEL: Color32 = Color32::from_rgb(18, 18, 26);
const CARD: Color32 = Color32::from_rgb(27, 27, 38);
const CARD_HOVER: Color32 = Color32::from_rgb(34, 34, 48);
const ACCENT: Color32 = Color32::from_rgb(124, 92, 255);
const CYAN: Color32 = Color32::from_rgb(80, 220, 230);
const TEXT: Color32 = Color32::from_rgb(230, 230, 240);
const MUTED: Color32 = Color32::from_rgb(150, 150, 170);
const OK: Color32 = Color32::from_rgb(80, 220, 130);
const ERR: Color32 = Color32::from_rgb(255, 105, 120);
const WARN: Color32 = Color32::from_rgb(255, 190, 90);

/// Physical slot order of the 61-key `Common61_gk06` matrix, derived from the
/// vendor default matrix (HID usages). Each row is left → right.
const KEY_ROWS: [&[u8]; 5] = [
    &[1, 7, 13, 19, 25, 31, 37, 43, 49, 55, 61, 67, 73, 79],
    &[2, 8, 14, 20, 26, 32, 38, 44, 50, 56, 62, 68, 74, 80],
    &[3, 9, 15, 21, 27, 33, 39, 45, 51, 57, 63, 69, 81],
    &[4, 16, 22, 28, 34, 40, 46, 52, 58, 64, 70, 76],
    &[5, 77, 17, 71, 41, 65, 23, 75],
];

/// Relative key widths (in units) for the same rows.
const KEY_WIDTHS: [&[f32]; 5] = [
    &[1.0; 14],
    &[
        1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.5,
    ],
    &[
        1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.25,
    ],
    &[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.25],
    &[1.25, 1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25],
];

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1060.0, 720.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("KeyCore — MonsGeek FUN60 PRO"),
        ..Default::default()
    };
    eframe::run_native(
        "KeyCore — MonsGeek FUN60 PRO",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Status,
    Lighting,
    Settings,
    Keymap,
    Magnetic,
}

enum Action {
    Reconnect,
    Refresh,
    LoadKeymaps,
    LoadHall,
    ApplyLight,
    ApplySide,
    ApplyPerformance,
    ApplySleep,
    ApplyKbOptions,
    ApplySlot,
    ApplyRapidTrigger(bool),
    /// `true` = bind selected key to peer as SnapKey, `false` = remove pair.
    ApplySnap(u8, bool),
    ApplyHallValue(u8, f32),
}

#[derive(Clone, Copy, PartialEq)]
enum Level {
    Info,
    Ok,
    Error,
}

struct App {
    device: Option<Rc<Device>>,
    error: Option<String>,
    message: String,
    level: Level,
    tab: Tab,
    settings: Option<Settings>,
    light: Option<LightState>,
    side: Option<SideLightState>,
    keymaps: Option<Vec<KeymapLayer>>,
    hall: Option<HallState>,
    edit_layer: u8,
    edit_slot: u8,
    edit_usage: String,
    /// Local edits for the selected magnetic key.
    rt_enabled: bool,
    /// Peer slot of the selected key in a SnapKey pair (255 = unbound).
    snap_peer: u8,
    /// While true, the next preview click binds that key as SnapKey partner.
    choosing_snap_peer: bool,
    hall_mode: u8,
    edit_travel: f32,
    edit_lift: f32,
    edit_fire_press: f32,
    edit_fire_lift: f32,
    edit_dead_zone: f32,
    pending: Option<Action>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        let mut app = Self {
            device: None,
            error: None,
            message: "Pronto. Nenhuma alteração é enviada sem clicar em Aplicar.".into(),
            level: Level::Info,
            tab: Tab::Status,
            settings: None,
            light: None,
            side: None,
            keymaps: None,
            hall: None,
            edit_layer: 0,
            edit_slot: 0,
            edit_usage: "0x04".into(),
            rt_enabled: false,
            snap_peer: 255,
            choosing_snap_peer: false,
            hall_mode: 0,
            edit_travel: 0.35,
            edit_lift: 1.29,
            edit_fire_press: 3.30,
            edit_fire_lift: 3.30,
            edit_dead_zone: 0.30,
            pending: None,
        };
        match Device::open() {
            Ok(device) => {
                app.device = Some(Rc::new(device));
                app.reload_scalars();
                app.level = Level::Ok;
                app.message = "Teclado conectado.".into();
            }
            Err(e) => {
                let text = format!("{e:#}");
                app.error = Some(text.clone());
                app.message = text;
                app.level = Level::Error;
            }
        }
        app
    }

    fn reload_scalars(&mut self) {
        let Some(device) = self.device.clone() else {
            return;
        };
        match (
            device.read_settings(),
            device.get_light(),
            device.get_side_light(),
        ) {
            (Ok(settings), Ok(light), Ok(side)) => {
                self.settings = Some(settings);
                self.light = Some(light);
                self.side = Some(side);
            }
            (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                self.level = Level::Error;
                self.message = format!("Falha ao ler o estado: {e:#}");
            }
        }
    }

    fn reload_keymaps(&mut self) {
        let Some(device) = self.device.clone() else {
            return;
        };
        let mut out = Vec::new();
        for layer in 0..keymap::LAYER_COUNT {
            match device.read_keymap(layer, 0) {
                Ok(l) => out.push(l),
                Err(e) => {
                    self.level = Level::Error;
                    self.message = format!("Falha ao ler o keymap: {e:#}");
                    return;
                }
            }
        }
        self.keymaps = Some(out);
        self.level = Level::Ok;
        self.message = "Keymaps carregados.".into();
    }

    fn reload_hall(&mut self) {
        let Some(device) = self.device.clone() else {
            return;
        };
        match device.read_hall() {
            Ok(h) => {
                self.hall = Some(h);
                self.level = Level::Ok;
                self.message = "Efeito Hall carregado.".into();
            }
            Err(e) => {
                self.level = Level::Error;
                self.message = format!("Falha ao ler o efeito Hall: {e:#}");
            }
        }
    }

    /// Copy the selected slot's magnetic configuration into the local editors.
    fn sync_magnetic_edits(&mut self) {
        let Some(hall) = &self.hall else { return };
        let slot = self.edit_slot as usize;
        let mode = hall.key_modes.get(slot).copied().unwrap_or(0);
        self.hall_mode = mode;
        self.rt_enabled = mode & 0x80 != 0;
        self.snap_peer = hall.snap_bind.get(slot).copied().unwrap_or(255);
        let at = |v: &Vec<f32>| v.get(slot).copied().unwrap_or(0.0);
        self.edit_travel = at(&hall.travel_mm);
        self.edit_lift = at(&hall.lift_travel_mm);
        self.edit_fire_press = at(&hall.fire_press_mm);
        self.edit_fire_lift = at(&hall.fire_lift_mm);
        self.edit_dead_zone = at(&hall.dead_zone_mm);
        if let Some(map) = &self.keymaps {
            if let Some(s) = map[0].slots.get(slot) {
                if s.usage != 0 {
                    self.edit_usage = format!("0x{:02x}", s.usage);
                }
            }
        }
    }

    fn finish<T>(&mut self, result: anyhow::Result<T>, ok: &str) {
        match result {
            Ok(_) => {
                self.level = Level::Ok;
                self.message = ok.to_string();
                self.reload_scalars();
            }
            Err(e) => {
                self.level = Level::Error;
                self.message = format!("Falha ao enviar: {e:#}");
            }
        }
    }

    fn process_pending(&mut self) {
        let Some(action) = self.pending.take() else {
            return;
        };
        let Some(device) = self.device.clone() else {
            self.level = Level::Error;
            self.message = "Teclado desconectado.".into();
            return;
        };
        match action {
            Action::Reconnect => match Device::open() {
                Ok(device) => {
                    self.device = Some(Rc::new(device));
                    self.error = None;
                    self.reload_scalars();
                    self.level = Level::Ok;
                    self.message = "Teclado conectado.".into();
                }
                Err(e) => {
                    let text = format!("{e:#}");
                    self.error = Some(text.clone());
                    self.message = text;
                    self.level = Level::Error;
                }
            },
            Action::Refresh => self.reload_scalars(),
            Action::LoadKeymaps => self.reload_keymaps(),
            Action::LoadHall => self.reload_hall(),
            Action::ApplyLight => {
                if let Some(light) = self.light.clone() {
                    backup(&device);
                    self.finish(device.set_light(&light), "Iluminação principal aplicada.");
                }
            }
            Action::ApplySide => {
                if let Some(side) = self.side.clone() {
                    backup(&device);
                    self.finish(device.set_side_light(&side), "Iluminação lateral aplicada.");
                }
            }
            Action::ApplyPerformance => {
                if let Some(s) = self.settings.clone() {
                    let hz = REPORT_RATES
                        .iter()
                        .find(|(i, _)| *i == s.report_rate_index)
                        .map(|(_, hz)| *hz)
                        .unwrap_or(s.report_rate_hz);
                    backup(&device);
                    let result = (|| -> anyhow::Result<()> {
                        device.set_profile(s.profile)?;
                        device.set_report_rate(hz)?;
                        device.set_debounce(s.debounce)?;
                        Ok(())
                    })();
                    self.finish(result, "Perfil, taxa e debounce aplicados.");
                }
            }
            Action::ApplySleep => {
                if let Some(s) = self.settings.clone() {
                    backup(&device);
                    self.finish(device.set_sleep(&s.sleep), "Tempos de suspensão aplicados.");
                }
            }
            Action::ApplyKbOptions => {
                if let Some(s) = self.settings.clone() {
                    backup(&device);
                    self.finish(
                        device.set_kb_option(&s.kb_option),
                        "Opções do teclado aplicadas.",
                    );
                }
            }
            Action::ApplySlot => match parse_usage(&self.edit_usage) {
                Ok(usage) => {
                    backup(&device);
                    let result =
                        device.write_key_slot(self.edit_layer, 0, self.edit_slot, usage, true);
                    self.finish(result, "Slot do keymap atualizado.");
                    self.keymaps = None;
                }
                Err(e) => {
                    self.level = Level::Error;
                    self.message = e;
                }
            },
            Action::ApplyRapidTrigger(enabled) => {
                backup(&device);
                self.finish(
                    device.set_rapid_trigger(self.edit_slot, enabled),
                    if enabled {
                        "Rapid Trigger ativado nesta tecla."
                    } else {
                        "Rapid Trigger desativado nesta tecla."
                    },
                );
                self.reload_hall();
                self.sync_magnetic_edits();
            }
            Action::ApplySnap(peer, bind) => {
                backup(&device);
                let result = if bind {
                    device.set_snap(self.edit_slot, peer, true)
                } else {
                    device.clear_snap(self.edit_slot, peer)
                };
                self.finish(
                    result,
                    if bind {
                        "SnapKey (SOCD) vinculado."
                    } else {
                        "SnapKey (SOCD) removido."
                    },
                );
                self.reload_hall();
                self.sync_magnetic_edits();
            }
            Action::ApplyHallValue(sub, mm) => {
                backup(&device);
                self.finish(
                    device.set_hall_slot_mm(sub, self.edit_slot, mm),
                    "Canal magnético atualizado.",
                );
                self.reload_hall();
                self.sync_magnetic_edits();
            }
        }
    }
}

fn backup(device: &Device) {
    if let (Ok(settings), Ok(light), Ok(side)) = (
        device.read_settings(),
        device.get_light(),
        device.get_side_light(),
    ) {
        let _ = storage::save_backup(&device.identity, &settings, &light, &side);
    }
}

fn parse_usage(input: &str) -> Result<u16, String> {
    let text = input.trim();
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u16::from_str_radix(hex, 16)
    } else {
        text.parse::<u16>()
    }
    .map_err(|_| format!("Uso inválido: {text:?} (use decimal ou 0x..)"))?;
    if value > 0xFF {
        return Err("O escritor simples aceita usos de 0 a 0xFF.".into());
    }
    Ok(value)
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = PANEL;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = CARD;
    visuals.selection.bg_fill = ACCENT;
    visuals.hyperlink_color = CYAN;
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    visuals.widgets.inactive.bg_fill = CARD_HOVER;
    visuals.widgets.inactive.weak_bg_fill = CARD_HOVER;
    visuals.widgets.inactive.fg_stroke.color = TEXT;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 46, 64);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(46, 46, 64);
    visuals.widgets.hovered.fg_stroke.color = Color32::WHITE;
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke.color = Color32::WHITE;
    visuals.widgets.active.corner_radius = CornerRadius::same(10);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    visuals.window_corner_radius = CornerRadius::same(14);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    style.spacing.slider_width = 220.0;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(21.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.5, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(12.0, FontFamily::Proportional),
    );
    ctx.set_style(style);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.header(ctx);
        self.sidebar(ctx);
        self.footer(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin::same(18)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        Tab::Status => self.status_tab(ui),
                        Tab::Lighting => self.lighting_tab(ui),
                        Tab::Settings => self.settings_tab(ui),
                        Tab::Keymap => self.keymap_tab(ui),
                        Tab::Magnetic => self.magnetic_tab(ui),
                    });
            });

        self.process_pending();
    }
}

impl App {
    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(20, 14)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("KeyCore").size(20.0).strong().color(TEXT));
                        ui.label(
                            RichText::new("controle nativo para Linux")
                                .size(12.0)
                                .color(MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (text, color) = if self.device.is_some() {
                            ("Conectado", OK)
                        } else {
                            ("Desconectado", ERR)
                        };
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().circle_filled(rect.center(), 5.0, color);
                        ui.label(RichText::new(text).color(color).strong());
                        if self.device.is_some() {
                            ui.separator();
                            if let Some(device) = &self.device {
                                ui.label(
                                    RichText::new(format!(
                                        "id {} · v{:#06x}",
                                        device.identity.device_id, device.identity.usb_version
                                    ))
                                    .color(MUTED),
                                );
                            }
                        }
                    });
                });
            });
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(178.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(14, 18)),
            )
            .show(ctx, |ui| {
                ui.add_space(4.0);
                nav(ui, &mut self.tab, Tab::Status, "Visão geral");
                nav(ui, &mut self.tab, Tab::Lighting, "Iluminação");
                nav(ui, &mut self.tab, Tab::Settings, "Desempenho");
                nav(ui, &mut self.tab, Tab::Keymap, "Teclas");
                nav(ui, &mut self.tab, Tab::Magnetic, "Magnetismo");

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    if ui
                        .add_sized([150.0, 32.0], egui::Button::new("Recarregar tudo"))
                        .clicked()
                    {
                        self.pending = Some(Action::Refresh);
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Backups automáticos antes de cada escrita.")
                            .size(11.0)
                            .color(MUTED),
                    );
                });
            });
    }

    fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("footer")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(20, 8)),
            )
            .show(ctx, |ui| {
                let color = match self.level {
                    Level::Info => MUTED,
                    Level::Ok => OK,
                    Level::Error => ERR,
                };
                ui.label(RichText::new(&self.message).color(color));
            });
    }

    fn status_tab(&mut self, ui: &mut egui::Ui) {
        let Some(device) = self.device.clone() else {
            card(ui, "Sem conexão", |ui| {
                ui.label("Conecte o teclado por USB (VID 3151, PID 5029).");
                ui.label(
                    RichText::new(
                        "Se a permissão falhar, instale udev/99-monsgeek-fun60pro.rules.",
                    )
                    .color(MUTED),
                );
                if ui.button("Tentar novamente").clicked() {
                    self.pending = Some(Action::Reconnect);
                }
            });
            return;
        };

        ui.columns(2, |cols| {
            card(&mut cols[0], "Teclado", |ui| {
                grid_row(ui, "Modelo", "FUN60 PRO");
                grid_row(ui, "Device id", &device.identity.device_id.to_string());
                grid_row(
                    ui,
                    "Firmware USB",
                    &format!(
                        "{} ({:#06x})",
                        device.identity.usb_version, device.identity.usb_version
                    ),
                );
                grid_row(ui, "Interface", &device.identity.interface.to_string());
                grid_row(
                    ui,
                    "Precisão",
                    &format!("0.01 mm (1/{})", device.identity.travel_step_multiplier()),
                );
                grid_row(
                    ui,
                    "Feature list",
                    if device.identity.feature_list_supported {
                        "suportada"
                    } else {
                        "não suportada"
                    },
                );
                grid_row(
                    ui,
                    "Light sync",
                    if device.identity.light_sync {
                        "sim"
                    } else {
                        "não"
                    },
                );
            });

            card(&mut cols[1], "Estado atual", |ui| {
                if let Some(s) = &self.settings {
                    grid_row(ui, "Perfil", &s.profile.to_string());
                    grid_row(ui, "Taxa de report", &format!("{} Hz", s.report_rate_hz));
                    grid_row(ui, "Debounce", &s.debounce.to_string());
                    grid_row(
                        ui,
                        "Suspensão",
                        &format!(
                            "{}s / {}s · profundo {}s / {}s",
                            s.sleep.time_bt,
                            s.sleep.time_24,
                            s.sleep.deep_time_bt,
                            s.sleep.deep_time_24
                        ),
                    );
                    grid_row(ui, "Sistema", &s.kb_option.system);
                } else {
                    ui.label(RichText::new("Estado não carregado.").color(MUTED));
                }
            });
        });

        ui.add_space(6.0);
        if let (Some(light), Some(side)) = (&self.light, &self.side) {
            ui.columns(2, |cols| {
                card(&mut cols[0], "Iluminação principal", |ui| {
                    ui.horizontal(|ui| {
                        color_dot(ui, light.rgb);
                        ui.label(RichText::new(&light.effect).strong());
                    });
                    grid_row(ui, "Velocidade", &light.speed.to_string());
                    grid_row(ui, "Brilho", &light.bright.to_string());
                    grid_row(
                        ui,
                        "Cor",
                        &format!(
                            "#{:02x}{:02x}{:02x}",
                            light.rgb[0], light.rgb[1], light.rgb[2]
                        ),
                    );
                });
                card(&mut cols[1], "Iluminação lateral", |ui| {
                    ui.horizontal(|ui| {
                        color_dot(ui, side.rgb);
                        ui.label(RichText::new(&side.effect).strong());
                    });
                    grid_row(ui, "Velocidade", &side.speed.to_string());
                    grid_row(ui, "Brilho", &side.bright.to_string());
                    grid_row(ui, "Dazzle", if side.dazzle { "sim" } else { "não" });
                });
            });
        }
    }

    fn lighting_tab(&mut self, ui: &mut egui::Ui) {
        if self.device.is_none() {
            ui.label(RichText::new("Teclado não conectado.").color(MUTED));
            return;
        }

        let mut apply_light = false;
        let mut apply_side = false;

        if let Some(light) = &mut self.light {
            card(ui, "Iluminação principal", |ui| {
                ui.label(RichText::new("Efeito").color(MUTED));
                egui::Grid::new("effects")
                    .num_columns(3)
                    .spacing([6.0, 6.0])
                    .show(ui, |ui| {
                        for (idx, name) in rgb::LIGHT_EFFECTS.iter().enumerate() {
                            let selected = light.effect_index == idx as u8;
                            if ui.selectable_label(selected, *name).clicked() {
                                light.effect_index = idx as u8;
                                light.effect = (*name).to_string();
                            }
                            if (idx + 1) % 3 == 0 {
                                ui.end_row();
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Slider::new(&mut light.speed, 0..=rgb::MAX_SPEED).text("Velocidade"),
                    );
                    ui.add(egui::Slider::new(&mut light.bright, 0..=4).text("Brilho"));
                });

                ui.add_space(6.0);
                ui.label(RichText::new("Cor").color(MUTED));
                ui.horizontal_wrapped(|ui| {
                    for (_, color) in rgb::COMMON_COLORS {
                        let c = Color32::from_rgb(
                            ((color >> 16) & 0xff) as u8,
                            ((color >> 8) & 0xff) as u8,
                            (color & 0xff) as u8,
                        );
                        let selected = light.rgb
                            == [
                                ((color >> 16) & 0xff) as u8,
                                ((color >> 8) & 0xff) as u8,
                                (color & 0xff) as u8,
                            ];
                        let stroke = if selected {
                            egui::Stroke::new(2.0_f32, Color32::WHITE)
                        } else {
                            egui::Stroke::new(1.0_f32, Color32::from_gray(70))
                        };
                        if ui
                            .add(
                                egui::Button::new(" ")
                                    .fill(c)
                                    .stroke(stroke)
                                    .min_size(egui::vec2(28.0, 28.0))
                                    .corner_radius(8),
                            )
                            .clicked()
                        {
                            light.rgb = [
                                ((color >> 16) & 0xff) as u8,
                                ((color >> 8) & 0xff) as u8,
                                (color & 0xff) as u8,
                            ];
                        }
                    }
                    ui.color_edit_button_srgb(&mut light.rgb);
                });

                ui.horizontal(|ui| {
                    ui.checkbox(&mut light.dazzle, "Dazzle");
                    ui.add(egui::Slider::new(&mut light.option, 0..=15).text("Opção"));
                });

                ui.add_space(8.0);
                apply_light = accent_button(ui, "Aplicar iluminação principal").clicked();
            });
        }

        ui.add_space(4.0);
        if let Some(side) = &mut self.side {
            card(ui, "Iluminação lateral", |ui| {
                ui.label(RichText::new("Efeito").color(MUTED));
                ui.horizontal_wrapped(|ui| {
                    for (idx, name) in rgb::SIDE_EFFECTS.iter().enumerate() {
                        let selected = side.effect_index == idx as u8;
                        if ui.selectable_label(selected, *name).clicked() {
                            side.effect_index = idx as u8;
                            side.effect = (*name).to_string();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut side.speed, 0..=4).text("Velocidade"));
                    ui.add(egui::Slider::new(&mut side.bright, 0..=4).text("Brilho"));
                });
                ui.horizontal(|ui| {
                    ui.label("Cor");
                    ui.color_edit_button_srgb(&mut side.rgb);
                    ui.checkbox(&mut side.dazzle, "Dazzle");
                });
                ui.add_space(8.0);
                apply_side = accent_button(ui, "Aplicar iluminação lateral").clicked();
            });
        }

        if apply_light {
            self.pending = Some(Action::ApplyLight);
        }
        if apply_side {
            self.pending = Some(Action::ApplySide);
        }
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        if self.device.is_none() {
            ui.label(RichText::new("Teclado não conectado.").color(MUTED));
            return;
        }
        let Some(settings) = &mut self.settings else {
            ui.label("Estado não carregado.");
            return;
        };

        let mut apply_perf = false;
        let mut apply_sleep = false;
        let mut apply_kb = false;

        card(ui, "Perfil e desempenho", |ui| {
            ui.horizontal(|ui| {
                ui.label("Perfil ativo");
                ui.add(egui::DragValue::new(&mut settings.profile).range(0..=15));
                ui.separator();
                ui.label("Debounce");
                ui.add(egui::DragValue::new(&mut settings.debounce).range(0..=255));
            });
            egui::ComboBox::from_label("Taxa de report")
                .selected_text(format!("{} Hz", settings.report_rate_hz))
                .show_ui(ui, |ui| {
                    for (idx, hz) in REPORT_RATES {
                        if ui
                            .selectable_value(
                                &mut settings.report_rate_index,
                                idx,
                                format!("{hz} Hz"),
                            )
                            .changed()
                        {
                            settings.report_rate_hz = hz;
                        }
                    }
                });
            ui.add_space(8.0);
            apply_perf = accent_button(ui, "Aplicar perfil e desempenho").clicked();
        });

        ui.add_space(4.0);
        card(ui, "Tempos de suspensão (segundos)", |ui| {
            egui::Grid::new("sleep")
                .num_columns(2)
                .spacing([18.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Bluetooth");
                    ui.add(egui::DragValue::new(&mut settings.sleep.time_bt).range(0..=65535));
                    ui.end_row();
                    ui.label("2.4 GHz");
                    ui.add(egui::DragValue::new(&mut settings.sleep.time_24).range(0..=65535));
                    ui.end_row();
                    ui.label("Suspensão profunda BT");
                    ui.add(egui::DragValue::new(&mut settings.sleep.deep_time_bt).range(0..=65535));
                    ui.end_row();
                    ui.label("Suspensão profunda 2.4 GHz");
                    ui.add(egui::DragValue::new(&mut settings.sleep.deep_time_24).range(0..=65535));
                    ui.end_row();
                });
            ui.add_space(8.0);
            apply_sleep = accent_button(ui, "Aplicar tempos").clicked();
        });

        ui.add_space(4.0);
        card(ui, "Opções do teclado", |ui| {
            ui.horizontal(|ui| {
                ui.label("FN index");
                ui.add(egui::DragValue::new(&mut settings.kb_option.fn_index).range(0..=255));
            });
            ui.checkbox(
                &mut settings.kb_option.anti_false_touch,
                "Anti toque acidental",
            );
            ui.horizontal(|ui| {
                ui.label("RTS stab (ms)");
                ui.add(egui::DragValue::new(&mut settings.kb_option.rts_stab_ms).range(0..=125));
            });
            ui.checkbox(&mut settings.kb_option.wasd_swap, "Trocar WASD");
            ui.add_space(8.0);
            apply_kb = accent_button(ui, "Aplicar opções").clicked();
        });

        if apply_perf {
            self.pending = Some(Action::ApplyPerformance);
        }
        if apply_sleep {
            self.pending = Some(Action::ApplySleep);
        }
        if apply_kb {
            self.pending = Some(Action::ApplyKbOptions);
        }
    }

    fn keymap_tab(&mut self, ui: &mut egui::Ui) {
        if self.device.is_none() {
            ui.label(RichText::new("Teclado não conectado.").color(MUTED));
            return;
        }

        card(ui, "Editar uma tecla", |ui| {
            ui.horizontal(|ui| {
                ui.label("Camada");
                ui.add(egui::DragValue::new(&mut self.edit_layer).range(0..=3));
                ui.label("Slot");
                ui.add(egui::DragValue::new(&mut self.edit_slot).range(0..=127));
                ui.label("Uso HID");
                ui.add(egui::TextEdit::singleline(&mut self.edit_usage).desired_width(90.0));
                if accent_button(ui, "Aplicar slot").clicked() {
                    self.pending = Some(Action::ApplySlot);
                }
            });
            ui.label(
                RichText::new(
                    "Ex.: 0x04 = A, 0x29 = Esc, 0x2C = Espaço. O slot é a posição na matriz, não a tecla física.",
                )
                .size(11.0)
                .color(MUTED),
            );
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if accent_button(ui, "Carregar keymaps").clicked() {
                self.pending = Some(Action::LoadKeymaps);
            }
            if ui.button("Limpar").clicked() {
                self.keymaps = None;
            }
        });

        if let Some(layers) = &self.keymaps {
            for layer in layers {
                card(ui, &format!("Camada {}", layer.layer), |ui| {
                    egui::Grid::new(format!("km{}", layer.layer))
                        .num_columns(4)
                        .striped(true)
                        .spacing([16.0, 5.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("Slot").strong().color(MUTED));
                            ui.label(RichText::new("Tipo").strong().color(MUTED));
                            ui.label(RichText::new("Tecla").strong().color(MUTED));
                            ui.label(RichText::new("Bruto").strong().color(MUTED));
                            ui.end_row();
                            for slot in layer.keys() {
                                ui.label(slot.slot.to_string());
                                ui.label(&slot.kind);
                                ui.label(slot.name());
                                ui.label(
                                    RichText::new(format!(
                                        "{:02x} {:02x} {:02x} {:02x}",
                                        slot.raw[0], slot.raw[1], slot.raw[2], slot.raw[3]
                                    ))
                                    .color(MUTED)
                                    .monospace(),
                                );
                                ui.end_row();
                            }
                        });
                });
                ui.add_space(4.0);
            }
        }
    }

    fn key_label(&self, slot: u8) -> String {
        if let Some(layers) = &self.keymaps {
            if let Some(s) = layers[0].slots.get(slot as usize) {
                let name = s.name();
                if name != "—" {
                    return name.to_string();
                }
            }
        }
        let default = keymap::default_layer(0);
        default
            .slots
            .get(slot as usize)
            .map(|s| s.name().to_string())
            .unwrap_or_else(|| format!("S{slot}"))
    }

    fn magnetic_tab(&mut self, ui: &mut egui::Ui) {
        if self.device.is_none() {
            ui.label(RichText::new("Teclado não conectado.").color(MUTED));
            return;
        }

        let Some(hall) = self.hall.clone() else {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(
                    RichText::new("Carregue os dados magnéticos para editar o teclado.")
                        .size(15.0)
                        .color(MUTED),
                );
                ui.add_space(8.0);
                if accent_button(ui, "Ler magnetismo").clicked() {
                    self.pending = Some(Action::LoadHall);
                }
            });
            return;
        };

        ui.horizontal(|ui| {
            ui.label(RichText::new("Magnetismo").size(18.0).strong().color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Recarregar do teclado").clicked() {
                    self.pending = Some(Action::LoadHall);
                }
            });
        });

        // --- Keyboard preview -------------------------------------------------
        card(ui, "Selecione uma tecla", |ui| {
            if self.choosing_snap_peer {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Agora clique na tecla parceira na preview.")
                            .color(WARN)
                            .strong(),
                    );
                    if ui.small_button("Cancelar").clicked() {
                        self.choosing_snap_peer = false;
                    }
                });
            }
            let selected = self.edit_slot;
            let unit = 38.0_f32;
            for (row, widths) in KEY_ROWS.iter().zip(KEY_WIDTHS.iter()) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for (slot, width) in row.iter().zip(widths.iter()) {
                        let label = self.key_label(*slot);
                        let mode = hall.key_modes.get(*slot as usize).copied().unwrap_or(0);
                        let pair = hall.snap_bind.get(*slot as usize).copied().unwrap_or(255);
                        let rt_off = mode & 0x80 == 0;

                        let fill = if *slot == selected {
                            ACCENT
                        } else if pair != 255 {
                            WARN
                        } else if rt_off {
                            Color32::from_rgb(58, 40, 48)
                        } else {
                            CARD_HOVER
                        };
                        let response = ui.add_sized(
                            [unit * width, 38.0],
                            egui::Button::new(RichText::new(&label).size(11.0).color(
                                if *slot == selected {
                                    Color32::WHITE
                                } else {
                                    TEXT
                                },
                            ))
                            .fill(fill)
                            .corner_radius(6),
                        );
                        if response.clicked() {
                            if self.choosing_snap_peer {
                                if *slot != selected {
                                    self.pending = Some(Action::ApplySnap(*slot, true));
                                }
                                self.choosing_snap_peer = false;
                            } else {
                                self.edit_slot = *slot;
                                self.sync_magnetic_edits();
                            }
                        }
                        let hint = if pair != 255 {
                            format!("SnapKey com {}", self.key_label(pair))
                        } else if rt_off {
                            "Rapid Trigger desligado".to_string()
                        } else {
                            "Rapid Trigger ligado".to_string()
                        };
                        response.on_hover_text(format!("{label} (slot {slot})\n{hint}"));
                    }
                });
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Roxo = selecionada · laranja = par SnapKey · escuro = Rapid Trigger desligado",
                )
                .size(11.0)
                .color(MUTED),
            );
        });

        // --- Selected key ------------------------------------------------------
        let slot = self.edit_slot;
        let key_name = self.key_label(slot);
        let mut apply_rt = None;
        let mut apply_snap = None;
        let mut apply_hv = None;

        card(ui, &format!("Tecla {key_name}"), |ui| {
            ui.horizontal(|ui| {
                let mut checked = self.rt_enabled;
                if ui
                    .checkbox(&mut checked, "Rapid Trigger ligado")
                    .on_hover_text(
                        "A tecla dispara novamente ao soltar, sem esperar o retorno completo.",
                    )
                    .clicked()
                {
                    apply_rt = Some(checked);
                }
            });
            ui.add_space(4.0);

            // Main travel sliders.
            for (label, sub, value, target) in [
                (
                    "Curso (pressão)",
                    hall_effect::SUB_TRAVEL,
                    self.edit_travel,
                    &mut self.edit_travel,
                ),
                (
                    "Curso (retorno)",
                    hall_effect::SUB_LIFT_TRAVEL,
                    self.edit_lift,
                    &mut self.edit_lift,
                ),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized([110.0, 18.0], egui::Label::new(label));
                    let mut v = value;
                    ui.add(
                        egui::Slider::new(&mut v, 0.0..=3.4)
                            .suffix(" mm")
                            .show_value(true),
                    );
                    if ui.small_button("Aplicar").clicked() {
                        apply_hv = Some((sub, v));
                    }
                    *target = v;
                });
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.label(RichText::new("SnapKey (SOCD)").strong().color(TEXT));
            let peer = self.snap_peer;
            if peer == 255 {
                ui.label(RichText::new("Sem par vinculado.").color(MUTED));
            } else {
                ui.label(
                    RichText::new(format!("{} ↔ {}", key_name, self.key_label(peer))).color(ACCENT),
                );
            }
            ui.horizontal(|ui| {
                if ui.button("Escolher tecla parceira").clicked() {
                    self.choosing_snap_peer = true;
                }
                if ui.button("Remover par").clicked() && peer != 255 {
                    apply_snap = Some((peer, false));
                }
            });
            ui.label(
                RichText::new("Ao pressionar as duas juntas, elas alternam (ex.: A ↔ D).")
                    .size(11.0)
                    .color(MUTED),
            );

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);
            egui::CollapsingHeader::new("Ajustes avançados")
                .id_salt("hall-advanced")
                .default_open(false)
                .show(ui, |ui| {
                    for (label, sub, value, target) in [
                        (
                            "Ponto de disparo",
                            hall_effect::SUB_FIRE_PRESS,
                            self.edit_fire_press,
                            &mut self.edit_fire_press,
                        ),
                        (
                            "Ponto de soltura",
                            hall_effect::SUB_FIRE_LIFT,
                            self.edit_fire_lift,
                            &mut self.edit_fire_lift,
                        ),
                        (
                            "Zona morta",
                            hall_effect::SUB_DEAD_ZONE,
                            self.edit_dead_zone,
                            &mut self.edit_dead_zone,
                        ),
                    ] {
                        ui.horizontal(|ui| {
                            ui.add_sized([110.0, 18.0], egui::Label::new(label));
                            let mut v = value;
                            ui.add(egui::Slider::new(&mut v, 0.0..=3.4).suffix(" mm"));
                            if ui.small_button("Aplicar").clicked() {
                                apply_hv = Some((sub, v));
                            }
                            *target = v;
                        });
                    }
                    ui.label(
                        RichText::new(
                            "Filtro global de Rapid Trigger fica em Desempenho → RT Stab.",
                        )
                        .size(11.0)
                        .color(MUTED),
                    );
                });
        });

        if let Some(enabled) = apply_rt {
            self.pending = Some(Action::ApplyRapidTrigger(enabled));
        }
        if let Some((peer, bind)) = apply_snap {
            self.pending = Some(Action::ApplySnap(peer, bind));
        }
        if let Some((sub, mm)) = apply_hv {
            self.pending = Some(Action::ApplyHallValue(sub, mm));
        }
    }
}

fn nav(ui: &mut egui::Ui, current: &mut Tab, tab: Tab, label: &str) {
    let selected = *current == tab;
    let text = RichText::new(label)
        .size(15.0)
        .color(if selected { Color32::WHITE } else { MUTED });
    let fill = if selected {
        ACCENT
    } else {
        Color32::TRANSPARENT
    };
    if ui
        .add_sized(
            [150.0, 34.0],
            egui::Button::new(text).fill(fill).corner_radius(10),
        )
        .clicked()
    {
        *current = tab;
    }
}

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(14)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(17.0).strong().color(TEXT));
            ui.add_space(8.0);
            add(ui);
        });
}

fn accent_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(Color32::WHITE))
            .fill(ACCENT)
            .corner_radius(10)
            .min_size(egui::vec2(0.0, 32.0)),
    )
}

fn grid_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [140.0, 18.0],
            egui::Label::new(RichText::new(label).color(MUTED)),
        );
        ui.label(RichText::new(value).color(TEXT));
    });
}

fn color_dot(ui: &mut egui::Ui, rgb: [u8; 3]) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    ui.painter().circle_filled(
        rect.center(),
        7.0,
        Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
    );
}
