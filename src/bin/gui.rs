//! KeyCore — interface gráfica (egui) para o MonsGeek FUN60 PRO.
//!
//! A interface lê o estado atual ao abrir, edita cópias locais e só envia pacotes
//! quando o botão **Aplicar** correspondente é pressionado. Antes de cada escrita
//! um backup JSON do estado escalar é salvo em `~/.config/keycore/`.

use std::rc::Rc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, TextStyle,
};

use keycore::config::storage;
use keycore::features::hall_effect::{self, HallState};
use keycore::features::keymap::{self, KeymapLayer};
use keycore::features::profiles::{Settings, REPORT_RATES};
use keycore::features::rgb::{self, LightState, SideLightState};
use keycore::Device;

// Paleta mínima: neutros quentes + um único verde de destaque.
const BG: Color32 = Color32::from_rgb(24, 24, 25);
const PANEL: Color32 = Color32::from_rgb(30, 29, 30);
const CARD: Color32 = Color32::from_rgb(38, 36, 37);
const CARD_HI: Color32 = Color32::from_rgb(54, 51, 52);
const ACCENT: Color32 = Color32::from_rgb(0, 198, 28);
const ON_ACCENT: Color32 = Color32::from_rgb(4, 40, 8);
const TEXT: Color32 = Color32::from_rgb(232, 228, 230);
const MUTED: Color32 = Color32::from_rgb(150, 146, 152);
const ERR: Color32 = Color32::from_rgb(255, 150, 140);
const WARN: Color32 = Color32::from_rgb(255, 216, 168);

// Tons discretos usados no preview do teclado.
const KEY_ON: Color32 = Color32::from_rgb(34, 66, 40);
const KEY_FN: Color32 = Color32::from_rgb(36, 62, 62);
const KEY_MACRO: Color32 = Color32::from_rgb(74, 58, 32);
const KEY_SNAP: Color32 = Color32::from_rgb(96, 36, 36);

/// Friendly names shown in the UI; the vendor names stay available on hover.
const EFFECT_LABELS: [&str; rgb::LIGHT_EFFECTS.len()] = [
    "Desligado",
"Sempre ligado",
"Respiração",
"Neon",
"Onda",
"Ripple",
"Chuva",
"Cobra",
"Ao pressionar",
"Convergência",
"Onda senoidal",
"Caleidoscópio",
"Linha",
"Imagem",
"Laser",
"Círculo",
"Multicor",
"Chuva forte",
"Meteoro",
"Pressionar/apagar",
"Música 3",
"Cor da tela",
"Música 2",
"Trem",
"Fogos",
"Cor personalizada",
];

const SIDE_EFFECT_LABELS: [&str; rgb::SIDE_EFFECTS.len()] = [
    "Desligado",
"Sempre ligado",
"Respiração",
"Neon",
"Onda",
"Cobra",
"Música",
];

const COLOR_LABELS: [&str; rgb::COMMON_COLORS.len()] = [
    "Vermelho", "Verde", "Azul", "Laranja", "Roxo", "Amarelo", "Branco",
];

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
        .with_inner_size([1000.0, 720.0])
        .with_min_inner_size([860.0, 600.0])
        .with_title("KeyCore"),
        ..Default::default()
    };
    eframe::run_native(
        "KeyCore",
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

impl Tab {
    fn title(self) -> &'static str {
        match self {
            Tab::Status => "Visão geral",
            Tab::Lighting => "Iluminação",
            Tab::Settings => "Desempenho",
            Tab::Keymap => "Teclas",
            Tab::Magnetic => "Magnetismo",
        }
    }
}

/// Which state the shared 61-key preview visualises.
#[derive(PartialEq, Eq, Clone, Copy)]
enum PreviewMode {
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
    message: String,
    level: Level,
    tab: Tab,
    settings: Option<Settings>,
    light: Option<LightState>,
    side: Option<SideLightState>,
    keymaps: Option<Vec<KeymapLayer>>,
    hall: Option<HallState>,
    edit_layer: u8,
    /// Slot selected in the keymap editor (independent from the magnetic slot).
    keymap_slot: u8,
    /// Slot selected in the magnetic editor.
    edit_slot: u8,
    edit_usage: String,
    /// Local edits for the selected magnetic key.
    rt_enabled: bool,
    /// Peer slot of the selected key in a SnapKey pair (255 = unbound).
    snap_peer: u8,
    /// While true, the next preview click binds that key as SnapKey partner.
    choosing_snap_peer: bool,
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
            message: "Nenhuma alteração é enviada sem clicar em Aplicar.".into(),
            level: Level::Info,
            tab: Tab::Status,
            settings: None,
            light: None,
            side: None,
            keymaps: None,
            hall: None,
            edit_layer: 0,
            keymap_slot: 0,
            edit_slot: 0,
            edit_usage: "0x04".into(),
            rt_enabled: false,
            snap_peer: 255,
            choosing_snap_peer: false,
            edit_travel: 0.35,
            edit_lift: 1.29,
            edit_fire_press: 3.30,
            edit_fire_lift: 3.30,
            edit_dead_zone: 0.30,
            pending: None,
        };
        app.connect();
        app
    }

    fn connect(&mut self) {
        match Device::open() {
            Ok(device) => {
                self.device = Some(Rc::new(device));
                self.reload_scalars();
                if self.level != Level::Error {
                    self.level = Level::Ok;
                    self.message = "Teclado conectado.".into();
                }
            }
            Err(e) => {
                self.device = None;
                self.level = Level::Error;
                self.message = format!("{e:#}");
            }
        }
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
        self.rt_enabled = mode & 0x80 != 0;
        self.snap_peer = hall.snap_bind.get(slot).copied().unwrap_or(255);
        let at = |v: &Vec<f32>| v.get(slot).copied().unwrap_or(0.0);
        self.edit_travel = at(&hall.travel_mm);
        self.edit_lift = at(&hall.lift_travel_mm);
        self.edit_fire_press = at(&hall.fire_press_mm);
        self.edit_fire_lift = at(&hall.fire_lift_mm);
        self.edit_dead_zone = at(&hall.dead_zone_mm);
    }

    /// Copy the selected keymap slot into the remap editor.
    fn sync_keymap_edit(&mut self) {
        let slot = self.keymap_slot as usize;
        let usage = self
        .keymaps
        .as_ref()
        .and_then(|layers| layers.get(self.edit_layer as usize))
        .and_then(|layer| layer.slots.get(slot))
        .map(|s| s.usage)
        .filter(|u| *u != 0)
        .unwrap_or_else(|| {
            keymap::default_layer(0)
            .slots
            .get(slot)
            .map(|s| s.usage)
            .unwrap_or(0)
        });
        if usage != 0 {
            self.edit_usage = format!("0x{usage:02x}");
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
        if let Action::Reconnect = action {
            self.connect();
            return;
        }
        let Some(device) = self.device.clone() else {
            self.level = Level::Error;
            self.message = "Teclado desconectado.".into();
            return;
        };
        match action {
            Action::Reconnect => {}
            Action::Refresh => {
                self.reload_scalars();
                self.reload_keymaps();
                self.reload_hall();
                if self.level != Level::Error {
                    self.level = Level::Ok;
                    self.message = "Estado recarregado.".into();
                }
            }
            Action::LoadKeymaps => {
                self.reload_keymaps();
                self.sync_keymap_edit();
            }
            Action::LoadHall => {
                self.reload_hall();
                self.sync_magnetic_edits();
            }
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
                    device.write_key_slot(self.edit_layer, 0, self.keymap_slot, usage, true);
                    self.finish(result, "Slot do keymap atualizado.");
                    self.reload_keymaps();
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
    visuals.panel_fill = BG;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = CARD;
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke.color = ON_ACCENT;
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = ERR;
    visuals.slider_trailing_fill = true;

    let round = CornerRadius::same(8);
    visuals.widgets.noninteractive.corner_radius = round;
    visuals.widgets.noninteractive.fg_stroke.color = MUTED;
    visuals.widgets.inactive.corner_radius = round;
    visuals.widgets.inactive.bg_fill = CARD_HI;
    visuals.widgets.inactive.weak_bg_fill = CARD_HI;
    visuals.widgets.inactive.fg_stroke.color = TEXT;
    visuals.widgets.hovered.corner_radius = round;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(70, 66, 67);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(70, 66, 67);
    visuals.widgets.hovered.fg_stroke.color = TEXT;
    visuals.widgets.active.corner_radius = round;
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke.color = ON_ACCENT;
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    style.spacing.slider_width = 220.0;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(22.0, FontFamily::Proportional),
    );
    style
    .text_styles
    .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    ctx.set_style(style);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sidebar(ctx);
        self.footer(ctx);

        egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
            .fill(BG)
            .inner_margin(Margin::symmetric(28, 22)),
        )
        .show(ctx, |ui| {
            ui.label(RichText::new(self.tab.title()).size(22.0).color(TEXT));
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(860.0);
                match self.tab {
                    Tab::Status => self.status_tab(ui),
                  Tab::Lighting => self.lighting_tab(ui),
                  Tab::Settings => self.settings_tab(ui),
                  Tab::Keymap => self.keymap_tab(ui),
                  Tab::Magnetic => self.magnetic_tab(ui),
                }
            });
        });
        self.process_pending();
    }
}

impl App {
    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav")
        .resizable(false)
        .exact_width(190.0)
        .frame(
            egui::Frame::new()
            .fill(PANEL)
            .inner_margin(Margin::symmetric(14, 20)),
        )
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new("KeyCore").size(18.0).strong().color(TEXT));
            let (text, color) = if self.device.is_some() {
                ("● Conectado", ACCENT)
            } else {
                ("● Desconectado", ERR)
            };
            ui.label(RichText::new(text).size(12.0).color(color));
            ui.add_space(18.0);

            nav(ui, &mut self.tab, Tab::Status, "Visão geral");
            nav(ui, &mut self.tab, Tab::Lighting, "Iluminação");
            nav(ui, &mut self.tab, Tab::Settings, "Desempenho");
            nav(ui, &mut self.tab, Tab::Keymap, "Teclas");
            nav(ui, &mut self.tab, Tab::Magnetic, "Magnetismo");

            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                let w = ui.available_width();
                if ui
                    .add_sized([w, 32.0], egui::Button::new("Recarregar"))
                    .clicked()
                    {
                        self.pending = Some(Action::Refresh);
                    }
                    if self.device.is_none()
                        && ui
                        .add_sized([w, 32.0], egui::Button::new("Reconectar"))
                        .clicked()
                        {
                            self.pending = Some(Action::Reconnect);
                        }
            });
        });
    }

    fn footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("footer")
        .frame(
            egui::Frame::new()
            .fill(PANEL)
            .inner_margin(Margin::symmetric(20, 7)),
        )
        .show(ctx, |ui| {
            let color = match self.level {
                Level::Info => MUTED,
                Level::Ok => TEXT,
                Level::Error => ERR,
            };
            ui.label(RichText::new(&self.message).size(12.0).color(color));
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
                if accent_button(ui, "Tentar novamente").clicked() {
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
                    "Firmware",
                    &format!("{:#06x}", device.identity.usb_version),
                );
                grid_row(ui, "Interface", &device.identity.interface.to_string());
            });

            card(&mut cols[1], "Desempenho", |ui| {
                if let Some(s) = &self.settings {
                    grid_row(ui, "Perfil", &s.profile.to_string());
                    grid_row(ui, "Taxa de report", &format!("{} Hz", s.report_rate_hz));
                    grid_row(ui, "Debounce", &s.debounce.to_string());
                    grid_row(ui, "Sistema", &s.kb_option.system);
                } else {
                    ui.label(RichText::new("Estado não carregado.").color(MUTED));
                }
            });
        });

        if let (Some(light), Some(side)) = (&self.light, &self.side) {
            card(ui, "Iluminação", |ui| {
                grid_row(
                    ui,
                    "Principal",
                    &format!("{} · brilho {}", light.effect, light.bright),
                );
                grid_row(
                    ui,
                    "Lateral",
                    &format!("{} · brilho {}", side.effect, side.bright),
                );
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
            card(ui, "Principal", |ui| {
                egui::ComboBox::from_label("Efeito")
                .selected_text(
                    EFFECT_LABELS
                    .get(light.effect_index as usize)
                    .copied()
                    .unwrap_or("—"),
                )
                .show_ui(ui, |ui| {
                    for (idx, name) in rgb::LIGHT_EFFECTS.iter().enumerate() {
                        let sel = light.effect_index == idx as u8;
                        if ui
                            .selectable_label(sel, EFFECT_LABELS[idx])
                            .on_hover_text(*name)
                            .clicked()
                            {
                                light.effect_index = idx as u8;
                                light.effect = (*name).to_string();
                            }
                    }
                });
                ui.add(egui::Slider::new(&mut light.speed, 0..=rgb::MAX_SPEED).text("Velocidade"));
                ui.add(egui::Slider::new(&mut light.bright, 0..=4).text("Brilho"));
                color_picker(ui, &mut light.rgb);
                ui.checkbox(&mut light.dazzle, "Cores em ciclo (dazzle)");
                apply_light = accent_button(ui, "Aplicar").clicked();
            });
        }

        if let Some(side) = &mut self.side {
            card(ui, "Lateral", |ui| {
                egui::ComboBox::from_label("Efeito ")
                .selected_text(
                    SIDE_EFFECT_LABELS
                    .get(side.effect_index as usize)
                    .copied()
                    .unwrap_or("—"),
                )
                .show_ui(ui, |ui| {
                    for (idx, name) in rgb::SIDE_EFFECTS.iter().enumerate() {
                        let sel = side.effect_index == idx as u8;
                        if ui
                            .selectable_label(sel, SIDE_EFFECT_LABELS[idx])
                            .on_hover_text(*name)
                            .clicked()
                            {
                                side.effect_index = idx as u8;
                                side.effect = (*name).to_string();
                            }
                    }
                });
                ui.add(egui::Slider::new(&mut side.speed, 0..=4).text("Velocidade"));
                ui.add(egui::Slider::new(&mut side.bright, 0..=4).text("Brilho"));
                color_picker(ui, &mut side.rgb);
                ui.checkbox(&mut side.dazzle, "Cores em ciclo (dazzle)");
                apply_side = accent_button(ui, "Aplicar").clicked();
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

        card(ui, "Perfil", |ui| {
            ui.horizontal(|ui| {
                ui.label("Perfil ativo");
                ui.add(egui::DragValue::new(&mut settings.profile).range(0..=15));
                ui.add_space(16.0);
                ui.label("Debounce");
                ui.add(egui::DragValue::new(&mut settings.debounce).range(0..=255))
                .on_hover_text("Atraso anti-repique em milissegundos.");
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
            apply_perf = accent_button(ui, "Aplicar").clicked();
        });

        card(ui, "Suspensão (segundos)", |ui| {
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
                ui.label("Profunda BT");
                ui.add(egui::DragValue::new(&mut settings.sleep.deep_time_bt).range(0..=65535));
                ui.end_row();
                ui.label("Profunda 2.4 GHz");
                ui.add(egui::DragValue::new(&mut settings.sleep.deep_time_24).range(0..=65535));
                ui.end_row();
            });
            apply_sleep = accent_button(ui, "Aplicar").clicked();
        });

        card(ui, "Opções", |ui| {
            ui.horizontal(|ui| {
                ui.label("FN index");
                ui.add(egui::DragValue::new(&mut settings.kb_option.fn_index).range(0..=255));
            });
            ui.horizontal(|ui| {
                ui.label("Estabilização do RT (ms)");
                ui.add(egui::DragValue::new(&mut settings.kb_option.rts_stab_ms).range(0..=125))
                .on_hover_text("Filtro global do Rapid Trigger, em passos de 25 ms.");
            });
            ui.checkbox(
                &mut settings.kb_option.anti_false_touch,
                "Anti toque acidental",
            );
            ui.checkbox(&mut settings.kb_option.wasd_swap, "Trocar WASD");
            apply_kb = accent_button(ui, "Aplicar").clicked();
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

        let mut apply_slot = false;
        let mut layer_changed = false;

        card(ui, "Teclado", |ui| {
            ui.horizontal(|ui| {
                for layer in 0..keymap::LAYER_COUNT {
                    if ui
                        .selectable_value(
                            &mut self.edit_layer,
                            layer,
                            format!("Camada {}", layer + 1),
                        )
                        .changed()
                        {
                            layer_changed = true;
                        }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Ler do teclado").clicked() {
                        self.pending = Some(Action::LoadKeymaps);
                    }
                });
            });

            if let Some(slot) = self.keyboard_preview(ui, PreviewMode::Keymap, self.keymap_slot) {
                self.keymap_slot = slot;
                self.sync_keymap_edit();
            }
            ui.label(
                RichText::new("Ciano = Fn · âmbar = macro")
                .size(11.5)
                .color(MUTED),
            );
        });

        let slot_name = self.key_label(self.keymap_slot);
        card(ui, &format!("Remapear {slot_name}"), |ui| {
            ui.horizontal(|ui| {
                ui.label("Uso HID");
                ui.add(egui::TextEdit::singleline(&mut self.edit_usage).desired_width(90.0));
                apply_slot = accent_button(ui, "Aplicar nesta camada").clicked();
            });
            ui.label(
                RichText::new("Ex.: 0x04 = A, 0x29 = Esc, 0x2C = Espaço (usos de 0x00 a 0xFF).")
                .size(11.5)
                .color(MUTED),
            );
        });

        if apply_slot {
            self.pending = Some(Action::ApplySlot);
        }
        if layer_changed {
            self.sync_keymap_edit();
        }
    }

    fn key_label(&self, slot: u8) -> String {
        if let Some(layers) = &self.keymaps {
            if let Some(s) = layers.first().and_then(|l| l.slots.get(slot as usize)) {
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

    /// Shared 61-key preview. Returns the slot that was clicked, if any.
    /// The unit size follows the available width so the layout stays responsive.
    fn keyboard_preview(&self, ui: &mut egui::Ui, mode: PreviewMode, selected: u8) -> Option<u8> {
        const SPACING: f32 = 4.0;
        const MAX_UNITS: f32 = 15.25;
        let unit = ((ui.available_width() - 8.0) / MAX_UNITS).clamp(28.0, 46.0);
        let key_h = unit * 0.9;
        let mut clicked = None;

        ui.spacing_mut().item_spacing.y = SPACING;
        for (row, widths) in KEY_ROWS.iter().zip(KEY_WIDTHS.iter()) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACING;
                for (slot, width) in row.iter().zip(widths.iter()) {
                    let label = self.key_label(*slot);
                    let mut fill = CARD_HI;
                    let mut hint = format!("slot {}", *slot);

                    match mode {
                        PreviewMode::Magnetic => {
                            if let Some(hall) = &self.hall {
                                let key_mode =
                                hall.key_modes.get(*slot as usize).copied().unwrap_or(0);
                                let pair =
                                hall.snap_bind.get(*slot as usize).copied().unwrap_or(255);
                                if key_mode & 0x80 != 0 {
                                    fill = KEY_ON;
                                    hint = "Rapid Trigger ligado".into();
                                } else {
                                    hint = "Rapid Trigger desligado".into();
                                }
                                if pair != 255 {
                                    fill = KEY_SNAP;
                                    hint = format!("SnapKey com {}", self.key_label(pair));
                                }
                            }
                        }
                        PreviewMode::Keymap => {
                            if let Some(layers) = &self.keymaps {
                                if let Some(layer) = layers.get(self.edit_layer as usize) {
                                    if let Some(key) = layer.slots.get(*slot as usize) {
                                        if !key.is_empty() {
                                            match key.kind.as_str() {
                                                "fn" => fill = KEY_FN,
                          "macro" => fill = KEY_MACRO,
                          _ => {}
                                            }
                                            hint = format!("{} · {}", key.kind, key.name());
                                        }
                                    }
                                }
                            }
                        }
                    }

                    let is_sel = *slot == selected;
                    let response = keycap(
                        ui,
                        egui::vec2(unit * width + SPACING * (width - 1.0), key_h),
                                          &label,
                                          fill,
                                          is_sel,
                    );
                    if response.clicked() {
                        clicked = Some(*slot);
                    }
                    response.on_hover_text(format!("{label} · {hint}"));
                }
            });
        }
        clicked
    }

    fn magnetic_tab(&mut self, ui: &mut egui::Ui) {
        if self.device.is_none() {
            ui.label(RichText::new("Teclado não conectado.").color(MUTED));
            return;
        }

        if self.hall.is_none() {
            card(ui, "Magnetismo", |ui| {
                ui.label(
                    RichText::new("Leia o estado magnético para editar Rapid Trigger e SnapKey.")
                    .color(MUTED),
                );
                if accent_button(ui, "Ler do teclado").clicked() {
                    self.pending = Some(Action::LoadHall);
                }
            });
            return;
        }

        card(ui, "Teclado", |ui| {
            if self.choosing_snap_peer {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Clique na tecla que deve formar o par.")
                        .color(WARN)
                        .strong(),
                    );
                    if ui.small_button("Cancelar").clicked() {
                        self.choosing_snap_peer = false;
                    }
                });
            }
            if let Some(slot) = self.keyboard_preview(ui, PreviewMode::Magnetic, self.edit_slot) {
                if self.choosing_snap_peer {
                    if slot != self.edit_slot {
                        self.pending = Some(Action::ApplySnap(slot, true));
                    }
                    self.choosing_snap_peer = false;
                } else {
                    self.edit_slot = slot;
                    self.sync_magnetic_edits();
                }
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Verde = Rapid Trigger · vermelho = SnapKey")
                    .size(11.5)
                    .color(MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Recarregar").clicked() {
                        self.pending = Some(Action::LoadHall);
                    }
                });
            });
        });

        let slot = self.edit_slot;
        let key_name = self.key_label(slot);
        let mut apply_rt = None;
        let mut apply_snap = None;
        let mut apply_hv = None;

        card(ui, &format!("Tecla {key_name}"), |ui| {
            let mut checked = self.rt_enabled;
            if ui
                .checkbox(&mut checked, "Rapid Trigger")
                .on_hover_text("A tecla dispara de novo ao soltar, sem esperar o retorno completo.")
                .clicked()
                {
                    apply_rt = Some(checked);
                }

                for (label, sub, value, target) in [
                    (
                        "Pressão",
                     hall_effect::SUB_TRAVEL,
                     self.edit_travel,
                     &mut self.edit_travel,
                    ),
                    (
                        "Retorno",
                     hall_effect::SUB_LIFT_TRAVEL,
                     self.edit_lift,
                     &mut self.edit_lift,
                    ),
                ] {
                    ui.horizontal(|ui| {
                        ui.add_sized([80.0, 18.0], egui::Label::new(label));
                        let mut v = value;
                        ui.add(egui::Slider::new(&mut v, 0.0..=3.4).suffix(" mm"));
                        if ui.small_button("Aplicar").clicked() {
                            apply_hv = Some((sub, v));
                        }
                        *target = v;
                    });
                }

                ui.separator();
                let peer = self.snap_peer;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SnapKey").color(MUTED));
                    if peer == 255 {
                        ui.label("sem par");
                    } else {
                        ui.label(
                            RichText::new(format!("{} ↔ {}", self.key_label(peer), key_name))
                            .color(TEXT),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Escolher parceira").clicked() {
                        self.choosing_snap_peer = true;
                    }
                    if peer != 255 && ui.button("Remover par").clicked() {
                        apply_snap = Some((peer, false));
                    }
                });

                egui::CollapsingHeader::new("Avançado")
                .id_salt("hall-advanced")
                .default_open(false)
                .show(ui, |ui| {
                    for (label, sub, value, target) in [
                        (
                            "Disparo",
                         hall_effect::SUB_FIRE_PRESS,
                         self.edit_fire_press,
                         &mut self.edit_fire_press,
                        ),
                        (
                            "Soltura",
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
                            ui.add_sized([80.0, 18.0], egui::Label::new(label));
                            let mut v = value;
                            ui.add(egui::Slider::new(&mut v, 0.0..=3.4).suffix(" mm"));
                            if ui.small_button("Aplicar").clicked() {
                                apply_hv = Some((sub, v));
                            }
                            *target = v;
                        });
                    }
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

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Flat keycap: rounded rectangle with a centred label.
fn keycap(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    label: &str,
    fill: Color32,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let (bg, fg) = if selected {
            (ACCENT, ON_ACCENT)
        } else if response.hovered() {
            (mix(fill, Color32::WHITE, 0.12), TEXT)
        } else {
            (fill, TEXT)
        };
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(7), bg);
        let font = if label.chars().count() as f32 * 6.5 > rect.width() - 6.0 {
            9.5
        } else {
            11.5
        };
        p.text(
            rect.center(),
               Align2::CENTER_CENTER,
               label,
               FontId::new(font, FontFamily::Proportional),
               fg,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn nav(ui: &mut egui::Ui, current: &mut Tab, tab: Tab, label: &str) {
    let selected = *current == tab;
    let (rect, response) =
    ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.0), egui::Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, CornerRadius::same(8), CARD_HI);
        p.circle_filled(egui::pos2(rect.right() - 14.0, rect.center().y), 3.0, ACCENT);
    } else if response.hovered() {
        p.rect_filled(
            rect,
            CornerRadius::same(8),
                      Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        );
    }
    p.text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
           Align2::LEFT_CENTER,
           label,
           FontId::new(14.5, FontFamily::Proportional),
           if selected { TEXT } else { MUTED },
    );
    if response.clicked() {
        *current = tab;
    }
}

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
    .fill(CARD)
    .corner_radius(12)
    .inner_margin(Margin::same(16))
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
        ui.add_space(2.0);
        add(ui);
    });
    ui.add_space(2.0);
}

/// Single filled button — the only strongly coloured control in the app.
fn accent_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(ON_ACCENT))
        .fill(ACCENT)
        .min_size(egui::vec2(0.0, 34.0)),
    )
}

fn grid_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [120.0, 18.0],
            egui::Label::new(RichText::new(label).color(MUTED)),
        );
        ui.label(RichText::new(value).color(TEXT));
    });
}

/// Vendor palette as small round swatches plus a free colour picker.
fn color_picker(ui: &mut egui::Ui, rgb: &mut [u8; 3]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (idx, packed) in rgb::COMMON_COLORS {
            let idx = idx as usize;
            let value = [
                ((packed >> 16) & 0xff) as u8,
                  ((packed >> 8) & 0xff) as u8,
                  (packed & 0xff) as u8,
            ];
            let (rect, response) =
            ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
            let p = ui.painter();
            p.circle_filled(rect.center(), 11.0, Color32::from_rgb(value[0], value[1], value[2]));
            if *rgb == value {
                p.circle_stroke(rect.center(), 13.0, egui::Stroke::new(2.0_f32, TEXT));
            }
            if response.clicked() {
                *rgb = value;
            }
            response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(COLOR_LABELS[idx]);
        }
        ui.color_edit_button_srgb(rgb);
    });
}
