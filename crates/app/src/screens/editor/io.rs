//! File import and export for the Editor across desktop and WebAssembly (GitHub Pages).

use std::sync::{Arc, Mutex};

pub type UploadedFile = Arc<Mutex<Option<(String, Vec<u8>)>>>;

/// Exports `.zip` bytes: saves to `~/Downloads` (or current folder) on desktop, or triggers a
/// browser download on the web.
pub fn export_zip(filename: &str, bytes: &[u8], custom_path: Option<&str>) -> Result<String, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let target = match custom_path.map(str::trim).filter(|s| !s.is_empty()) {
            Some(p) => {
                let path = std::path::PathBuf::from(p);
                if path.is_dir() { path.join(filename) } else { path }
            }
            None => {
                let downloads = crate::game_files::home().join("Downloads");
                if downloads.is_dir() {
                    downloads.join(filename)
                } else {
                    std::path::PathBuf::from(filename)
                }
            }
        };
        if let Some(parent) = target.parent() && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        Ok(target.display().to_string())
    }

    #[cfg(target_arch = "wasm32")]
    {
        let _ = custom_path;
        web_download(filename, "application/zip", bytes)?;
        Ok(filename.to_owned())
    }
}

#[cfg(target_arch = "wasm32")]
pub fn web_download(filename: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
    use wasm_bindgen::JsCast;

    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::new();
    parts.push(&array);
    let bag = web_sys::BlobPropertyBag::new();
    bag.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &bag)
        .map_err(|e| format!("{e:?}"))?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(|e| format!("{e:?}"))?;
    let a: web_sys::HtmlAnchorElement = document
        .create_element("a")
        .map_err(|e| format!("{e:?}"))?
        .unchecked_into();
    a.set_href(&url);
    a.set_download(filename);
    a.click();
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(())
}

/// Opens the browser's file picker on `wasm32` and stores the chosen file's name and bytes in `slot`.
#[cfg(target_arch = "wasm32")]
pub fn open_web_file_picker(accept: &str, slot: UploadedFile) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;

    let Some(window) = web_sys::window() else { return };
    let Some(document) = window.document() else { return };
    let Ok(el) = document.create_element("input") else { return };
    let input: web_sys::HtmlInputElement = el.unchecked_into();
    input.set_type("file");
    input.set_accept(accept);

    let input_clone = input.clone();
    let onchange = Closure::once_into_js(move |_: web_sys::Event| {
        let Some(files) = input_clone.files() else { return };
        let Some(file) = files.get(0) else { return };
        let name = file.name();
        let Ok(reader) = web_sys::FileReader::new() else { return };
        let reader_clone = reader.clone();
        let slot_clone = slot.clone();
        let onload = Closure::once_into_js(move |_: web_sys::Event| {
            if let Ok(result) = reader_clone.result() {
                let bytes = js_sys::Uint8Array::new(&result).to_vec();
                if let Ok(mut guard) = slot_clone.lock() {
                    *guard = Some((name, bytes));
                }
            }
        });
        reader.set_onload(Some(onload.unchecked_ref()));
        let _ = reader.read_as_array_buffer(&file);
    });
    input.set_onchange(Some(onchange.unchecked_ref()));
    input.click();
}

/// Reads any file dropped onto the window this frame (`egui::DroppedFile`).
pub fn take_dropped_file(ctx: &eframe::egui::Context) -> Option<(String, Vec<u8>)> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            let name = file
                .path()
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| file.path().to_string_lossy().into_owned());
            if let Ok(bytes) = file.bytes() {
                return Some((name, bytes));
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = ctx;
    None
}

/// Checks if the current browser URL requests opening the Editor directly (`?editor` or `#editor`).
pub fn url_requests_editor() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(window) = web_sys::window() {
            let loc = window.location();
            let search = loc.search().unwrap_or_default().to_lowercase();
            let hash = loc.hash().unwrap_or_default().to_lowercase();
            return search.contains("editor") || hash.contains("editor");
        }
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::args().any(|a| a == "--editor" || a == "editor")
    }
}
