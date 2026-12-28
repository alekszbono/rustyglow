#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod glass;
mod hardware;
mod look;
mod page;
mod player;
mod signin;
mod text;
mod view;
mod winlight;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

pub const NAME: &str = "rustyglow";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let state_path = glow_core::sys::config_dir().unwrap_or_default().join("state.json");
    if args.iter().any(|a| a == "--restore") {
        return hardware::restore(&state_path);
    }
    if args.iter().any(|a| a == "--play") {
        return player::run(&state_path);
    }
    // rustyfiles runs this just before it removes the add-on
    if args.iter().any(|a| a == "--uninstall") {
        signin::set(false);
        player::stop_other();
        let installed = glow_core::sys::helper_dir().is_some_and(|d| d.exists());
        let ok = !installed || hardware::elevated("uninstall") == hardware::Outcome::Done;
        if ok && let Some(dir) = glow_core::sys::config_dir() {
            // named one by one; the folder goes only if nothing else is in it
            let _ = std::fs::remove_file(dir.join("state.json"));
            let _ = std::fs::remove_file(dir.join("ram-request.json"));
            let _ = std::fs::remove_dir(dir);
        }
        std::process::exit(i32::from(!ok));
    }
    if signin::show_running() {
        return;
    }
    player::stop_other();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let lang = value("--lang").filter(|l| l != "system");
    let theme = value("--theme");

    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let base = TitleBar::window_options();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1000.), px(740.)), cx))),
            window_min_size: Some(size(px(780.), px(560.))),
            titlebar: base.titlebar.map(|t| TitlebarOptions { title: Some(NAME.into()), ..t }),
            ..base
        };
        let opening = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| app::App::new(state_path, lang, theme, window, cx))
        });
        cx.spawn(async move |cx| {
            opening.await.expect("open the window");
            cx.update(|cx| cx.activate(true));
        })
        .detach();
    });
}
