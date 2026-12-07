//! `formatSystemInfo` and the npm `filesize` (10.1.6) calls it and `fetchSystemInfo` make, byte for byte:
//! `filesize(n, { base: 2 })` for the two sizes of the information object and plain `filesize(n)` for the
//! two the text prints.
//!
//! One recorded difference from the TS: a GPU's absent subsystem ids or driver print `unknown`, where the
//! TS interpolated the missing value and printed the word for it. See the `gpu-field-unknown` entry of
//! `tests/fixtures/golden/sysinfo/deltas.json`.

use super::SystemInformation;
use crate::ctx::Platform;

/// The word printed for a GPU field the probe did not report (a subsystem id or the driver).
const UNKNOWN: &str = "unknown";

const SYMBOLS_IEC: [&str; 9] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB", "ZiB", "YiB"];
const SYMBOLS_JEDEC: [&str; 9] = ["B", "KB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"];

/// `Math.round`: half up (towards positive infinity). The sizes are never negative.
fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// A JS number printed the way `Array.prototype.join` prints it. The values here are a whole number or a
/// number rounded to two places, below `1e21`, where Rust's shortest round-trip print equals JS's.
fn js_number(value: f64) -> String {
    format!("{value}")
}

/// `filesize(bytes, { base: 2 })` when `base2` (IEC symbols over 1024) and `filesize(bytes)` otherwise
/// (decimal, 1000, with `kB` for the first step), both rounded to two places above a byte and joined with a
/// space.
pub fn filesize(bytes: f64, base2: bool) -> String {
    let ceil: f64 = if base2 { 1024.0 } else { 1000.0 };
    let mut e = (bytes.ln() / ceil.ln()).floor();
    if e.is_nan() || e < 0.0 {
        e = 0.0;
    }
    if e > 8.0 {
        e = 8.0;
    }
    let mut index = e as usize;
    let value = if bytes == 0.0 {
        0.0
    } else {
        let divisor = if base2 {
            2f64.powi(index as i32 * 10)
        } else {
            1000f64.powi(index as i32)
        };
        let scale = 10f64.powi(if index > 0 { 2 } else { 0 });
        let mut rounded = js_round(bytes / divisor * scale) / scale;
        if rounded == ceil && index < 8 {
            rounded = 1.0;
            index += 1;
        }
        rounded
    };
    let symbol = if !base2 && index == 1 {
        "kB"
    } else if base2 {
        SYMBOLS_IEC[index]
    } else {
        SYMBOLS_JEDEC[index]
    };
    format!("{} {symbol}", js_number(value))
}

/// `formatSystemInfo`: the text Settings copies to the clipboard. `platform` is `process.platform`'s
/// answer, which decides whether the Flatpak and AppImage lines are printed (Linux only).
pub fn format_system_info(info: &SystemInformation, platform: Platform) -> String {
    let probe = &info.probe;
    let gpus = probe
        .gpus
        .iter()
        .enumerate()
        .map(|(index, gpu)| {
            let or_unknown =
                |value: &Option<String>| value.clone().unwrap_or_else(|| UNKNOWN.to_string());
            format!(
                "  GPU {index}:\n    Name: {} {}\n    IDs: D={} V={} SD={} SV={}\n    Driver: {}",
                gpu.vendor_string,
                gpu.device_string,
                gpu.gpu.device_id,
                gpu.gpu.vendor_id,
                or_unknown(&gpu.gpu.subdevice_id),
                or_unknown(&gpu.gpu.subvendor_id),
                or_unknown(&gpu.gpu.driver_version),
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let deck = match &probe.steam_deck {
        super::deck::SteamDeckInfo::NotDeck => " not a Steam Deck".to_string(),
        super::deck::SteamDeckInfo::Deck { model, game_mode } => format!(
            " a Steam Deck (model: {model}) in {} mode",
            if *game_mode { "game" } else { "desktop" }
        ),
    };
    let container = if platform == Platform::Linux {
        format!(
            "We are{} running inside a Flatpak container\nWe are{} running from an AppImage\n",
            if probe.is_flatpak { "" } else { " not" },
            if probe.is_app_image { "" } else { " not" },
        )
    } else {
        String::new()
    };
    format!(
        "CPU: {}x {}\nMemory: {} (used: {})\nGPUs:\n{}\nOS: {} {} ({})\n\nThe current system is{}\n{}\nSoftware Versions:\n  {}: {}\n  Legendary: {}\n  gogdl: {}\n  comet: {}\n  Nile: {}",
        probe.cores,
        probe.cpu_model,
        filesize(probe.memory.total as f64, false),
        filesize(probe.memory.used as f64, false),
        gpus,
        probe.os_name,
        probe.os_version,
        probe.os_platform,
        deck,
        container,
        APP_DISPLAY_NAME,
        info.software.heroic_version,
        info.software.legendary_version,
        info.software.gogdl_version,
        info.software.comet_version,
        info.software.nile_version,
    )
}

/// `APP_DISPLAY_NAME` of `backend/constants/others.ts`.
const APP_DISPLAY_NAME: &str = "GameLib";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_and_small_sizes_are_bytes_with_no_decimals() {
        assert_eq!(filesize(0.0, true), "0 B");
        assert_eq!(filesize(0.0, false), "0 B");
        assert_eq!(filesize(999.0, false), "999 B");
        assert_eq!(filesize(1000.0, true), "1000 B");
    }

    #[test]
    fn the_first_decimal_step_is_kb_and_the_binary_steps_are_iec() {
        assert_eq!(filesize(1000.0, false), "1 kB");
        assert_eq!(filesize(1536.0, true), "1.5 KiB");
        assert_eq!(filesize(16_642_998_272.0, true), "15.5 GiB");
        assert_eq!(filesize(16_642_998_272.0, false), "16.64 GB");
    }

    use crate::sysinfo::deck::SteamDeckInfo;
    use crate::sysinfo::gpu::PartialGpu;
    use crate::sysinfo::memory::MemoryInfo;
    use crate::sysinfo::pci_ids::GpuInfo;
    use crate::sysinfo::versions::SoftwareVersions;
    use crate::sysinfo::SystemProbe;

    fn gpu(
        subdevice_id: Option<&str>,
        subvendor_id: Option<&str>,
        driver_version: Option<&str>,
    ) -> GpuInfo {
        GpuInfo {
            gpu: PartialGpu {
                vendor_id: "10de".to_string(),
                device_id: "2860".to_string(),
                subvendor_id: subvendor_id.map(str::to_string),
                subdevice_id: subdevice_id.map(str::to_string),
                driver_version: driver_version.map(str::to_string),
            },
            device_string: "AD107M".to_string(),
            vendor_string: "NVIDIA Corporation".to_string(),
        }
    }

    fn information(gpus: Vec<GpuInfo>) -> SystemInformation {
        SystemInformation {
            total_formatted: "16 GiB".to_string(),
            used_formatted: "8 GiB".to_string(),
            probe: SystemProbe {
                cpu_model: "Test CPU".to_string(),
                cores: 8,
                memory: MemoryInfo {
                    total: 16_000_000_000,
                    used: 8_000_000_000,
                },
                gpus,
                os_platform: "linux",
                os_name: "Test OS".to_string(),
                os_version: "1.0".to_string(),
                steam_deck: SteamDeckInfo::NotDeck,
                is_flatpak: false,
                is_app_image: false,
            },
            software: SoftwareVersions {
                heroic_version: "1.0.0".to_string(),
                legendary_version: "0.1".to_string(),
                gogdl_version: "0.2".to_string(),
                comet_version: "0.3".to_string(),
                nile_version: "0.4".to_string(),
            },
        }
    }

    /// The GPU lines of the text: everything between `GPUs:` and `OS:`.
    fn gpu_lines(text: &str) -> Vec<&str> {
        let after = text
            .split(
                "GPUs:
",
            )
            .nth(1)
            .unwrap();
        after
            .split(
                "
OS: ",
            )
            .next()
            .unwrap()
            .lines()
            .collect()
    }

    #[test]
    fn a_gpu_with_every_field_prints_each_one() {
        let text = format_system_info(
            &information(vec![gpu(Some("1234"), Some("5678"), Some("nvidia"))]),
            Platform::Linux,
        );
        assert_eq!(
            gpu_lines(&text),
            [
                "  GPU 0:",
                "    Name: NVIDIA Corporation AD107M",
                "    IDs: D=2860 V=10de SD=1234 SV=5678",
                "    Driver: nvidia",
            ]
        );
    }

    #[test]
    fn an_absent_sub_id_or_driver_prints_unknown_never_undefined() {
        let text = format_system_info(&information(vec![gpu(None, None, None)]), Platform::Linux);
        assert_eq!(
            gpu_lines(&text),
            [
                "  GPU 0:",
                "    Name: NVIDIA Corporation AD107M",
                "    IDs: D=2860 V=10de SD=unknown SV=unknown",
                "    Driver: unknown",
            ]
        );
        assert!(!text.contains("undefined"), "{text}");
    }

    #[test]
    fn each_absent_gpu_field_is_replaced_on_its_own() {
        let text = format_system_info(
            &information(vec![
                gpu(Some("1234"), Some("5678"), None),
                gpu(None, None, Some("nvidia")),
            ]),
            Platform::Linux,
        );
        assert_eq!(
            gpu_lines(&text),
            [
                "  GPU 0:",
                "    Name: NVIDIA Corporation AD107M",
                "    IDs: D=2860 V=10de SD=1234 SV=5678",
                "    Driver: unknown",
                "  GPU 1:",
                "    Name: NVIDIA Corporation AD107M",
                "    IDs: D=2860 V=10de SD=unknown SV=unknown",
                "    Driver: nvidia",
            ]
        );
        assert!(!text.contains("undefined"), "{text}");

        let two = format_system_info(
            &information(vec![
                gpu(Some("1234"), Some("5678"), Some("nvidia")),
                gpu(None, None, None),
            ]),
            Platform::Linux,
        );
        assert_eq!(gpu_lines(&two).len(), 8);
    }

    #[test]
    fn a_rounding_up_to_the_next_unit_moves_to_it() {
        // 999999 / 1000 rounds to 1000, which is the ceiling: 1 MB.
        assert_eq!(filesize(999_999.0, false), "1 MB");
        assert_eq!(filesize(1_048_575.0, true), "1 MiB");
    }
}
