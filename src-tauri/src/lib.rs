//! sin-e-phile — Windows desktop media engine.
//!
//! See `SPEC.md`. This crate is the Rust core; `src/` is the React frontend and
//! the two meet at a **generated** IPC boundary (subtask 1.7).

pub mod commands;
pub mod logging;
pub mod persistence;
pub mod shell;
pub mod state;
pub mod tiers;

use state::AppState;
use std::sync::OnceLock;
use std::time::Instant;

/// Process start, for an honest cold-start measurement.
///
/// Phase 1's exit criterion is "launches to INTERACTIVE in < 2 s". Timing until
/// the window handle exists would measure window creation, which is a different
/// and flattering number. This is set as early as `run()` begins and read when
/// the frontend reports it has painted.
pub static PROCESS_START: OnceLock<Instant> = OnceLock::new();
use tauri::Manager;
use tauri_specta::{collect_commands, Builder};

/// The IPC surface, in one place.
///
/// SPEC.md Phase 1 requires IPC types to be **generated, not hand-written**, with
/// the exit criterion that "changing a Rust command signature breaks the
/// TypeScript build". That property comes from this list: `tauri-specta` derives
/// the TypeScript from these exact signatures, so a changed argument or return
/// type regenerates `src/lib/ipc.ts`, and any call site that no longer matches
/// fails `tsc`.
///
/// Hand-written bindings would drift silently, and the drift would only show up
/// as a runtime error in front of a user.
fn ipc_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::reading::reading_on_home,
            commands::reading::reading_home,
            commands::reading::browse_works,
            commands::reading::search_works,
            commands::reading::work,
            commands::reading::made_from,
            commands::reading::like_it,
            commands::offers::from_sources,
            commands::offers::take_part,
            commands::offers::book_around,
            commands::reading::mark_read,
            commands::reading::choose_work,
            commands::reading::open_book,
            commands::reading::book_sizes,
            commands::reading::book_part,
            commands::reading::book_panels,
            commands::reading::keep_book_place,
            commands::reading::put_book_down,
            commands::reading::reader_look,
            commands::reading::set_reader_look,
            commands::reading::reader_type,
            commands::reading::set_reader_type,
            commands::live::live_sources,
            commands::live::live_add,
            commands::live::live_rename,
            commands::live::live_set_guide,
            commands::live::live_sign_in_again,
            commands::live::live_remove,
            commands::live::live_refresh,
            commands::live::live_pick_file,
            commands::live::live_page,
            commands::live::live_counts,
            commands::live::live_guide,
            commands::live::live_channel,
            commands::live::live_beside,
            commands::live::live_place,
            commands::live::live_number,
            commands::live::live_favourite,
            commands::live::live_order_favourites,
            commands::live::live_logo,
            commands::live::live_open,
            commands::live::live_seek,
            commands::live::live_pause,
            commands::live::live_quality,
            commands::live::live_check_one,
            commands::live::live_check,
            commands::live::live_check_stop,
            commands::live::live_watched,
            commands::live::live_record,
            commands::live::live_recordings,
            commands::live::live_stop_recording,
            commands::live::live_remove_recording,
            commands::live::live_tonight,
            commands::system::get_hardware_profile,
            commands::browse::browse,
            commands::browse::browse_facets,
            commands::browse::browse_makers,
            commands::title::person_works,
            commands::title::more_like_this,
            commands::title::title_files,
            commands::system::open_sign_up,
            commands::system::set_tier_override,
            commands::system::has_capability,
            commands::system::get_data_dir,
            commands::system::log_ui_error,
            commands::system::debug_trigger_panic,
            commands::system::frontend_ready,
            commands::system::library_open,
            commands::system::home_ready,
            commands::search::search_warm,
            commands::search::search,
            commands::assets::optional_assets,
            commands::assets::download_optional_assets,
            commands::sources::sources_overview,
            commands::sources::sources_set_enabled,
            commands::sources::sources_reorder,
            commands::sources::addon_preview,
            commands::sources::addon_install,
            commands::sources::addon_remove,
            commands::sources::addon_configure,
            commands::sources::addon_logo,
            commands::sources::title_elsewhere,
            commands::sources::open_elsewhere,
            commands::reset::reset_settings,
            commands::system::system_tools,
            commands::title::cast_photos,
            commands::title::title_extras,
            commands::title::title_show,
            commands::sources::catalogue_open,
            commands::sources::links_list,
            commands::sources::links_import,
            commands::sources::links_add,
            commands::sources::links_remove,
            commands::sources::search_backfill,
            commands::torrent::torrent_settings,
            commands::torrent::connection_health,
            commands::torrent::set_torrent_settings,
            commands::torrent::torrents,
            commands::torrent::torrent_pause,
            commands::torrent::torrent_resume,
            commands::torrent::torrent_remove,
            commands::player::player_open,
            commands::player::player_sound_retry,
            commands::cast::cast_devices,
            commands::cast::cast_start,
            commands::cast::cast_stop,
            commands::together::together_open,
            commands::together::together_join,
            commands::together::together_say,
            commands::together::together_leave,
            commands::together::together_settings,
            commands::together::set_together_relay,
            commands::player::player_cursor,
            commands::player::player_layout,
            commands::player::player_action,
            commands::player::player_pause_still,
            commands::player::player_resume_video,
            commands::player::player_close,
            commands::player::player_state,
            commands::player::dev_autoplay,
            commands::player::dev_log,
            commands::player::dev_probe_script,
            commands::player::dev_player_prop,
            commands::playback::item_detail,
            commands::playback::prepare_play,
            commands::playback::prepare_next,
            commands::playback::play_candidate,
            commands::playback::save_position,
            commands::ratings::rate_title,
            commands::ratings::title_rating,
            commands::ratings::rate_season,
            commands::ratings::show_ratings,
            commands::ratings::rated_count,
            commands::ratings::to_rate,
            commands::ratings::skip_rating,
            commands::ratings::remove_from_continue,
            commands::ratings::in_continue_watching,
            commands::torrent::stream_cache,
            commands::torrent::set_stream_cache,
            commands::subtitles::subtitle_settings,
            commands::subtitles::set_subtitle_settings,
            commands::subtitles::set_opensubtitles_key,
            commands::subtitles::clear_opensubtitles_key,
            commands::subtitles::subtitle_nudge,
            commands::subtitles::subtitle_offers,
            commands::subtitles::subtitle_choose,
            commands::subtitles::subtitle_load,
            commands::subtitles::subtitle_realign,
            commands::subtitles::subtitle_next,
            commands::player::night_mode,
            commands::player::set_night_mode,
            commands::series::series_detail,
            commands::series::season_episodes,
            commands::series::set_watched,
            commands::series::title_watched,
            commands::series::episode_neighbours,
            commands::overlay::pause_details,
            commands::overlay::filmography,
            commands::player::player_chapters,
            commands::binge::player_parts,
            commands::binge::note_skip,
            commands::binge::choose_skip,
            commands::binge::skip_choices,
            commands::player::player_stats,
            commands::thumbs::scrub_thumbs,
            commands::thumbs::scrub_sheet,
            commands::library::library_folders,
            commands::library::add_library_folder,
            commands::library::remove_library_folder,
            commands::library::rescan_library_folder,
            commands::library::set_folder_of_books,
            commands::library::library_review_count,
            commands::library_health::library_health,
            commands::library_health::library_check_files,
            commands::library_health::library_remove_copy,
            commands::system::system_power,
            commands::closing::quit_choice,
            commands::closing::set_on_close,
            commands::closing::on_close,
            commands::voice::voice_get_whisper,
            commands::library::pick_library_folder,
            commands::library::library_review,
            commands::library::resolve_review,
            commands::library::not_a_title,
            commands::downloads::downloads,
            commands::downloads::download_pause,
            commands::downloads::download_resume,
            commands::downloads::download_cancel,
            commands::downloads::downloads_folder,
            commands::downloads::download_advice,
            commands::downloads::download_title,
            commands::downloads::download_priority,
            commands::downloads::download_limit,
            commands::downloads::download_tonight,
            commands::downloads::downloads_settings,
            commands::downloads::set_downloads_settings,
            commands::downloads::set_qbittorrent,
            commands::downloads::qbittorrent_check,
            commands::downloads::downloads_storage,
            commands::downloads::download_clear,
            commands::downloads::download_show,
            commands::profiles::profiles,
            commands::profiles::create_profile,
            commands::profiles::update_profile,
            commands::profiles::delete_profile,
            commands::profiles::switch_profile,
            commands::profiles::set_profile_pin,
            commands::imports::pick_import_file,
            commands::imports::import_history,
            commands::imports::export_history,
            commands::imports::import_jellyfin,
            commands::imports::show_export,
            commands::taste::taste_input,
            commands::taste::set_taste_input,
            commands::taste::taste_preview,
            commands::taste::taste_round,
            commands::catalogue::catalogue_status,
            commands::catalogue::refresh_catalogue,
            commands::catalogue::find_episodes,
            commands::catalogue::staying_current,
            commands::catalogue::tmdb_status,
            commands::catalogue::set_tmdb_key,
            commands::catalogue::clear_tmdb_key,
            commands::taste::taste_profile,
            commands::taste::correct_taste,
            commands::home::home,
            commands::home::home_arrangement,
            commands::home::playable_ids,
            commands::home::set_home_arrangement,
            commands::home::watchlist,
            commands::home::library_titles,
            commands::home::catalogue_rails,
            commands::home::continue_watching,
            commands::artwork::artwork_settings,
            commands::artwork::set_show_posters,
            commands::artwork::set_show_previews,
            commands::artwork::preview_frame,
            commands::artwork::poster,
            commands::artwork::backdrop,
            commands::artwork::pick_picture,
            commands::artwork::picture_preview,
            commands::artwork::set_profile_picture,
            commands::artwork::profile_picture,
            commands::artwork::clear_profile_picture,
            commands::home::title_watchlisted,
            commands::home::set_watchlisted,
            commands::lists::lists,
            commands::lists::create_list,
            commands::lists::rename_list,
            commands::lists::delete_list,
            commands::lists::list_entries,
            commands::lists::add_to_list,
            commands::lists::remove_from_list,
            commands::lists::move_in_list,
            commands::lists::set_list_entry,
            commands::lists::set_title_tags,
            commands::lists::all_tags,
            commands::lists::title_lists,
            commands::lists::list_views,
            commands::lists::set_tonight_ends,
            commands::lists::list_check,
            commands::lists::set_list_check,
            commands::sync::trakt_status,
            commands::sync::set_trakt_client_id,
            commands::sync::trakt_sign_in,
            commands::sync::trakt_poll,
            commands::sync::trakt_sync_now,
            commands::sync::trakt_sign_out,
            commands::sync::trakt_use_other,
            commands::sync::trakt_keep,
            commands::sync::trakt_scrobble,
            commands::anilist::anilist_status,
            commands::anilist::open_anilist_sign_in,
            commands::anilist::anilist_sign_in,
            commands::anilist::anilist_sync_now,
            commands::anilist::anilist_sign_out,
            commands::anilist::anilist_settle,
            commands::stats::watch_stats,
            commands::stats::save_share_card,
            commands::profiles::private_session,
            commands::profiles::set_private_session,
            commands::profiles::hide_from_history,
            commands::series::follow_show,
            commands::season::download_season,
            commands::season::season_fetch,
            commands::season::keep_next,
            commands::season::random_episode,
            commands::series::show_followed,
            commands::series::upcoming,
            commands::backup::backups,
            commands::backup::back_up_now,
            commands::backup::restore_backup,
            commands::playback::end_viewing,
            commands::playback::record_signal,
            commands::home::onboarding_done,
            commands::home::finish_onboarding,
            commands::home::dismiss,
            commands::home::undismiss,
            commands::home::discovery_budget,
            commands::home::set_discovery_budget,
            commands::home::surprise_me,
            commands::shell::launch_request,
            commands::shell::shell_status,
            commands::shell::set_shell,
            commands::shell::open_default_apps,
            commands::shell::open_link,
            commands::desktop::now_playing,
            commands::desktop::start_in_tv,
            commands::player::player_screenshot,
            commands::player::audio_settings,
            commands::player::set_audio_settings,
            commands::downloads::download_seeding,
            commands::made::subtitles_made_status,
            commands::made::subtitles_get_model,
            commands::made::subtitles_remove_model,
            commands::made::subtitles_make,
            commands::made::subtitles_make_stop,
            commands::voice::voice_status,
            commands::voice::voice_listen,
            commands::voice::voice_cancel,
            commands::faces::faces_status,
            commands::faces::faces_get,
            commands::faces::faces_remove,
            commands::faces::faces_watch,
            commands::faces::faces_on_screen,
        ])
        // `AssetProgress` travels as an EVENT payload, so no command signature mentions it
        // and specta would not export it. Registered explicitly rather than hand-written in
        // TypeScript: a hand-written payload type is exactly the silent drift the generated
        // boundary exists to prevent.
        .typ::<commands::assets::AssetProgress>()
        .typ::<commands::torrent::TorrentProgress>()
        .typ::<commands::player::PlayerStateView>()
        .typ::<commands::cast::OverView>()
        .typ::<commands::together::RoomView>()
        .typ::<commands::library::LibraryScanEvent>()
        .typ::<commands::library_health::HealthProgress>()
        .typ::<commands::voice::VoiceModelProgress>()
        .typ::<commands::made::SubtitleModelProgress>()
        .typ::<commands::made::SubtitlesMade>()
        .typ::<commands::faces::FacesModelProgress>()
        .typ::<commands::live::LiveStateView>()
        .typ::<commands::offers::BookComing>()
        .typ::<commands::live::LiveCheckView>()
        .typ::<commands::closing::StillRunning>()
}

/// What is answered before the library is open: the window's first showing, its closing, and what went wrong.
const AT_ONCE: [&str; 4] = [
    "frontend_ready",
    "start_in_tv",
    "system_power",
    "log_ui_error",
];

pub fn run() {
    let _ = PROCESS_START.set(Instant::now());

    // Held for the process lifetime: dropping it stops the background log writer
    // and the final lines would be lost.
    let _log_guard = logging::init();

    let builder = ipc_builder();

    // Regenerate the TypeScript bindings on every debug run, so they cannot be
    // stale relative to the Rust. Release builds never write into the source tree.
    #[cfg(debug_assertions)]
    builder
        .export(
            specta_typescript::Typescript::default()
                .header("// GENERATED by tauri-specta. Do not edit.\n// Regenerated on every debug run of the Rust backend (see lib.rs).\n"),
            // Anchored to this crate, not the working directory: run from anywhere else,
            // a relative path wrote a stray copy and left the real bindings stale.
            concat!(env!("CARGO_MANIFEST_DIR"), "/../src/lib/ipc.ts"),
        )
        .expect("failed to export TypeScript bindings");
    // Bindings only, and no window: regenerating `ipc.ts` need not open the app on the
    // desktop or touch any data (`SINEPHILE_BINDINGS_ONLY=1 target/debug/sin-e-phile.exe`).
    #[cfg(debug_assertions)]
    if std::env::var_os("SINEPHILE_BINDINGS_ONLY").is_some() {
        return;
    }

    // The uninstaller's `--unregister-shell` takes back every registration and ends here, with no window
    // (ADR-0060); any other request is kept for the window.
    if commands::shell::first_launch() {
        return;
    }
    // The installer's AppUserModelID, before any window: Windows' notifications and the jump list (Phase 21).
    if let Err(error) = sinephile_desktop::win::set_app_id(sinephile_desktop::toast::APP_ID) {
        tracing::warn!(%error, "no app id; notifications may not show");
    }

    // Everything asked before the library is open is kept until it is (`sinephile_desktop::held`), but what is `AT_ONCE`.
    let answer = std::sync::Arc::new(builder.invoke_handler());
    let held = std::sync::Arc::new(sinephile_desktop::held::Held::default());
    let (answer_now, asked) = (answer.clone(), held.clone());
    // Answered on the window's own thread, where they would have been.
    let let_go = move |app: &tauri::AppHandle| {
        let _ = app.run_on_main_thread(move || {
            for question in held.let_go() {
                answer(question);
            }
        });
    };

    tauri::Builder::default()
        // First, as the plugin requires: a second launch hands its arguments over and exits.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            commands::shell::forwarded(app, argv);
        }))
        .plugin(tauri_plugin_window_state::Builder::default().build())
        // Pages and covers of books (Phase 26), answered here and by nobody else: `http://page.localhost/…`.
        .register_asynchronous_uri_scheme_protocol("page", |ctx, request, answer| {
            commands::reading::serve(ctx.app_handle(), &request, answer);
        })
        .invoke_handler(move |question| {
            let at_once = AT_ONCE.contains(&question.message.command());
            match asked.pass(question, at_once) {
                Some(question) => answer_now(question),
                None => true,
            }
        })
        // Appendix F, I50: closing the window while downloads run asks first, or keeps downloading in the tray.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    commands::closing::request_quit(window.app_handle().clone());
                }
            }
        })
        .setup(move |app| {
            builder.mount_events(app);
            app.manage(AppState::new());
            // Phase 21: media keys, the taskbar button, the display request (on the main thread, which owns COM).
            commands::desktop::setup(app.handle());
            tauri::async_runtime::spawn(commands::torrent::progress_loop(app.handle().clone()));
            tauri::async_runtime::spawn(commands::player::state_loop(app.handle().clone()));
            tauri::async_runtime::spawn(commands::library::library_loop(app.handle().clone()));
            commands::binge::start(app.handle().clone());
            tauri::async_runtime::spawn(commands::downloads::downloads_loop(app.handle().clone()));
            tauri::async_runtime::spawn(commands::season::top_up_loop(app.handle().clone()));
            tauri::async_runtime::spawn(commands::reading::upkeep(app.handle().clone()));
            tauri::async_runtime::spawn(commands::live::recordings_loop(app.handle().clone()));
            tauri::async_runtime::spawn(commands::live::keep_current(app.handle().clone()));
            tauri::async_runtime::spawn(commands::home::warm_models(app.handle().clone()));
            tauri::async_runtime::spawn(commands::browse::warm(app.handle().clone()));
            tauri::async_runtime::spawn(commands::search::model_upkeep(app.handle().clone()));
            tauri::async_runtime::spawn(commands::search::warm_after_launch(app.handle().clone()));
            // Appendix F, I19: which codecs the GPU decodes, asked off the launch path (130 to 440 ms for the driver).
            crate::tiers::probe_decoders_after(std::time::Duration::from_secs(5));

            // THE DATABASE OPENS OFF THE STARTUP PATH, and the catalogue refreshes
            // itself behind it (D37, ADR-0030). Both on a background task, because
            // SPEC.md 2.3 budgets cold start and neither of these is worth a
            // millisecond of it: the window is what the user is waiting for.
            //
            // The refresh is automatic and silent by the author's decision. A prompt
            // would put a question about a dataset in front of someone who opened the
            // app to watch something. When IMDb has not republished — which is most
            // launches — the whole thing costs one HEAD request.
            let db_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let dir = match sinephile_persistence::paths::data_dir(
                    sinephile_persistence::DataLocation::Development,
                ) {
                    Ok(dir) => dir,
                    Err(error) => {
                        tracing::error!(%error, "no data directory; the catalogue is unavailable");
                        db_handle
                            .state::<AppState>()
                            .set_unopened(error.to_string());
                        let_go(&db_handle);
                        return;
                    }
                };

                let db = match sinephile_persistence::Db::open_in(&dir).await {
                    Ok(db) => std::sync::Arc::new(db),
                    Err(error) => {
                        // The app keeps running. Search will report that the catalogue
                        // is unavailable, which is a far better outcome than refusing
                        // to start over a locked file.
                        tracing::error!(%error, "could not open the database");
                        db_handle
                            .state::<AppState>()
                            .set_unopened(error.to_string());
                        let_go(&db_handle);
                        return;
                    }
                };
                db_handle.state::<AppState>().set_data_dir(dir.clone());
                db_handle
                    .state::<AppState>()
                    .set_db(std::sync::Arc::clone(&db));
                tracing::info!("database open");
                let_go(&db_handle);

                // The search engine, built the way the eval harness builds it: hybrid
                // when the model and index are present, keyword-only otherwise. The
                // keyword-only path is not a fallback for convenience — it is the Tier 0
                // floor (SPEC.md §8, ADR-0014), and it is the same code path.
                db_handle
                    .state::<AppState>()
                    .set_engine(crate::commands::assets::engine_for(&dir));

                // The catalogue keeps itself current from here on: checked now and every
                // hour, an interrupted refresh finished first (Phase 16).
                tauri::async_runtime::spawn(crate::commands::catalogue::keep_current(
                    db_handle.clone(),
                ));
                // Phase 21: the taskbar button's jump list from Continue watching.
                tauri::async_runtime::spawn(crate::commands::desktop::refresh_jump_list(
                    db_handle.clone(),
                ));
                // Phase 21: the Explorer extension's thumbnail index, when that switch is on.
                tauri::async_runtime::spawn(crate::commands::shell::refresh_thumbnail_index(
                    db_handle.clone(),
                ));
            });

            // The window stays hidden (tauri.conf.json `visible: false`) until the
            // frontend calls `frontend_ready`, so the user never sees an empty
            // frame during cold start. A watchdog reveals it anyway if the
            // frontend fails, because a permanently invisible window would be a
            // far worse failure than an ugly one.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(10));
                if let Some(w) = handle.get_webview_window("main") {
                    if !w.is_visible().unwrap_or(true) {
                        tracing::error!("frontend never reported ready; showing the window anyway");
                        let _ = w.show();
                    }
                }
            });

            tracing::info!(version = env!("CARGO_PKG_VERSION"), "started");
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Appendix F, I65: the database's upkeep as the app closes (statistics, the log folded in).
            if let tauri::RunEvent::Exit = event {
                // A film on another screen stops with the app that serves it.
                tauri::async_runtime::block_on(commands::cast::let_go());
                tauri::async_runtime::block_on(commands::together::let_go());
                commands::live::close();
                if let Some(db) = app.state::<state::AppState>().db() {
                    match tauri::async_runtime::block_on(db.care_at_exit()) {
                        Ok(()) => tracing::info!("database cared for at exit"),
                        Err(error) => tracing::warn!(%error, "database care at exit failed"),
                    }
                }
            }
        });
}
