//! OpenVI desktop backend: Tauri commands the React frontend calls.

mod animations;
mod archive;
mod audio;
mod batch;
mod bytes;
mod catalog;
mod characters;
mod clothes;
mod cutscenes;
mod export;
mod file;
mod fs;
mod index;
mod job;
mod map;
mod mining;
mod model;
mod mods;
mod movies;
mod names;
mod outfits;
mod progress;
mod resource;
mod resource_guide;
mod scans;
mod shaders;
mod storage;
mod text;
mod weapons;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let cache = app.path().app_cache_dir()?;
            let session = storage::Session::open(&cache, index::adopt_old_scans(&cache))?;
            app.asset_protocol_scope().allow_directory(session.work(), true)?;
            app.manage(session);
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(mods::Mods::default())
        .manage(index::Indexing::default())
        .manage(batch::Batch::default())
        .invoke_handler(tauri::generate_handler![
            mods::mod_edit_mode,
            mods::mod_open_location,
            mods::mod_runners,
            mods::packs::mod_pack_export,
            mods::packs::mod_pack_inspect,
            mods::packs::mod_pack_import,
            mods::mod_environment,
            mods::mod_descriptions,
            mods::mod_setup,
            mods::mod_import,
            mods::mod_import_texture,
            mods::mod_change,
            mods::mod_preview,
            mods::mod_map_preview,
            mods::mod_smoke_test,
            fs::list_dir,
            archive::open_archive,
            resource_guide::archive_guide,
            resource_guide::metadata_records,
            resource_guide::metadata_record,
            index::index_game,
            index::stop_index,
            index::search_index,
            index::index_status,
            resource::resource_info,
            resource::texture_preview,
            resource::resource_text_preview,
            resource::resource_image,
            file::file_preview,
            file::file_bytes,
            catalog::vehicle_list,
            catalog::save_export,
            model::model_preview,
            model::model_lookup,
            model::model_lods,
            model::model_members,
            model::model_group_members,
            model::vehicle_preview,
            model::vehicle_model_preview,
            model::model_materials,
            characters::characters,
            weapons::weapons,
            clothes::clothes,
            cutscenes::cutscenes,
            cutscenes::cutscene_preview,
            text::game_text,
            map::map_info,
            map::map_points,
            map::map_roads,
            map::map_lights,
            map::map_ground,
            map::map_ground_image,
            map::map_grids,
            map::world_tree,
            map::world_cell,
            map::release_world,
            map::world_models,
            map::world_textures,
            map::map_shapes,
            map::map_weathers,
            map::interior_preview,
            map::map_area_preview,
            map::map_cell_preview,
            audio::audio_bank_list,
            audio::audio_stream_list,
            audio::audio_stream,
            audio::save_audio,
            clothes::garment_preview,
            weapons::weapon_part_list,
            weapons::weapon_preview,
            characters::character_part_list,
            characters::character_preview,
            animations::animation_dictionaries,
            animations::animation_clips,
            batch::export_batch,
            batch::stop_batch,
            batch::save_textures,
            batch::metadata_preview,
            batch::object_preview,
            mining::mining_overview,
            mining::compare_index,
            mining::unplaced_models,
            bytes::bytes_size,
            bytes::bytes_read,
            bytes::bytes_find,
            movies::movie_info,
            movies::save_movie,
            names::hash_names,
            outfits::outfit_wardrobe,
            outfits::outfit_candidates,
            outfits::outfit_hair,
            outfits::outfit_tools,
            outfits::outfit_preview,
            outfits::save_outfit,
            outfits::read_preset,
            shaders::shaders,
            shaders::shader,
            export::save_resource,
            export::save_texture,
            export::save_capture,
            export::save_material_textures,
            export::save_model
        ])
        .build(tauri::generate_context!())
        .expect("error while building OpenVI");
    app.run(|app, event| {
        if matches!(event, tauri::RunEvent::Exit)
            && let Some(session) = app.try_state::<storage::Session>()
            && let Err(error) = session.close()
        {
            eprintln!("Preview cleanup deferred until next startup: {error:#}");
        }
    });
}
