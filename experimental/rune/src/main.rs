#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod authoring;
mod capture;
mod commands;
mod discord;
mod formatting;
mod icons;
mod insertion;
mod performance;
mod preview;
mod recovery;
mod session;
mod state;
mod synchronization;
mod theme;
mod workspace;

use rune::AppSpec;
use state::State;
#[cfg(feature = "instrumentation")]
#[global_allocator]
static ALLOCATOR: procwatch::alloc::Counting = procwatch::alloc::Counting::system();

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
            ("settings", |s| s.settings = true),
            ("settings-light", |s| {
                s.settings = true;
                s.session.light = true;
            }),
            ("table", |s| {
                s.create(0);
                s.begin_insert(insertion::Kind::Table, None, &mut rune::Tx::default());
            }),
            ("table-light", |s| {
                s.create(0);
                s.session.light = true;
                s.begin_insert(insertion::Kind::Table, None, &mut rune::Tx::default());
            }),
        ],
        setup: Some(State::setup),
        poll: Some(State::poll),
        ..AppSpec::new("Webryft", (1320.0, 850.0), State::init, workspace::view)
    }
}

fn main() {
    #[cfg(windows)]
    if std::env::args().any(|a| a == "--discord-smoke") {
        if let Err(error) = discord::smoke() {
            eprintln!("Discord smoke check: {error}");
            std::process::exit(1);
        }
        return;
    }
    if let Err(error) =
        rune::set_app_icon(include_bytes!("../../../assets/icons/webryft/app.png").as_slice())
    {
        eprintln!("Webryft application icon: {error}");
    }
    let mut app = rune::App::new(spec()).titlebar(rune::Titlebar::new(44.0));
    if performance::enabled()
        && std::env::var("WEBRYFT_PROFILE_FRAME_LATENCY").as_deref() == Ok("1")
    {
        app = app.frame_latency(1);
    }
    if performance::enabled() {
        app = app
            .on_frame_encoded(performance::encoded)
            .on_frame_presented(performance::presented)
            .on_frame_drawn(|rt| {
                if let Some(p) = &rt.state.performance {
                    let ready = rt.state.preview.mode == preview::Mode::Code
                        || (rt.state.preview.ready()
                            && rt.state.preview_index().is_some_and(|i| {
                                rt.state
                                    .preview
                                    .model
                                    .as_ref()
                                    .is_some_and(|m| m.source == rt.state.docs[i].edit.text)
                            }));
                    let document = if rt.state.home {
                        None
                    } else {
                        rt.state.docs.get(rt.state.active).map(|d| d.id)
                    };
                    p.drawn(rt.state.preview.mode, ready, document);
                }
            });
    }
    let handle = app.handle();
    app.app_id("org.webryft.desktop")
        .on_window(move |window| {
            // The child is synchronously closed by on_window_released while this
            // parent is still valid. Only an opaque integer enters the Send queue.
            if let Ok(parent) = window.with_raw_handle(|h| match h.as_raw() {
                rune::raw_window_handle::RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
                _ => None,
            }) && let Some(parent) = parent
            {
                handle.update(move |s, _| s.attach_preview(parent));
            }
        })
        .on_window_released(|_| websmith_renderer::close_all())
        .on_key_capture(State::key)
        .on_close_request(State::close_window)
        .on_quit(State::shutdown)
        .run();
}

#[cfg(test)]
mod tests;
