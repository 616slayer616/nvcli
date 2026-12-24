pub mod cli;
pub mod nvapi;

use std::io::Write;
use std::fs::File;
use std::str::FromStr;
use std::thread::sleep;
use std::time::Duration;

use clap::Parser;
use nvapi::{
    display::get_display_config,
    general::{initialize, unload},
    rotation::Rotation,
};

use crate::nvapi::display::{try_custom, NvDisplayConfigPathInfo};
use crate::{
    cli::clap::Cli,
    nvapi::display::Output,
    nvapi::{display::set_display_config, scaling::Scaling},
};

const TARGET_WIDTH: u32 = 5120;
const TARGET_HEIGHT: u32 = 1440;
const TARGET_REFRESH_RATE_1K: u32 = 240_000;

fn main() {
    if std::env::args().len() < 2 {
        Cli::parse_from(["", "--help"]);
    }

    let config = Cli::parse();

    initialize();
    let result = get_display_config();
    let mut display_configs = match result {
        Ok(configs) => configs,
        Err(_e) => {
            bunt::println!("{$red}Failed to get current display config: {}{/$}", _e);
            unload();
            return;
        }
    };

    if config.list {
        for config in display_configs.iter() {
            config.print_short();
        }

        unload();
        return;
    }

    if config.fixmyshit {
        fixmyshit(display_configs);

        unload();
        return;
    }

    let mut display_idx: [usize; 2] = [0, 0];
    match config.display {
        Some(id) => {
            if display_configs
                .iter()
                .find(|info| {
                    if info
                        .target_info
                        .iter()
                        .find(|target| {
                            if target.display_id == id {
                                true
                            } else {
                                display_idx[1] += 1;
                                false
                            }
                        })
                        .is_none()
                    {
                        display_idx[0] += 1;
                        display_idx[1] = 0;
                        false
                    } else {
                        true
                    }
                })
                .is_none()
            {
                bunt::println!("{$red}Display with specified ID not found{/$}");
                unload();
                return;
            };
        }
        None => {
            if display_configs
                .iter()
                .find(|x| {
                    if x.source_mode_info.bGDIPrimary() == 1 {
                        true
                    } else {
                        display_idx[0] += 1;
                        false
                    }
                })
                .is_none()
            {
                bunt::println!("{$red}No primary display found{/$}");
                unload();
                return;
            };
        }
    };

    if let Some(width) = &config.resolution_x {
        display_configs[display_idx[0]]
            .source_mode_info
            .resolution
            .width = width.to_owned();
    }

    if let Some(height) = &config.resolution_y {
        display_configs[display_idx[0]]
            .source_mode_info
            .resolution
            .height = height.to_owned();
    }

    if let Some(scaling) = &config.scaling {
        display_configs[display_idx[0]].target_info[display_idx[1]]
            .details
            .scaling = match Scaling::from_str(scaling) {
            Ok(scaling) => scaling,
            Err(_) => {
                bunt::println!("{$red}Invalid scaling option{/$}");
                unload();
                return;
            }
        } as i32;
    }

    if let Some(position_x) = &config.position_x {
        display_configs[display_idx[0]].source_mode_info.position.x = position_x.clone();
    }

    if let Some(position_y) = &config.position_y {
        display_configs[display_idx[0]].source_mode_info.position.y = position_y.clone();
    }

    if let Some(refresh) = &config.refresh {
        display_configs[display_idx[0]].target_info[display_idx[1]]
            .details
            .refreshRate1K = refresh * 1000;
    }

    if let Some(rotation) = &config.rotation {
        let rotation = match Rotation::try_from(rotation) {
            Ok(rot) => rot.0,
            Err(_e) => {
                bunt::println!("{[red]}", _e);
                unload();
                return;
            }
        };
        display_configs[display_idx[0]].target_info[display_idx[1]]
            .details
            .rotation = rotation;
    }

    if config.display_config_needed() {
        let result = set_display_config(display_configs);
        match result {
            Ok(_) => bunt::println!("{$green}Successfully applied display settings{/$}"),
            Err(e) => {
                bunt::println!("{$red}Failed to apply display config: {}{/$}", e);
                log(e);
            }
        };
    }

    unload();
}

pub fn log(e: String) {
    let mut w = File::options().write(true).create(true).append(true).open("log.txt").unwrap();
    writeln!(&mut w, "{}", e).unwrap();
}

pub fn fixmyshit(display_configs_before: Vec<NvDisplayConfigPathInfo>) {
    let display_id = display_configs_before[0].target_info[0].display_id;
    let width_before = display_configs_before[0].source_mode_info.resolution.width;
    let height_before = display_configs_before[0].source_mode_info.resolution.height;
    let refresh_rate_before = display_configs_before[0].target_info[0]
        .details
        .refreshRate1K;

    if is_target_mode(width_before, height_before, refresh_rate_before) {
        bunt::println!("{$green}Nothing to fix{/$}");
        log("Nothing to fix".to_string());
        return;
    }
    for i in 0..3 {
        let result = try_custom(display_id, TARGET_WIDTH, TARGET_HEIGHT);
        match result {
            Ok(_) => {
                bunt::println!("{$green}tryCustom successful, attempt {}{/$}", i + 1);
                log(format!("tryCustom successful, attempt {}", i + 1));
                if i != 2 {
                    sleep(Duration::from_secs(60));
                }
            }
            Err(e) => {
                bunt::println!("{$red}tryCustom failed: {}, attempt {}{/$}", e, i + 1);
                log(format!("tryCustom failed: {}, attempt {}", e, i + 1));
            }
        };

        let display_configs = get_display_config();
        match display_configs {
            Ok(configs) => {
                let new_width = configs[0].source_mode_info.resolution.width;
                let new_height = configs[0].source_mode_info.resolution.height;
                let refresh_rate = configs[0].target_info[0].details.refreshRate1K;
                bunt::println!(
                    "{$green}Retrieved resolution: {}x{} @{} Hz, attempt {}{/$}",
                    new_width,
                    new_height,
                    refresh_rate / 1000,
                    i + 1
                );
                log(format!(
                    "Retrieved resolution: {}x{} @{} Hz, attempt {}",
                    new_width,
                    new_height,
                    refresh_rate / 1000,
                    i + 1
                ));
                if is_target_mode(new_width, new_height, refresh_rate) {
                    bunt::println!("{$green}Nothing to fix{/$}");
                    log("Done".to_string());
                    return;
                }
            }
            Err(e) => {
                bunt::println!(
                    "{$red}Failed to get current display config {}, attempt {}{/$}",
                    e,
                    i + 1
                );
                log(format!(
                    "Failed to get current display config {}, attempt {}",
                    e,
                    i + 1
                ));
            }
        };
    }
}

fn is_target_mode(width: u32, height: u32, refresh_rate_1k: u32) -> bool {
    width == TARGET_WIDTH && height == TARGET_HEIGHT && refresh_rate_1k == TARGET_REFRESH_RATE_1K
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_resolution_with_wrong_refresh_rate_needs_fixing() {
        assert!(!is_target_mode(TARGET_WIDTH, TARGET_HEIGHT, 60_000));
    }

    #[test]
    fn target_resolution_and_refresh_rate_need_no_fix() {
        assert!(is_target_mode(
            TARGET_WIDTH,
            TARGET_HEIGHT,
            TARGET_REFRESH_RATE_1K
        ));
    }
}
