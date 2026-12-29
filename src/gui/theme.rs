use eframe::egui::*;
pub const RADIUS: CornerRadius = CornerRadius::same(3);
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheme {
    #[default]
    Graphite,
    Night,
    Snow,
    Paper,
    GruvboxDark,
    GruvboxLight,
    SolarizedDark,
    SolarizedLight,
    CatppuccinMocha,
    CatppuccinLatte,
    #[serde(alias = "dracula")]
    TokyoNight,
    #[serde(alias = "alucard")]
    TokyoDay,
    EverforestDark,
    EverforestLight,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub field: Color32,
    pub selected: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub off: Color32,
    pub unknown: Color32,
}

impl Scheme {
    const ALL: [(Self, &'static str); 14] = [
        (Self::Graphite, "Графит"),
        (Self::Night, "Полночь"),
        (Self::Snow, "Снег"),
        (Self::Paper, "Бумага"),
        (Self::GruvboxDark, "Gruvbox Dark"),
        (Self::GruvboxLight, "Gruvbox Light"),
        (Self::SolarizedDark, "Solarized Dark"),
        (Self::SolarizedLight, "Solarized Light"),
        (Self::CatppuccinMocha, "Catppuccin Mocha"),
        (Self::CatppuccinLatte, "Catppuccin Latte"),
        (Self::TokyoNight, "Tokyo Night"),
        (Self::TokyoDay, "Tokyo Day"),
        (Self::EverforestDark, "Everforest Dark"),
        (Self::EverforestLight, "Everforest Light"),
    ];
    fn colors(self) -> Palette {
        let [bg, panel, field, selected, text, secondary, muted, accent, success, warning, error, off, unknown] =
            match self {
                Self::EverforestDark => [
                    0x222e2b, 0x2b3934, 0x34433c, 0x405344, 0xe7e5cd, 0xd3dcc7, 0xc3cfbb, 0x9de1d6,
                    0xbde69b, 0xffd69a, 0xffb3ab, 0x53695b, 0xb7783b,
                ],
                Self::EverforestLight => [
                    0xf6f8ed, 0xe9f0e2, 0xdfe9d7, 0xc6debe, 0x263830, 0x374e40, 0x465942, 0x095855,
                    0x33580e, 0x714600, 0x972d32, 0xa6b9a2, 0x9a781c,
                ],
                Self::Graphite => [
                    0x191c22, 0x20242c, 0x2b313c, 0x30435b, 0xe6eaf2, 0xc0cada, 0xafbdcf, 0x98caff,
                    0x79e3bc, 0xffc789, 0xffa19b, 0x454e5e, 0x927342,
                ],
                Self::Night => [
                    0x101725, 0x182134, 0x222e43, 0x273c51, 0xe7efff, 0xc0cfe6, 0xaabbd4, 0x72e2e4,
                    0xc8b5ff, 0xffcd86, 0xff999e, 0x394b68, 0x886745,
                ],
                Self::Snow => [
                    0xffffff, 0xf5f7fb, 0xe6ebf3, 0xcde1fc, 0x19263a, 0x354763, 0x475873, 0x084f9e,
                    0x006448, 0x844500, 0xb51d35, 0xc6ceda, 0xb08a45,
                ],
                Self::Paper => [
                    0xfffcf4, 0xf7f2e7, 0xeee7d9, 0xcce4db, 0x2e302a, 0x47483d, 0x54584d, 0x006152,
                    0x644299, 0x804310, 0xab2336, 0xd1cabc, 0xad8849,
                ],
                Self::GruvboxDark => [
                    0x282828, 0x32302f, 0x3c3836, 0x504536, 0xebdbb2, 0xd5c4a1, 0xc2b398, 0xfabd2f,
                    0xb8bb26, 0xff9e37, 0xff9a85, 0x665c54, 0xb57614,
                ],
                Self::GruvboxLight => [
                    0xfbf1c7, 0xf2e5bc, 0xebdbb2, 0xe6cda1, 0x3c3836, 0x504945, 0x61574f, 0x8f3f00,
                    0x545e00, 0x944000, 0x9d0006, 0xc6b88e, 0xaf8b34,
                ],
                Self::SolarizedDark => [
                    0x002b36, 0x073642, 0x0d3d48, 0x134753, 0xfdf6e3, 0xb5c6c7, 0xa2b0b0, 0x5cb5f6,
                    0x57c7ba, 0xe3b642, 0xff8c86, 0x45646b, 0x977628,
                ],
                Self::SolarizedLight => [
                    0xfdf6e3, 0xeee8d5, 0xe6e1d0, 0xc8dfdb, 0x073642, 0x264d57, 0x4d636a, 0x126199,
                    0x006b65, 0x835600, 0xb22c2c, 0xc2c7ba, 0xb58900,
                ],
                Self::CatppuccinMocha => [
                    0x1e1e2e, 0x181825, 0x313244, 0x41435e, 0xcdd6f4, 0xbac2de, 0xabb2cd, 0xcba6f7,
                    0xa6e3a1, 0xfab387, 0xfc94b1, 0x585b70, 0x997954,
                ],
                Self::CatppuccinLatte => [
                    0xeff1f5, 0xe6e9ef, 0xdce0e8, 0xd6cdf1, 0x303145, 0x41445a, 0x555870, 0x7524b6,
                    0x236726, 0x954100, 0xb60432, 0xb5b9c9, 0xad834c,
                ],
                Self::TokyoNight => [
                    0x1a1b26, 0x202232, 0x292e42, 0x303960, 0xc0caf5, 0xb5bfeb, 0xa9b1d6, 0x8db0ff,
                    0x9ece6a, 0xe0af68, 0xff899d, 0x494e72, 0x96743e,
                ],
                Self::TokyoDay => [
                    0xe1e2e7, 0xe9eaf0, 0xd9dce6, 0xc7d4ee, 0x283457, 0x344468, 0x425373, 0x174bac,
                    0x315e10, 0x7a4600, 0x9b1c42, 0xadb7d0, 0x9a781c,
                ],
            }
            .map(|v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8));
        Palette {
            bg,
            panel,
            field,
            selected,
            text,
            secondary,
            muted,
            accent,
            success,
            warning,
            error,
            off,
            unknown,
        }
    }
    fn dark(self) -> bool {
        matches!(
            self,
            Self::Graphite
                | Self::Night
                | Self::SolarizedDark
                | Self::GruvboxDark
                | Self::CatppuccinMocha
                | Self::TokyoNight
                | Self::EverforestDark
        )
    }
    pub fn apply(self, ctx: &Context) {
        self.colors().apply(ctx, self.dark());
    }
}
impl Palette {
    fn apply(self, ctx: &Context, dark: bool) {
        let id = Id::new("ax12.palette");
        if ctx.data(|d| d.get_temp::<(Palette, bool)>(id)) == Some((self, dark)) {
            return;
        }
        ctx.data_mut(|d| d.insert_temp(id, (self, dark)));
        let c = self;
        ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
        ctx.style_mut(|s| {
            s.spacing.item_spacing = vec2(BUTTON_GAP, 7.);
            s.spacing.button_padding = vec2(10., 5.);
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(15.));
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(15.));
            s.text_styles
                .insert(TextStyle::Monospace, FontId::monospace(14.));
            s.interaction.tooltip_grace_time = 0.;
            let v = &mut s.visuals;
            v.window_corner_radius = RADIUS;
            v.menu_corner_radius = RADIUS;
            v.window_fill = c.panel;
            v.panel_fill = c.panel;
            v.window_stroke.color = c.off;
            v.faint_bg_color = c.field;
            v.extreme_bg_color = c.bg;
            v.text_edit_bg_color = Some(c.bg);
            v.code_bg_color = c.field;
            v.hyperlink_color = c.accent;
            v.weak_text_color = Some(c.muted);
            v.warn_fg_color = c.warning;
            v.error_fg_color = c.error;
            v.text_cursor.stroke.color = c.accent;
            v.selection.bg_fill = c.selected;
            v.selection.stroke.color = c.accent;
            let w = &mut v.widgets;
            for (widget, fill, fg, border) in [
                (&mut w.noninteractive, c.panel, c.text, c.off),
                (&mut w.inactive, c.field, c.text, c.off),
                (&mut w.hovered, c.selected, c.text, c.accent),
                (&mut w.active, c.selected, c.accent, c.accent),
                (&mut w.open, c.selected, c.accent, c.accent),
            ] {
                widget.corner_radius = RADIUS;
                widget.bg_fill = fill;
                widget.weak_bg_fill = fill;
                widget.fg_stroke.color = fg;
                widget.bg_stroke = Stroke::new(1.0_f32, border);
            }
        });
    }
}
pub fn palette(ctx: &Context) -> Palette {
    ctx.data(|d| d.get_temp::<(Palette, bool)>(Id::new("ax12.palette")))
        .map(|p| p.0)
        .unwrap_or_else(|| Scheme::default().colors())
}

pub fn choice(active: bool, label: impl Into<WidgetText>) -> impl Widget {
    move |ui: &mut Ui| {
        let c = palette(ui.ctx());
        let button = Button::new(label).selected(active);
        if active {
            return ui.add(
                button
                    .fill(c.selected)
                    .stroke(Stroke::new(1.0_f32, c.accent)),
            );
        }
        // Soften only the idle outline, keeping hover and keyboard focus intact.
        let border = ui.visuals().widgets.inactive.bg_stroke.color;
        ui.visuals_mut().widgets.inactive.bg_stroke.color = border.lerp_to_gamma(c.field, 0.2);
        let response = ui.add(button);
        ui.visuals_mut().widgets.inactive.bg_stroke.color = border;
        response
    }
}

pub fn select<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, label: impl Into<WidgetText>) {
    if ui.add(choice(*current == value, label)).clicked() {
        *current = value;
    }
}

mod custom;
pub use custom::Themes;
fn luminance(c: Color32) -> f64 {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|channel| {
        let x = f64::from(channel) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

impl Palette {
    fn contrast(self) -> f64 {
        let c = self;
        let mut min = 21.0_f64;
        for fg in [
            c.text,
            c.secondary,
            c.muted,
            c.accent,
            c.success,
            c.warning,
            c.error,
        ] {
            for bg in [c.bg, c.panel, c.field, c.selected] {
                let (a, b) = (luminance(fg), luminance(bg));
                min = min.min((a.max(b) + 0.05) / (a.min(b) + 0.05));
            }
        }
        min
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_contrast_on_all_surfaces() {
        for (scheme, label) in Scheme::ALL {
            let ratio = scheme.colors().contrast();
            assert!(ratio >= 4.5, "{label} {ratio}");
        }
    }
    #[test]
    fn previous_settings_and_live_switch() {
        let mut old = serde_json::to_value(crate::settings::Settings::default()).unwrap();
        old.as_object_mut().unwrap().remove("theme");
        old.as_object_mut().unwrap().remove("tooltips");
        let settings: crate::settings::Settings = serde_json::from_value(old).unwrap();
        assert_eq!(settings.theme, Scheme::Graphite);
        assert!(settings.tooltips);
        let ctx = Context::default();
        let mut app = crate::App::new(&ctx);
        app.machine.lock().unwrap().toggle();
        let cycles = app.machine.lock().unwrap().board.cpu().cycles();
        for (scheme, _) in Scheme::ALL.into_iter().rev() {
            app.store.settings.theme = scheme;
            let _ = ctx.run(RawInput::default(), |ctx| app.frame(ctx));
            let v = &ctx.style().visuals;
            assert_eq!(v.panel_fill, scheme.colors().panel);
            assert_eq!(v.selection.bg_fill, palette(&ctx).selected);
            assert_eq!(v.dark_mode, scheme.dark());
            let m = app.machine.lock().unwrap();
            assert!(m.running);
            assert_eq!(m.board.cpu().cycles(), cycles);
        }
    }
}

#[test]
fn retired_theme_settings_keep_the_light_or_dark_mode() {
    for (old, new) in [
        ("dracula", Scheme::TokyoNight),
        ("alucard", Scheme::TokyoDay),
    ] {
        let scheme: Scheme = serde_json::from_value(serde_json::json!(old)).unwrap();
        assert_eq!(scheme, new);
        assert_ne!(serde_json::to_value(scheme).unwrap(), old);
    }
}

const BUTTON_GAP: f32 = 6.;

pub(super) fn menu(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui)) {
    Popup::menu(&ui.button(title)).gap(MENU_GAP).show(contents);
}

// egui leaves two points between the outer edges of adjacent menus.
const MENU_GAP: f32 = 2.;

pub(super) fn dropdown(
    ui: &mut Ui,
    width: f32,
    title: impl Into<WidgetText>,
    close: PopupCloseBehavior,
    contents: impl FnOnce(&mut Ui),
) -> Response {
    let button = Button::new(title)
        .right_text(RichText::new("▾").monospace())
        .truncate();
    let response = ui.add_sized([width, ui.spacing().interact_size.y], button);
    Popup::menu(&response)
        .gap(MENU_GAP)
        .width(width)
        .close_behavior(close)
        .show(|ui| {
            ui.set_min_width(ui.available_width());
            ScrollArea::vertical()
                .max_height(ui.spacing().combo_height)
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
                    contents(ui);
                });
        });
    response
}

pub(super) fn compact(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.button_padding = vec2(7., 4.);
    spacing.interact_size.y = 26.;
    spacing.item_spacing = vec2(BUTTON_GAP, 5.);
}

pub(super) fn module_title(ui: &mut Ui, title: &str) -> Response {
    ui.label(
        RichText::new(title)
            .color(palette(ui.ctx()).accent)
            .strong(),
    )
}

// A full-height footer would keep the previous modal height after content shrinks.
pub(super) fn dialog_row<R>(ui: &mut Ui, buttons: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), buttons)
}

pub(super) fn dialog_actions(ui: &mut Ui, primary: &str) -> bool {
    dialog_row(ui, |ui| {
        let confirmed = ui.button(primary).clicked();
        if ui.button("Отмена").clicked() {
            ui.close();
        }
        confirmed
    })
    .inner
}
