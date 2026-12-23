#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use tauri::{Emitter, Manager, RunEvent, State};
use whip_docs::service::Service;
use whip_docs::wire::{Refusal, Reply, Request};

/// The one thing the interface can ask of the backend.
#[tauri::command(async)]
fn request(service: State<'_, Service>, request: Request) -> Result<Reply, Refusal> {
    service.handle(request)
}

/// Has a screen reader say something. Only WebKitGTK needs this: it does not pass on what
/// changes in a page's live regions, as the web views of other systems do.
#[tauri::command]
fn say(window: tauri::WebviewWindow, text: String) {
    #[cfg(target_os = "linux")]
    {
        use gtk::glib::subclass::SignalId;
        use gtk::prelude::*;
        let speaking = window.clone();
        // Fails only when the window is closing.
        let _ = window.run_on_main_thread(move || {
            let Some(voice) = speaking.gtk_window().ok().and_then(|w| w.accessible()) else {
                return;
            };
            // Systems from before 2023 do not know it.
            if SignalId::lookup("announcement", voice.type_()).is_some() {
                voice.emit_by_name::<()>("announcement", &[&text]);
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    drop((window, text));
}

fn main() {
    let built = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let window = app.handle().clone();
            app.manage(Service::new(Arc::new(move |event| {
                // Fails only when the window is closing, and then nobody is listening.
                let _ = window.emit("happened", event);
            })));
            let program = app.handle().clone();
            whip_docs::process::on_quit(move || program.exit(0));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![request, say])
        .build(tauri::generate_context!());
    match built {
        Ok(app) => app.run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Service>().close();
            }
        }),
        Err(error) => {
            eprintln!("Whip Docs could not start: {error}");
            std::process::exit(1);
        }
    }
}
