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

// Material You 3 — dark scheme seeded from the reference image's green accent
// (#00c61c) over warm neutral surfaces (#2c2727 / #1e1e1e).
const SURFACE: Color32 = Color32::from_rgb(27, 27, 28);
const SURFACE_LOW: Color32 = Color32::from_rgb(35, 31, 31);
const SURFACE_CONTAINER: Color32 = Color32::from_rgb(44, 39, 39);
const SURFACE_CONTAINER_HIGH: Color32 = Color32::from_rgb(60, 56, 56);
const SURFACE_CONTAINER_HIGHEST: Color32 = Color32::from_rgb(74, 68, 68);

const PRIMARY: Color32 = Color32::from_rgb(183, 245, 178);
const PRIMARY_FILL: Color32 = Color32::from_rgb(0, 198, 28);
const ON_PRIMARY: Color32 = Color32::from_rgb(6, 49, 11);
const PRIMARY_CONTAINER: Color32 = Color32::from_rgb(30, 81, 36);
const ON_PRIMARY_CONTAINER: Color32 = Color32::from_rgb(196, 247, 190);
const TERTIARY: Color32 = Color32::from_rgb(168, 218, 208);

const ON_SURFACE: Color32 = Color32::from_rgb(230, 225, 229);
const ON_SURFACE_VARIANT: Color32 = Color32::from_rgb(194, 190, 197);
const OUTLINE: Color32 = Color32::from_rgb(142, 138, 147);
const OUTLINE_VARIANT: Color32 = Color32::from_rgb(73, 69, 79);

const ERROR: Color32 = Color32::from_rgb(255, 180, 171);
const ERROR_CONTAINER: Color32 = Color32::from_rgb(105, 0, 5);
const WARN: Color32 = Color32::from_rgb(255, 216, 168);

// Compatibility aliases used throughout the widgets.
const BG: Color32 = SURFACE;
const PANEL: Color32 = SURFACE_LOW;
const CARD: Color32 = SURFACE_CONTAINER;
const CARD_HOVER: Color32 = SURFACE_CONTAINER_HIGH;
const ACCENT: Color32 = PRIMARY;
const ACCENT_DIM: Color32 = Color32::from_rgb(53, 90, 56);
const CYAN: Color32 = TERTIARY;
const TEXT: Color32 = ON_SURFACE;
const MUTED: Color32 = ON_SURFACE_VARIANT;
const OK: Color32 = PRIMARY;
const ERR: Color32 = ERROR;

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

fn paint_keyboard(ui: &egui::Ui, rect: egui::Rect) {
    let painter = ui.painter();
    let body = rect.shrink2(egui::vec2(20.0, 36.0));
    painter.rect_filled(body, CornerRadius::same(12), Color32::from_rgb(19, 18, 20));
    painter.rect_stroke(body, CornerRadius::same(12), egui::Stroke::new(1.0, Color32::from_rgb(92, 87, 94)), egui::StrokeKind::Inside);
    let rows: [&[f32]; 5] = [
        &[1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.7],
        &[1.5,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.5],
        &[1.75,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,2.0],
        &[2.25,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,1.0,2.75],
        &[1.25,1.25,1.25,1.25,6.25,1.25,1.25,1.25],
    ];
    let gap = 4.0;
    let row_h = (body.height() - gap * 4.0) / 5.0;
    let total_units = 15.0;
    let unit = (body.width() - gap * 13.0) / total_units;
    let spectrum = [
        Color32::from_rgb(86, 55, 190), Color32::from_rgb(46, 91, 220),
        Color32::from_rgb(28, 155, 190), Color32::from_rgb(42, 170, 103),
        Color32::from_rgb(180, 170, 50), Color32::from_rgb(205, 105, 49),
    ];
    for (row_idx, widths) in rows.iter().enumerate() {
        let mut x = body.left();
        let y = body.top() + row_idx as f32 * (row_h + gap);
        for (idx, width) in widths.iter().enumerate() {
            let w = unit * width + gap * (width - 1.0);
            let key = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, row_h));
            let color = spectrum[((idx + row_idx * 2) * spectrum.len() / 14).min(spectrum.len()-1)];
            painter.rect_filled(key, CornerRadius::same(4), Color32::from_rgb(26, 25, 29));
            painter.rect_stroke(key, CornerRadius::same(4), egui::Stroke::new(2.0, color), egui::StrokeKind::Inside);
            painter.rect_filled(key.shrink(4.0), CornerRadius::same(3), Color32::from_rgb(36, 34, 39));
            x += w + gap;
        }
    }
}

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
            keymap_slot: 0,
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
            Action::Refresh => {
                self.reload_scalars();
                self.reload_keymaps();
                self.reload_hall();
                if self.level != Level::Error {
                    self.level = Level::Ok;
                    self.message = "Estado recarregado.".into();
                }
            }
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
                        device.write_key_slot(self.edit_layer, 0, self.keymap_slot, usage, true);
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
    visuals.selection.bg_fill = PRIMARY_CONTAINER;
    visuals.hyperlink_color = CYAN;
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = ERROR;
    visuals.widgets.noninteractive.bg_fill = SURFACE_LOW;
    visuals.widgets.noninteractive.fg_stroke.color = ON_SURFACE_VARIANT;
    visuals.widgets.inactive.bg_fill = SURFACE_CONTAINER_HIGHEST;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_CONTAINER_HIGH;
    visuals.widgets.inactive.fg_stroke.color = ON_SURFACE;
    visuals.widgets.hovered.bg_fill = SURFACE_CONTAINER_HIGHEST;
    visuals.widgets.hovered.weak_bg_fill = SURFACE_CONTAINER_HIGH;
    visuals.widgets.hovered.fg_stroke.color = ON_SURFACE;
    visuals.widgets.active.bg_fill = PRIMARY_FILL;
    visuals.widgets.active.weak_bg_fill = PRIMARY_CONTAINER;
    visuals.widgets.active.fg_stroke.color = ON_PRIMARY;
    // Material You uses pill-shaped buttons and fully rounded chips.
    visuals.widgets.active.corner_radius = CornerRadius::same(20);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(20);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(20);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(12);
    visuals.window_corner_radius = CornerRadius::same(28);
    visuals.menu_corner_radius = CornerRadius::same(20);
    visuals.selection.stroke.color = PRIMARY;
    visuals.button_frame = true;
    visuals.collapsing_header_frame = true;
    visuals.slider_trailing_fill = true;
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(16.0, 9.0);
    style.spacing.slider_width = 240.0;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(24.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.5, FontFamily::Proportional));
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
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(SURFACE_LOW).inner_margin(Margin::same(22)))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Fun 60 Pro").size(28.0).color(TEXT).strong());
                    ui.add_space(18.0);

                    let width = ui.available_width().min(820.0);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 245.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, CornerRadius::same(12), SURFACE);
                    ui.painter().rect_stroke(rect, CornerRadius::same(12),
                        egui::Stroke::new(1.2, Color32::from_rgb(12, 10, 10)), egui::StrokeKind::Inside);
                    paint_keyboard(ui, rect);

                    ui.add_space(24.0);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 5.0 * 112.0 - 4.0 * 10.0).max(0.0) * 0.5);
                        let buttons = [
                            ("⚙", "Misc", Tab::Settings),
                            ("▦", "Hall", Tab::Magnetic),
                            ("⌂", "Home", Tab::Status),
                            ("☼", "Lights", Tab::Lighting),
                            ("⌘", "Debug", Tab::Debug),
                        ];
                        for (glyph, label, tab) in buttons {
                            let selected = self.tab == tab;
                            let fill = if selected { PRIMARY_CONTAINER } else { SURFACE_CONTAINER };
                            let button = ui.add_sized([112.0, 78.0],
                                egui::Button::new(
                                    RichText::new(format!("{glyph}\n{label}")).size(16.0)
                                        .color(if selected { ON_PRIMARY_CONTAINER } else { TEXT })
                                ).fill(fill).corner_radius(12));
                            if button.clicked() { self.tab = tab; }
                        }
                    });
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let connected = self.device.is_some();
                        let color = if connected { PRIMARY_FILL } else { ERR };
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 6.0, color);
                        ui.label(RichText::new(if connected { "Connected" } else { "Disconnected" })
                            .size(16.0).color(TEXT));
                        if !connected && ui.button("Reconnect").clicked() {
                            self.pending = Some(Action::Reconnect);
                        }
                    });
                });

                ui.add_space(12.0);
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    match self.tab {
                        Tab::Status => self.status_tab(ui),
                        Tab::Lighting => self.lighting_tab(ui),
                        Tab::Settings => self.settings_tab(ui),
                        Tab::Keymap => self.keymap_tab(ui),
                        Tab::Magnetic => self.magnetic_tab(ui),
                        Tab::Debug => self.debug_tab(ui),
                    }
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
                    let (logo, _) =
                        ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(logo, CornerRadius::same(12), PRIMARY_CONTAINER);
                    ui.painter().text(
                        logo.center(),
                        Align2::CENTER_CENTER,
                        "K",
                        FontId::new(20.0, FontFamily::Proportional),
                        PRIMARY,
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("KeyCore").size(19.0).strong().color(TEXT));
                        ui.label(
                            RichText::new("FUN60 PRO · controle nativo para Linux")
                                .size(11.5)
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
            .exact_width(210.0)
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

    fn debug_tab(&mut self, ui: &mut egui::Ui) {
        card(ui, "Diagnóstico", |ui| {
            grid_row(ui, "Dispositivo", if self.device.is_some() { "FUN60 PRO conectado" } else { "Não conectado" });
            if let Some(device) = &self.device {
                grid_row(ui, "VID:PID", &format!("{:04x}:{:04x}", device.identity.vendor_id, device.identity.product_id));
                grid_row(ui, "Interface USB", &device.identity.interface.to_string());
                grid_row(ui, "Firmware", &format!("{:#06x}", device.identity.usb_version));
            }
            grid_row(ui, "Último evento", &self.message);
            if let Some(error) = &self.error {
                ui.colored_label(ERR, error);
            }
            ui.horizontal(|ui| {
                if accent_button(ui, "Reconectar").clicked() { self.pending = Some(Action::Reconnect); }
                if ui.button("Recarregar estado").clicked() { self.pending = Some(Action::Refresh); }
                if ui.button("Abrir editor de teclas").clicked() { self.tab = Tab::Keymap; }
            });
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

        card(ui, "Atalhos", |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Ajustar cores").clicked() {
                    self.tab = Tab::Lighting;
                }
                if ui.button("Editar teclas").clicked() {
                    self.tab = Tab::Keymap;
                }
                if ui.button("Rapid Trigger e SnapKey").clicked() {
                    self.tab = Tab::Magnetic;
                }
                if ui.button("Desempenho").clicked() {
                    self.tab = Tab::Settings;
                }
            });
        });

        ui.add_space(4.0);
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
                color_preview(ui, light.rgb, &light.effect);
                ui.add_space(10.0);

                ui.label(RichText::new("Efeito").color(MUTED).size(12.0));
                egui::Grid::new("effects")
                    .num_columns(4)
                    .spacing([5.0, 5.0])
                    .show(ui, |ui| {
                        for (idx, name) in rgb::LIGHT_EFFECTS.iter().enumerate() {
                            let selected = light.effect_index == idx as u8;
                            let label = EFFECT_LABELS[idx];
                            let button = ui.add_sized(
                                [118.0, 28.0],
                                egui::Button::new(
                                    RichText::new(label).size(11.5).color(if selected {
                                        ON_PRIMARY_CONTAINER
                                    } else {
                                        TEXT
                                    }),
                                )
                                .fill(if selected {
                                    PRIMARY_CONTAINER
                                } else {
                                    CARD_HOVER
                                })
                                .corner_radius(14),
                            );
                            let button = button.on_hover_text(*name);
                            if button.clicked() {
                                light.effect_index = idx as u8;
                                light.effect = (*name).to_string();
                            }
                            if (idx + 1) % 4 == 0 {
                                ui.end_row();
                            }
                        }
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Slider::new(&mut light.speed, 0..=rgb::MAX_SPEED).text("Velocidade"),
                    );
                    ui.add(egui::Slider::new(&mut light.bright, 0..=4).text("Brilho"));
                });

                ui.add_space(8.0);
                ui.label(RichText::new("Cor").color(MUTED).size(12.0));
                color_picker(ui, &mut light.rgb);

                ui.add_space(6.0);
                egui::CollapsingHeader::new("Opções avançadas")
                    .id_salt("light-advanced")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.checkbox(&mut light.dazzle, "Modo dazzle (cores em ciclo)");
                        ui.add(egui::Slider::new(&mut light.option, 0..=15).text("Opção"));
                    });

                ui.add_space(10.0);
                apply_light = accent_button(ui, "Aplicar iluminação principal").clicked();
            });
        }

        ui.add_space(4.0);
        if let Some(side) = &mut self.side {
            card(ui, "Iluminação lateral", |ui| {
                color_preview(ui, side.rgb, &side.effect);
                ui.add_space(10.0);

                ui.label(RichText::new("Efeito").color(MUTED).size(12.0));
                ui.horizontal_wrapped(|ui| {
                    for (idx, name) in rgb::SIDE_EFFECTS.iter().enumerate() {
                        let selected = side.effect_index == idx as u8;
                        let button = ui.add_sized(
                            [92.0, 28.0],
                            egui::Button::new(
                                RichText::new(SIDE_EFFECT_LABELS[idx])
                                    .size(11.5)
                                    .color(if selected { ON_PRIMARY_CONTAINER } else { TEXT }),
                            )
                            .fill(if selected {
                                PRIMARY_CONTAINER
                            } else {
                                CARD_HOVER
                            })
                            .corner_radius(14),
                        );
                        let button = button.on_hover_text(*name);
                        if button.clicked() {
                            side.effect_index = idx as u8;
                            side.effect = (*name).to_string();
                        }
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut side.speed, 0..=4).text("Velocidade"));
                    ui.add(egui::Slider::new(&mut side.bright, 0..=4).text("Brilho"));
                });

                ui.add_space(6.0);
                ui.label(RichText::new("Cor").color(MUTED).size(12.0));
                color_picker(ui, &mut side.rgb);

                ui.add_space(6.0);
                ui.checkbox(&mut side.dazzle, "Modo dazzle (cores em ciclo)");

                ui.add_space(10.0);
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
            ui.label(
                RichText::new("A taxa de report define a frequência de polling USB.")
                    .size(11.0)
                    .color(MUTED),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Perfil ativo");
                ui.add(egui::DragValue::new(&mut settings.profile).range(0..=15));
                ui.separator();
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
                ui.label("Estabilização do RT (ms)");
                ui.add(egui::DragValue::new(&mut settings.kb_option.rts_stab_ms).range(0..=125))
                    .on_hover_text("Filtro global do Rapid Trigger, em passos de 25 ms.");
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

        let mut apply_slot = false;
        let mut layer_changed = false;

        card(ui, "Camada", |ui| {
            ui.horizontal(|ui| {
                for layer in 0..keymap::LAYER_COUNT {
                    let selected = self.edit_layer == layer;
                    if ui
                        .add_sized(
                            [78.0, 36.0],
                            egui::Button::new(
                                RichText::new(format!("Camada {}", layer + 1))
                                    .size(12.0)
                                    .color(if selected {
                                        ON_PRIMARY_CONTAINER
                                    } else {
                                        MUTED
                                    }),
                            )
                            .fill(if selected {
                                PRIMARY_CONTAINER
                            } else {
                                CARD_HOVER
                            })
                            .corner_radius(16),
                        )
                        .clicked()
                    {
                        self.edit_layer = layer;
                        layer_changed = true;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if accent_button(ui, "Ler do teclado").clicked() {
                        self.pending = Some(Action::LoadKeymaps);
                    }
                });
            });
        });

        ui.add_space(4.0);
        card(ui, "Selecione uma tecla", |ui| {
            if let Some(slot) = self.keyboard_preview(ui, PreviewMode::Keymap, self.keymap_slot) {
                self.keymap_slot = slot;
                self.sync_keymap_edit();
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Roxo = tecla comum · ciano = Fn · âmbar = macro · brilhante = selecionada",
                )
                .size(11.0)
                .color(MUTED),
            );
        });

        ui.add_space(4.0);
        let slot_name = self.key_label(self.keymap_slot);
        card(
            ui,
            &format!("Remapear {slot_name} (slot {})", self.keymap_slot),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label("Uso HID");
                    ui.add(egui::TextEdit::singleline(&mut self.edit_usage).desired_width(100.0));
                    apply_slot = accent_button(ui, "Aplicar nesta camada").clicked();
                });
                ui.label(
                RichText::new(
                    "Ex.: 0x04 = A, 0x29 = Esc, 0x2C = Espaço. Apenas usos simples (0x00–0xFF) são suportados pelo editor.",
                )
                .size(11.0)
                .color(MUTED),
            );
            },
        );

        if apply_slot {
            self.pending = Some(Action::ApplySlot);
        }
        if layer_changed {
            self.sync_keymap_edit();
        }

        if let Some(layers) = &self.keymaps {
            if let Some(layer) = layers.get(self.edit_layer as usize) {
                ui.add_space(4.0);
                card(
                    ui,
                    &format!("Teclas da camada {}", self.edit_layer + 1),
                    |ui| {
                        egui::Grid::new(format!("km{}", self.edit_layer))
                            .num_columns(4)
                            .striped(true)
                            .spacing([16.0, 5.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("Slot").strong().color(MUTED));
                                ui.label(RichText::new("Tipo").strong().color(MUTED));
                                ui.label(RichText::new("Tecla").strong().color(MUTED));
                                ui.label(RichText::new("Bruto").strong().color(MUTED));
                                ui.end_row();
                                for key in layer.keys() {
                                    ui.label(key.slot.to_string());
                                    ui.label(&key.kind);
                                    ui.label(key.name());
                                    ui.label(
                                        RichText::new(format!(
                                            "{:02x} {:02x} {:02x} {:02x}",
                                            key.raw[0], key.raw[1], key.raw[2], key.raw[3]
                                        ))
                                        .color(MUTED)
                                        .monospace(),
                                    );
                                    ui.end_row();
                                }
                            });
                    },
                );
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

    /// Shared 61-key preview. Returns the slot that was clicked, if any.
    /// The unit size follows the available width so the layout stays responsive.
    fn keyboard_preview(&self, ui: &mut egui::Ui, mode: PreviewMode, selected: u8) -> Option<u8> {
        const SPACING: f32 = 3.0;
        const MAX_UNITS: f32 = 15.25;
        let unit = ((ui.available_width() - 12.0) / MAX_UNITS).clamp(30.0, 48.0);
        let key_h = unit * 0.92;
        let mut clicked = None;

        for (row, widths) in KEY_ROWS.iter().zip(KEY_WIDTHS.iter()) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACING;
                for (slot, width) in row.iter().zip(widths.iter()) {
                    let label = self.key_label(*slot);
                    let mut fill = SURFACE_CONTAINER_HIGH;
                    let mut text_color = TEXT;
                    let mut hint = format!("slot {}", *slot);

                    match mode {
                        PreviewMode::Magnetic => {
                            if let Some(hall) = &self.hall {
                                let key_mode =
                                    hall.key_modes.get(*slot as usize).copied().unwrap_or(0);
                                let pair =
                                    hall.snap_bind.get(*slot as usize).copied().unwrap_or(255);
                                if key_mode & 0x80 == 0 {
                                    fill = Color32::from_rgb(48, 38, 38);
                                    hint = "Rapid Trigger desligado".into();
                                }
                                if pair != 255 {
                                    fill = ERROR_CONTAINER;
                                    text_color = ERROR;
                                    hint = format!("SnapKey com {}", self.key_label(pair));
                                }
                            }
                        }
                        PreviewMode::Keymap => {
                            if let Some(layers) = &self.keymaps {
                                if let Some(layer) = layers.get(self.edit_layer as usize) {
                                    if let Some(key) = layer.slots.get(*slot as usize) {
                                        if !key.is_empty() {
                                            fill = match key.kind.as_str() {
                                                "fn" => Color32::from_rgb(27, 71, 68),
                                                "macro" => Color32::from_rgb(82, 60, 28),
                                                _ => ACCENT_DIM,
                                            };
                                            hint = format!("{} · {}", key.kind, key.name());
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if *slot == selected {
                        fill = PRIMARY_FILL;
                        text_color = ON_PRIMARY;
                    }
                    let response = ui.add_sized(
                        [unit * width, key_h],
                        egui::Button::new(RichText::new(&label).size(11.0).color(text_color))
                            .fill(fill)
                            .corner_radius(14),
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
            ui.vertical_centered(|ui| {
                ui.add_space(36.0);
                ui.label(
                    RichText::new("Leia o estado magnético para editar Rapid Trigger e SnapKey.")
                        .size(15.0)
                        .color(MUTED),
                );
                ui.add_space(10.0);
                if accent_button(ui, "Ler magnetismo").clicked() {
                    self.pending = Some(Action::LoadHall);
                }
            });
            return;
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("Magnetismo").size(19.0).strong().color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Recarregar do teclado").clicked() {
                    self.pending = Some(Action::LoadHall);
                }
            });
        });

        // --- Preview -----------------------------------------------------------
        card(ui, "Selecione uma tecla", |ui| {
            if self.choosing_snap_peer {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Clique na tecla que deve formar o par com a selecionada.")
                            .color(WARN)
                            .strong(),
                    );
                    if ui.small_button("Cancelar").clicked() {
                        self.choosing_snap_peer = false;
                    }
                });
                ui.add_space(4.0);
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

        ui.add_space(4.0);
        card(ui, &format!("Tecla {key_name} · slot {slot}"), |ui| {
            ui.horizontal(|ui| {
                let mut checked = self.rt_enabled;
                if ui
                    .checkbox(&mut checked, "Rapid Trigger ligado")
                    .on_hover_text(
                        "A tecla dispara de novo ao soltar, sem esperar o retorno completo.",
                    )
                    .clicked()
                {
                    apply_rt = Some(checked);
                }
                ui.label(
                    RichText::new(if checked {
                        "resposta rápida"
                    } else {
                        "comportamento normal"
                    })
                    .size(11.0)
                    .color(if checked { OK } else { MUTED }),
                );
            });

            ui.add_space(8.0);
            ui.label(RichText::new("Curso da tecla").color(MUTED).size(12.0));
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

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(
                RichText::new("SnapKey (SOCD)")
                    .strong()
                    .color(TEXT)
                    .size(13.0),
            );
            let peer = self.snap_peer;
            if peer == 255 {
                ui.label(RichText::new("Sem par vinculado.").color(MUTED));
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}", self.key_label(peer)))
                            .strong()
                            .color(ACCENT),
                    );
                    ui.label(RichText::new("↔").color(MUTED));
                    ui.label(RichText::new(&key_name).color(TEXT));
                });
            }
            ui.horizontal(|ui| {
                if accent_button(ui, "Escolher tecla parceira").clicked() {
                    self.choosing_snap_peer = true;
                }
                if ui.button("Remover par").clicked() && peer != 255 {
                    apply_snap = Some((peer, false));
                }
            });
            ui.label(
                RichText::new("Pressionando as duas juntas, elas alternam (ex.: A ↔ D).")
                    .size(11.0)
                    .color(MUTED),
            );

            ui.add_space(8.0);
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
                        RichText::new("Filtro global: Desempenho → Estabilização do RT.")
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
    let text = RichText::new(label).size(14.0).color(if selected {
        ON_PRIMARY_CONTAINER
    } else {
        MUTED
    });
    let fill = if selected {
        PRIMARY_CONTAINER
    } else {
        Color32::TRANSPARENT
    };
    let response = ui.add_sized(
        [174.0, 42.0],
        egui::Button::new(text).fill(fill).corner_radius(21),
    );
    let rect = response.rect;
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
            CornerRadius::same(2),
            PRIMARY_FILL,
        );
    } else {
        ui.painter()
            .circle_filled(rect.right_center() - egui::vec2(14.0, 0.0), 3.0, OUTLINE);
    }
    if response.clicked() {
        *current = tab;
    }
}

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(egui::Stroke::new(0.5_f32, OUTLINE_VARIANT))
        .corner_radius(28)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(18.0).strong().color(TEXT));
            ui.add_space(10.0);
            add(ui);
        });
}

/// Filled tonal button: green container with dark "on-primary" text.
fn accent_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(ON_PRIMARY))
            .fill(PRIMARY_FILL)
            .corner_radius(20)
            .min_size(egui::vec2(0.0, 40.0)),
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

/// Wide strip that previews the selected colour and its hex value.
fn color_preview(ui: &mut egui::Ui, rgb: [u8; 3], effect: &str) {
    let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(20), fill);
    let bright = rgb[0] as u32 * 3 + rgb[1] as u32 * 6 + rgb[2] as u32;
    let text_color = if bright > 900 {
        Color32::from_rgb(20, 20, 28)
    } else {
        Color32::WHITE
    };
    ui.painter().text(
        rect.left_center() + egui::vec2(14.0, 0.0),
        Align2::LEFT_CENTER,
        effect,
        FontId::new(13.5, FontFamily::Proportional),
        text_color,
    );
    ui.painter().text(
        rect.right_center() - egui::vec2(14.0, 0.0),
        Align2::RIGHT_CENTER,
        format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]),
        FontId::new(13.0, FontFamily::Monospace),
        text_color,
    );
}

/// Vendor palette swatches plus a free colour picker.
fn color_picker(ui: &mut egui::Ui, rgb: &mut [u8; 3]) {
    ui.horizontal_wrapped(|ui| {
        for (idx, packed) in rgb::COMMON_COLORS {
            let idx = idx as usize;
            let value = [
                ((packed >> 16) & 0xff) as u8,
                ((packed >> 8) & 0xff) as u8,
                (packed & 0xff) as u8,
            ];
            let selected = *rgb == value;
            let fill = Color32::from_rgb(value[0], value[1], value[2]);
            let stroke = if selected {
                egui::Stroke::new(2.5_f32, PRIMARY)
            } else {
                egui::Stroke::new(1.0_f32, Color32::from_gray(70))
            };
            ui.vertical(|ui| {
                let button = ui.add(
                    egui::Button::new(" ")
                        .fill(fill)
                        .stroke(stroke)
                        .min_size(egui::vec2(46.0, 36.0))
                        .corner_radius(14),
                );
                if button.clicked() {
                    *rgb = value;
                }
                button.on_hover_text(COLOR_LABELS[idx]);
                ui.label(RichText::new(COLOR_LABELS[idx]).size(10.0).color(MUTED));
            });
        }
        ui.vertical(|ui| {
            ui.color_edit_button_srgb(rgb);
            ui.label(RichText::new("Personalizada").size(10.0).color(MUTED));
        });
    });
}
