//! Application entry point (desktop & web).

// a release build on Windows opens no console window next to the game
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    use neofoot_i18n::{DEFAULT_LOCALE, Translator};
    use neofoot::game_files::GameFiles;
    use neofoot::patches::Library;
    use neofoot::{App, theme};
    use eframe::egui;

    // development: BF_WINDOW=1920x1017 opens the window with that size
    let size = std::env::var("BF_WINDOW").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1360.0, 860.0]);
    let translator = Translator::new(DEFAULT_LOCALE);
    let title = translator.text("app-title", None);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(&title)
        .with_inner_size(size)
        .with_min_inner_size(neofoot::DESIGN);
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/opening/logo.png")) {
        let rgba = img.into_rgba8();
        let (width, height) = rgba.dimensions();
        viewport = viewport.with_icon(egui::IconData { rgba: rgba.into_raw(), width, height });
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let mut options = options;
    // development: BF_FPS measures without the screen's refresh as the ceiling
    if std::env::var_os("BF_FPS").is_some() {
        options.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
    }
    eframe::run_native(
        &title,
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            if let Some(zoom) = std::env::var("BF_ZOOM").ok().and_then(|z| z.parse::<f32>().ok()) {
                cc.egui_ctx.set_zoom_factor(zoom);
            }
            // the GitHub releases: a newer one is installed for the next start
            neofoot::updater::start(&cc.egui_ctx);
            // the toasts: the app's announcements and the project's notice feed
            neofoot::notices::start(&cc.egui_ctx);
            Ok(Box::new(App::new(translator, GameFiles::locate().with_patches(Library::open().watched()))))
        }),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use neofoot_i18n::{DEFAULT_LOCALE, Translator};
    use neofoot::game_files::GameFiles;
    use neofoot::patches::Library;
    use neofoot::{App, theme};
    use wasm_bindgen::JsCast;

    eframe::WebLogger::init(log::LevelFilter::Debug).ok();

    let web_options = eframe::WebOptions::default();

    wasm_bindgen_futures::spawn_local(async {
        // the careers are read from IndexedDB before the first screen lists them
        neofoot::web_saves::preload().await;
        let document = web_sys::window()
            .expect("no global window exists")
            .document()
            .expect("should have a document on window");

        let canvas = document
            .get_element_by_id("the_canvas_id")
            .expect("should have canvas with id the_canvas_id")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("the_canvas_id was not a HtmlCanvasElement");

        let runner = eframe::WebRunner::new();
        // a panic stops the app (eframe's hook, kept): the page says so, with the message
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            previous(info);
            show_crash(&info.to_string());
        }));
        let start_result = runner
            .start(
                canvas,
                web_options,
                Box::new(|cc| {
                    egui_extras::install_image_loaders(&cc.egui_ctx);
                    theme::apply(&cc.egui_ctx);
                    neofoot::notices::start(&cc.egui_ctx);
                    let translator = Translator::new(DEFAULT_LOCALE);
                    Ok(Box::new(App::new(translator, GameFiles::empty().with_patches(Library::open().watched()))))
                }),
            )
            .await;

        if let Err(e) = start_result {
            log::error!("Failed to start eframe: {e:?}");
        }
    });
}

/// The page's crash banner (`index.html`) with the panic's message, over the stopped canvas.
#[cfg(target_arch = "wasm32")]
fn show_crash(message: &str) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else { return };
    if let Some(text) = document.get_element_by_id("crash_message") {
        text.set_text_content(Some(&format!("NeoFoot {}\n{message}", env!("CARGO_PKG_VERSION"))));
    }
    if let Some(banner) = document.get_element_by_id("crash_banner") {
        let _ = banner.set_attribute("style", "display: flex");
    }
}
