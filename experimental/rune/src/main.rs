#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod commands;
mod icons;
mod recovery;
mod session;
mod state;
mod theme;
mod workspace;

use rune::AppSpec;
use state::State;

fn spec() -> AppSpec<State> {
    AppSpec {
        min_size: Some((760.0, 560.0)),
        scenes: &[
            ("editor", |s| s.create(0)),
            ("formats", |s| s.all = true),
            ("light", |s| s.session.light = true),
            ("editor-light", |s| {
                s.session.light = true;
                s.create(0);
            }),
            ("palette", |s| s.palette = true),
        ],
        setup: Some(State::setup),
        poll: Some(State::poll),
        ..AppSpec::new("Webryft", (1320.0, 850.0), State::init, workspace::view)
    }
}

fn main() {
    if let Err(error) =
        rune::set_app_icon(include_bytes!("../../../assets/icons/webryft/brand.svg").as_slice())
    {
        eprintln!("Webryft application icon: {error}");
    }
    rune::App::new(spec())
        .app_id("org.webryft.desktop")
        .on_key_capture(State::key)
        .on_close_request(State::close_window)
        .on_quit(State::flush_recovery)
        .run();
}

#[cfg(test)]
mod tests;
