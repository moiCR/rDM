#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod app_icon;
pub mod assets;
pub mod components;
pub mod filters;
pub mod lang;
pub mod layout;
pub mod modals;
pub mod notifications;
#[rustfmt::skip]
#[path = "pages_modules.rs"]
pub mod pages;
pub mod state;
pub mod theme;

#[cfg(target_os = "linux")]
mod linux_desktop;
#[cfg(windows)]
mod windows_desktop;

use std::sync::Arc;

use gpui::*;
use gpui_pages::ApplicationExt;
#[cfg(not(target_os = "linux"))]
use gpui_pages::PageManager;
use rdm_core::Core;

gpui_kit::actions!(
    rdm,
    [Quit, CloseWindow, Hide, HideOthers, ShowAll, Minimize, Zoom]
);

gpui_pages::include_pages!();

use crate::{
    assets::Assets,
    state::{AppState, TasksModel},
    theme::ThemeManager,
};

fn setup_native_menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &CloseWindow, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    });
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.minimize_window());
        }
    });
    cx.on_action(|_: &Zoom, cx| {
        if let Some(window) = cx.active_window() {
            let _ = window.update(cx, |_, window, _| window.zoom_window());
        }
    });

    #[cfg(target_os = "macos")]
    {
        use gpui::{KeyBinding, Menu, MenuItem, SystemMenuType};

        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
        ]);

        cx.set_menus([
            Menu {
                name: "rDM".into(),
                items: vec![
                    MenuItem::os_submenu("Services", SystemMenuType::Services),
                    MenuItem::separator(),
                    MenuItem::action("Hide rDM", Hide),
                    MenuItem::action("Hide Others", HideOthers),
                    MenuItem::action("Show All", ShowAll),
                    MenuItem::separator(),
                    MenuItem::action("Quit rDM", Quit),
                ],
                disabled: false,
            },
            Menu {
                name: "Window".into(),
                items: vec![
                    MenuItem::action("Close Window", CloseWindow),
                    MenuItem::action("Minimize", Minimize),
                    MenuItem::action("Zoom", Zoom),
                ],
                disabled: false,
            },
        ]);
    }
}

#[cfg(not(target_os = "linux"))]
fn open_main_window(
    show: bool,
    #[cfg(windows)] desktop_events: Option<windows_desktop::DesktopEvents>,
    cx: &mut App,
) {
    let manager = match PageManager::new(PAGE_ROUTES, "/", cx) {
        Ok(manager) => cx.new(|_| manager),
        Err(error) => {
            eprintln!("No se pudieron inicializar las páginas de rDM: {error}");
            cx.quit();
            return;
        }
    };

    let bounds = Bounds::centered(None, size(px(1024.0), px(680.0)), cx);
    let mut window_options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        show,
        focus: show,
        titlebar: Some(TitlebarOptions {
            title: Some("rDM".into()),
            appears_transparent: true,
            traffic_light_position: cfg!(target_os = "macos").then_some(point(px(9.0), px(9.0))),
        }),
        ..Default::default()
    };
    app_icon::apply_window_icon(&mut window_options);

    let open_task = gpui_kit::open_window(window_options, cx, move |window, cx| {
        #[cfg(windows)]
        window.on_window_should_close(cx, |window, cx| {
            !(modals::SettingsModal::close_to_tray(cx)
                && windows_desktop::Desktop::available(cx)
                && windows_desktop::hide_window(window))
        });

        PageManager::attach(&manager, window, cx);
        manager
    });

    cx.spawn(async move |cx| match open_task.await {
        Ok((_window, _)) => {
            cx.update(|cx| {
                #[cfg(windows)]
                if let Some(events) = desktop_events {
                    events.listen(_window, cx);
                }
                if show {
                    cx.activate(true);
                }
            });
        }
        Err(error) => {
            eprintln!("No se pudo abrir la ventana de rDM: {error}");
            cx.update(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            });
        }
    })
    .detach();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(any(windows, target_os = "linux"))]
    let startup = std::env::args_os().any(|arg| arg == "--startup");
    #[cfg(windows)]
    let Some(_instance) = windows_desktop::Instance::acquire(startup)? else {
        return Ok(());
    };

    #[cfg(target_os = "linux")]
    let Some(mut _instance) = linux_desktop::Instance::acquire(startup)? else {
        return Ok(());
    };
    #[cfg(target_os = "linux")]
    let activation_listener = _instance.take_listener()?;

    let runtime = Arc::new(tokio::runtime::Runtime::new()?);
    let _guard = runtime.enter();

    let core = Arc::new(Core::new()?);
    core.start_scheduler(runtime.handle());
    let ui_config = core.config().ui_config();
    let language = lang::Lang::new(&ui_config.language)?;

    let core_server = Arc::clone(&core);
    runtime.spawn(async move {
        let _ = rdm_core::server::run_server(core_server).await;
    });
    runtime.spawn_blocking(rdm_core::updater::cleanup_stale_installers);

    let app = gpui_kit::application().with_assets(Assets::new());

    app.on_reopen(|cx| {
        if let Some(window) = cx.windows().into_iter().next() {
            cx.activate(true);
            let _ = window.update(cx, |_, window, _| window.activate_window());
        } else {
            #[cfg(not(target_os = "linux"))]
            open_main_window(
                true,
                #[cfg(windows)]
                None,
                cx,
            );
            #[cfg(target_os = "linux")]
            linux_desktop::open_window_with(cx, |_, _, _| {});
        }
    });

    app.use_pages().run_with(move |cx: &mut App| {
        cx.set_global(language);
        #[cfg(windows)]
        let desktop_events = windows_desktop::Desktop::install(cx)
            .inspect_err(|error| eprintln!("No se pudo crear la bandeja de rDM: {error}"))
            .ok();

        Assets::new().load_fonts(cx);
        gpui_kit::init(cx);
        app_icon::apply_platform_app_icon();
        setup_native_menus(cx);

        let mut theme_mgr = ThemeManager::new();
        if let Some(accent) = ui_config.accent_override() {
            theme_mgr.set_accent_hex(accent);
        }
        cx.set_global(theme_mgr);
        ThemeManager::apply_mode(&ui_config.theme, cx);

        let tasks_model = cx.new(|cx| TasksModel::new(Arc::clone(&core), Arc::clone(&runtime), cx));
        let notifications_model = cx.new(|cx| {
            notifications::NotificationsModel::new(
                core.config().config().state_dir.clone(),
                Arc::clone(&runtime),
                cx,
            )
        });
        cx.set_global(AppState::new(core, tasks_model, notifications_model));

        #[cfg(windows)]
        modals::SettingsModal::initialize_desktop_preferences(ui_config.close_to_tray, cx);

        #[cfg(target_os = "linux")]
        {
            modals::SettingsModal::initialize_desktop_preferences(ui_config.close_to_tray, cx);
            if let Err(error) =
                linux_desktop::install(activation_listener, runtime.handle(), startup, cx)
            {
                eprintln!("No se pudo iniciar la integración Linux: {error}");
                cx.quit();
            }
        }

        #[cfg(not(target_os = "linux"))]
        {
            #[cfg(windows)]
            let show = !(startup && windows_desktop::Desktop::available(cx));
            #[cfg(not(windows))]
            let show = true;
            open_main_window(
                show,
                #[cfg(windows)]
                desktop_events,
                cx,
            );
        }
    });

    Ok(())
}
