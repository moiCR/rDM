#[cfg(any(target_os = "macos", target_os = "linux", target_os = "freebsd"))]
const APP_ICON_PNG: &[u8] = include_bytes!("../../../icon.png");

const APP_ID: &str = "com.moicr.rdm";

pub fn apply_platform_app_icon() {
    #[cfg(target_os = "macos")]
    {
        use objc2::{AnyThread, MainThreadMarker};
        use objc2_app_kit::{NSApplication, NSImage};
        use objc2_foundation::NSData;

        if let Some(mtm) = MainThreadMarker::new() {
            let data = NSData::with_bytes(APP_ICON_PNG);
            if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
                let app = NSApplication::sharedApplication(mtm);
                unsafe {
                    app.setApplicationIconImage(Some(&icon));
                }
            }
        }
    }
}

pub fn apply_window_icon(options: &mut gpui_kit::WindowOptions) {
    options.app_id = Some(APP_ID.to_string());

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        if let Ok(image) =
            image::load_from_memory_with_format(APP_ICON_PNG, image::ImageFormat::Png)
        {
            options.icon = Some(std::sync::Arc::new(image.to_rgba8()));
        }
    }
}
