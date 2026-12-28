pub mod dark;
pub mod light;

use gpui::{App, Context, Rgba, rgb};
use gpui_kit::component::{Theme as ComponentTheme, ThemeMode};

#[derive(Clone, Copy)]
pub struct PrimaryColors {
    pub fill: Rgba,
    pub border: Rgba,
    pub text: Rgba,
}

pub trait Theme: 'static + Send + Sync {
    fn background(&self) -> Rgba;
    fn surface(&self) -> Rgba;
    fn input_background(&self) -> Option<Rgba> {
        None
    }
    fn surface_hover(&self) -> Rgba;
    fn border(&self) -> Rgba;
    fn text_color(&self) -> Rgba;
    fn text_muted(&self) -> Rgba;
    fn accent(&self) -> Rgba;
    fn primary(&self) -> PrimaryColors;

    fn downloading(&self) -> Rgba;
    fn paused(&self) -> Rgba;
    fn completed(&self) -> Rgba;
    fn error(&self) -> Rgba;

    fn is_dark(&self) -> bool {
        true
    }

    fn bg_alt(&self) -> Rgba {
        self.surface()
    }

    fn bg_elevated(&self) -> Rgba {
        self.input_background().unwrap_or_else(|| self.surface())
    }

    fn bg_hover(&self) -> Rgba {
        self.surface_hover()
    }

    fn bg_active(&self) -> Rgba {
        self.surface_hover().blend(self.border().opacity(0.45))
    }

    fn color(&self) -> Rgba {
        self.text_color()
    }

    fn color_alt(&self) -> Rgba {
        self.accent()
    }

    fn color_muted(&self) -> Rgba {
        self.text_muted()
    }

    fn border_focus(&self) -> Rgba {
        self.accent()
    }

    fn accent_hover(&self) -> Rgba {
        if self.is_dark() {
            self.accent().blend(rgb(0xffffff).opacity(0.12))
        } else {
            self.accent().blend(rgb(0x000000).opacity(0.12))
        }
    }

    fn accent_fg(&self) -> Rgba {
        self.primary().text
    }

    fn success(&self) -> Rgba {
        self.completed()
    }

    fn warning(&self) -> Rgba {
        self.paused()
    }

    fn danger(&self) -> Rgba {
        self.error()
    }
}

pub fn parse_hex_color(hex: &str) -> Option<Rgba> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    u32::from_str_radix(clean, 16).ok().map(rgb)
}

pub struct ThemeManager {
    active_theme: Box<dyn Theme>,
    accent_override: Option<Rgba>,
    is_dark: bool,
}

impl Default for ThemeManager {
    fn default() -> Self {
        Self {
            active_theme: Box::new(dark::DarkTheme),
            accent_override: None,
            is_dark: true,
        }
    }
}

impl Theme for ThemeManager {
    fn background(&self) -> Rgba {
        self.active_theme.background()
    }

    fn surface(&self) -> Rgba {
        self.active_theme.surface()
    }

    fn input_background(&self) -> Option<Rgba> {
        self.active_theme.input_background()
    }

    fn surface_hover(&self) -> Rgba {
        self.active_theme.surface_hover()
    }

    fn border(&self) -> Rgba {
        self.active_theme.border()
    }

    fn text_color(&self) -> Rgba {
        self.active_theme.text_color()
    }

    fn text_muted(&self) -> Rgba {
        self.active_theme.text_muted()
    }

    fn accent(&self) -> Rgba {
        self.accent_override
            .unwrap_or_else(|| self.active_theme.accent())
    }

    fn primary(&self) -> PrimaryColors {
        self.active_theme.primary()
    }

    fn downloading(&self) -> Rgba {
        self.active_theme.downloading()
    }

    fn paused(&self) -> Rgba {
        self.active_theme.paused()
    }

    fn completed(&self) -> Rgba {
        self.active_theme.completed()
    }

    fn error(&self) -> Rgba {
        self.active_theme.error()
    }

    fn is_dark(&self) -> bool {
        self.is_dark
    }
}

impl ThemeManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> &dyn Theme {
        self
    }

    pub fn apply_mode(mode: &str, cx: &mut App) {
        let is_dark = mode != "light";
        let (theme, component_mode): (Box<dyn Theme>, _) = if is_dark {
            (Box::new(dark::DarkTheme), ThemeMode::Dark)
        } else {
            (Box::new(light::LightTheme), ThemeMode::Light)
        };
        let active_bg = theme.background();
        let active_border = theme.border();
        let manager = cx.global_mut::<Self>();
        manager.active_theme = theme;
        manager.is_dark = is_dark;
        ComponentTheme::change(component_mode, None, cx);

        ComponentTheme::update(cx, |theme| {
            theme.window_radius = gpui::px(12.0);
            theme.colors.background = active_bg.into();
            theme.colors.window_border = active_border.into();
            if component_mode.is_dark() {
                let dark = dark::DarkTheme;
                theme.colors.popover = dark.surface().into();
                theme.colors.list_hover = dark.surface_hover().into();
                theme.colors.border = dark.border().into();
                theme.colors.input = dark.border().into();
                theme.colors.foreground = dark.text_color().into();
                theme.colors.muted_foreground = dark.text_muted().into();
            }
        });
    }

    pub fn set_accent(&mut self, color: Option<Rgba>) {
        self.accent_override = color;
    }

    pub fn set_accent_hex(&mut self, hex: &str) {
        self.accent_override = parse_hex_color(hex);
    }
}

impl gpui::Global for ThemeManager {}

pub trait ActiveTheme {
    fn theme(&self) -> &dyn Theme;
    fn themes(&self) -> &dyn Theme {
        self.theme()
    }
    fn is_dark(&self) -> bool {
        self.theme().is_dark()
    }
}

impl<'a, T> ActiveTheme for Context<'a, T> {
    fn theme(&self) -> &dyn Theme {
        self.global::<ThemeManager>().active()
    }
}

impl ActiveTheme for App {
    fn theme(&self) -> &dyn Theme {
        self.global::<ThemeManager>().active()
    }
}
