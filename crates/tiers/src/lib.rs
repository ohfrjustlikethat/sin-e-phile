//! Hardware capability tiers — SPEC.md §8.
//!
//! **A standalone crate, and deliberately free of any Tauri dependency**
//! (ADR-0022). Test binaries that link Tauri cannot launch on Windows without a
//! side-by-side manifest that `cargo test` does not provide, so pure logic lives
//! in crates like this one where it can actually be tested.
//!
//! **This is the only module that looks at hardware.** §8's rule is explicit: no
//! feature checks hardware directly, everything goes through `Capability`. That
//! keeps the gating auditable in one place, and it means a manual override works
//! everywhere rather than in the places someone remembered to check.
//!
//! The other half of §8 matters as much: every gated feature must degrade to
//! something *good*, never to something broken or empty. Face recognition off
//! means the pause overlay shows the full cast list, beautifully — not an empty
//! panel.

use serde::{Deserialize, Serialize};
use specta::Type;
use sysinfo::System;

/// The three tiers from §8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    /// < 8 GB RAM, or no hardware decode, or <= 2 physical cores.
    Modest,
    /// 8-16 GB RAM, hardware decode present, >= 4 cores.
    Standard,
    /// >= 16 GB RAM, discrete GPU or strong iGPU, >= 6 cores.
    Capable,
}

impl Tier {
    pub fn as_number(self) -> u8 {
        match self {
            Tier::Modest => 0,
            Tier::Standard => 1,
            Tier::Capable => 2,
        }
    }
}

/// What a tier permits. Features ask about a `Capability`, never about hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Embed catalogue DOCUMENTS on device. Tier 1+.
    ///
    /// Note ADR-0015: embedding a QUERY is permitted on every tier and is
    /// deliberately not gated here. The asymmetry is scale — hundreds of
    /// thousands of long documents versus one ~30-token query.
    LocalDocumentEmbedding,
    /// VAD-based subtitle alignment. Tier 1+. Below that: hash match, duration
    /// heuristics, and a manual nudge that is remembered per file.
    VadSubtitleAlignment,
    /// Intro/credit detection across a season. Tier 1+. Below that, what a file's own chapters name.
    BingeDetection,
    /// The same for every show in the library, not only those being watched, read ahead while nothing plays. Tier 2.
    BingeReadAhead,
    /// Playback above 1080p by default. Tier 1+ (users may override).
    HighResPlayback,
    /// Face recognition in the pause overlay. Tier 2 only.
    FaceRecognition,
    /// Whisper-based subtitle generation. Tier 2 only.
    LocalTranscription,
    /// Background pre-embedding of the catalogue. Tier 2 only.
    BackgroundPreEmbedding,
    /// Full motion design: hover previews, background blur, parallax.
    FullMotion,
}

impl Tier {
    pub fn allows(self, cap: Capability) -> bool {
        use Capability::*;
        match cap {
            LocalDocumentEmbedding
            | VadSubtitleAlignment
            | BingeDetection
            | HighResPlayback
            | FullMotion => self >= Tier::Standard,
            FaceRecognition | LocalTranscription | BackgroundPreEmbedding | BingeReadAhead => {
                self == Tier::Capable
            }
        }
    }
}

// Ordering so `>= Tier::Standard` reads correctly. Derived ordering would follow
// declaration order, which happens to be right, but stating it is safer than
// depending on the order of an enum someone may reorder later.
impl PartialOrd for Tier {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Tier {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.as_number().cmp(&other.as_number())
    }
}

/// What detection actually found. Shown verbatim in Settings (§8: "in plain
/// language. This is a nice UI moment, not an apology").
/// Note the integer widths. Specta refuses to export u64/usize/i64 across the IPC
/// boundary because JavaScript numbers are f64 and would silently lose precision
/// above 2^53. u32 is not a workaround — it is the correct type here: 4 billion MB
/// is four petabytes of RAM, and nobody has 4 billion CPU cores.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct HardwareProfile {
    pub total_memory_mb: u32,
    pub physical_cores: u32,
    pub logical_cores: u32,
    pub cpu_brand: String,
    pub gpu_name: Option<String>,
    pub hardware_decode: bool,
    /// Appendix F, I19 (D67): a display is in HDR mode now (10 ms to ask). Which codecs the GPU decodes takes longer to
    /// ask and is asked after launch ([`decoders`]).
    pub hdr_display: bool,
    /// The tier detection arrived at, before any override.
    pub detected_tier: Tier,
    /// The tier actually in force. Differs only when the user has overridden.
    pub effective_tier: Tier,
    pub overridden: bool,
}

/// Classify per §8's table.
///
/// Deliberately conservative: any single disqualifying signal drops the tier.
/// Being wrong downward costs a feature; being wrong upward costs a bad
/// experience on hardware that cannot carry it, and §2.3 is enforced against
/// Tier 0.
pub fn classify(mem_mb: u32, physical_cores: u32, hw_decode: bool, has_gpu: bool) -> Tier {
    let gb = mem_mb as f64 / 1024.0;

    if gb < 8.0 || !hw_decode || physical_cores <= 2 {
        return Tier::Modest;
    }
    if gb >= 16.0 && physical_cores >= 6 && has_gpu {
        return Tier::Capable;
    }
    Tier::Standard
}

/// What this process may use, which inside a Job Object (a container, a sandbox, or ADR-0061's constrained test
/// configuration) is less than the machine has: memory capped by the job's limit, cores by the CPUs the process is
/// allowed to run on. Returns (memory MB, physical cores, logical cores). A machine probed whole when the app may use
/// a fraction of it would be given features it cannot carry, which §2.3 forbids.
pub fn within(
    total_mb: u32,
    job_limit_mb: Option<u32>,
    physical: u32,
    logical: u32,
    allowed_logical: Option<u32>,
) -> (u32, u32, u32) {
    let mem = job_limit_mb.map_or(total_mb, |j| j.min(total_mb));
    let logical_now = allowed_logical.map_or(logical, |a| a.clamp(1, logical.max(1)));
    (mem, physical.min(logical_now).max(1), logical_now)
}

/// ADR-0061: `SINEPHILE_HARDWARE_DECODE=off` makes the probe report no hardware decode, so the constrained test
/// configuration decodes on the CPU as a machine without a decoder would. Release builds honour it.
pub const HARDWARE_DECODE_ENV: &str = "SINEPHILE_HARDWARE_DECODE";

/// Whether the environment turns hardware decode off.
pub fn decode_switched_off(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim().eq_ignore_ascii_case("off"))
}

/// Probe the machine.
pub fn detect() -> HardwareProfile {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();

    let total_memory_mb = (sys.total_memory() / 1024 / 1024).min(u32::MAX as u64) as u32;
    let logical_cores = sys.cpus().len().max(1) as u32;
    let physical_cores = sys
        .physical_core_count()
        .map(|c| c.max(1) as u32)
        .unwrap_or(logical_cores);
    let cpu_brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_else(|| "unknown".into());

    // ADR-0061: what this process may use, not what the machine has.
    let (job_mb, allowed) = process_limits();
    let (total_memory_mb, physical_cores, logical_cores) = within(
        total_memory_mb,
        job_mb,
        physical_cores,
        logical_cores,
        allowed,
    );

    let (gpu_name, mut hardware_decode, has_gpu) = probe_gpu();
    if decode_switched_off(std::env::var(HARDWARE_DECODE_ENV).ok().as_deref()) {
        hardware_decode = false;
    }
    let detected_tier = classify(total_memory_mb, physical_cores, hardware_decode, has_gpu);
    HardwareProfile {
        total_memory_mb,
        physical_cores,
        logical_cores,
        cpu_brand,
        gpu_name,
        hardware_decode,
        hdr_display: probe_hdr_display(),
        detected_tier,
        effective_tier: detected_tier,
        overridden: false,
    }
}

/// GPU name, whether hardware decode is plausible, and whether the GPU is
/// substantial enough for Tier 2.
///
/// Windows-only by design (§2.4). Uses DXGI rather than WMI: WMI is slow enough
/// to be visible in a < 4 s cold-start budget, and DXGI is what actually
/// describes the adapter D3D11VA would use.
#[cfg(windows)]
fn probe_gpu() -> (Option<String>, bool, bool) {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG, DXGI_ADAPTER_FLAG_SOFTWARE,
    };

    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return (None, false, false);
        };

        let mut best: Option<(String, u64)> = None;
        let mut index = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            // windows 0.61 returns the descriptor rather than filling a pointer.
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            // Skip the software renderer; it would falsely imply hardware decode.
            if DXGI_ADAPTER_FLAG(desc.Flags as i32) == DXGI_ADAPTER_FLAG_SOFTWARE {
                continue;
            }
            let name = String::from_utf16_lossy(&desc.Description)
                .trim_end_matches('\0')
                .trim()
                .to_string();
            let vram = desc.DedicatedVideoMemory as u64;
            if best.as_ref().is_none_or(|(_, v)| vram > *v) {
                best = Some((name, vram));
            }
            let _ = adapter;
        }

        match best {
            Some((name, vram)) => {
                // Any non-software D3D11 adapter on a supported Windows build has
                // some hardware decode. Whether it decodes a SPECIFIC codec is a
                // Phase 8 question — mpv reports `hwdec-current` at play time, and
                // that is the honest answer. This is the coarse gate §8 needs.
                let hw_decode = true;
                // >= 2 GB dedicated VRAM stands in for "discrete GPU or strong
                // iGPU". Crude, but it separates a real GPU from a basic iGPU
                // without shipping a device database that would go stale.
                let substantial = vram >= 2 * 1024 * 1024 * 1024;
                (Some(name), hw_decode, substantial)
            }
            None => (None, false, false),
        }
    }
}

/// The codecs a GPU decodes itself (Appendix F, I19).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Codecs {
    pub hevc: bool,
    pub av1: bool,
}

/// D3D11's decoder profiles, as GUIDs: H.265 Main and Main 10, AV1 Profile 0.
pub const PROFILE_HEVC_MAIN: u128 = 0x5b11d51b_2f4c_4452_bcc3_09f2a1160cc0;
pub const PROFILE_HEVC_MAIN10: u128 = 0x107af0e0_ef1a_4d19_aba8_67a163073d13;
pub const PROFILE_AV1_PROFILE0: u128 = 0xb8be4ccb_cf53_46ba_8d59_d6b8a6da5d2a;

/// What a GPU's decoder profiles say it decodes.
pub fn codecs_from(profiles: &[u128]) -> Codecs {
    Codecs {
        hevc: profiles
            .iter()
            .any(|p| *p == PROFILE_HEVC_MAIN || *p == PROFILE_HEVC_MAIN10),
        av1: profiles.contains(&PROFILE_AV1_PROFILE0),
    }
}

static DECODERS: std::sync::OnceLock<Codecs> = std::sync::OnceLock::new();

/// Ask the GPU which codecs it decodes, on a thread of its own, `after` the launch: creating a D3D11 video device loads
/// the driver's decoder (130 to 440 ms here), which the cold start's budget should not pay. Returns at once.
pub fn probe_decoders_after(after: std::time::Duration) {
    let _ = std::thread::Builder::new()
        .name("decoder-probe".into())
        .spawn(move || {
            std::thread::sleep(after);
            let codecs = if decode_switched_off(std::env::var(HARDWARE_DECODE_ENV).ok().as_deref())
            {
                Codecs::default()
            } else {
                probe_decoders()
            };
            let _ = DECODERS.set(codecs);
        });
}

/// What the GPU decodes itself, once asked ([`probe_decoders_after`]); `None` until then.
pub fn decoders() -> Option<Codecs> {
    DECODERS.get().copied()
}

/// The decoder profiles of the default hardware adapter, asked of a D3D11 video device (the one mpv's d3d11va uses).
#[cfg(windows)]
pub fn probe_decoders() -> Codecs {
    use windows::core::Interface;
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11VideoDevice, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
        D3D11_SDK_VERSION,
    };
    // SAFETY: a device made, asked and released on this thread; no context is used.
    unsafe {
        let mut device: Option<ID3D11Device> = None;
        if D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
        .is_err()
        {
            return Codecs::default();
        }
        let Some(video) = device.and_then(|d| d.cast::<ID3D11VideoDevice>().ok()) else {
            return Codecs::default();
        };
        let profiles: Vec<u128> = (0..video.GetVideoDecoderProfileCount())
            .filter_map(|i| video.GetVideoDecoderProfile(i).ok())
            .map(|g| g.to_u128())
            .collect();
        codecs_from(&profiles)
    }
}

#[cfg(not(windows))]
pub fn probe_decoders() -> Codecs {
    Codecs::default()
}

/// Whether any display is in HDR mode now (Windows' "Use HDR" on): its output's colour space is PQ with BT.2020
/// primaries. Asked at launch; turning HDR on or off while the app runs is seen at the next launch.
#[cfg(windows)]
pub fn probe_hdr_display() -> bool {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
    // SAFETY: COM objects made and released on this thread; descriptors are returned by value.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return false;
        };
        let mut a = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            a += 1;
            let mut o = 0u32;
            while let Ok(output) = adapter.EnumOutputs(o) {
                o += 1;
                let hdr = output
                    .cast::<IDXGIOutput6>()
                    .and_then(|out| out.GetDesc1())
                    .is_ok_and(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020);
                if hdr {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(not(windows))]
pub fn probe_hdr_display() -> bool {
    false
}

/// The job's memory limit (MB) and the number of CPUs this process may run on, where either is narrower than the
/// machine.
#[cfg(windows)]
fn process_limits() -> (Option<u32>, Option<u32>) {
    use windows::Win32::System::JobObjects::{
        JobObjectExtendedLimitInformation, QueryInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_JOB_MEMORY,
        JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessAffinityMask};
    // SAFETY: queries about this process and its own job; the structures are plain data sized for the calls.
    unsafe {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        let job_mb = QueryInformationJobObject(
            None,
            JobObjectExtendedLimitInformation,
            (&mut info as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            None,
        )
        .ok()
        .and_then(|()| {
            let flags = info.BasicLimitInformation.LimitFlags;
            let job = (flags & JOB_OBJECT_LIMIT_JOB_MEMORY).0 != 0;
            let process = (flags & JOB_OBJECT_LIMIT_PROCESS_MEMORY).0 != 0;
            let bytes = match (job, process) {
                (true, true) => info.JobMemoryLimit.min(info.ProcessMemoryLimit),
                (true, false) => info.JobMemoryLimit,
                (false, true) => info.ProcessMemoryLimit,
                (false, false) => return None,
            };
            Some((bytes / 1024 / 1024).min(u32::MAX as usize) as u32)
        });
        let (mut mine, mut system) = (0usize, 0usize);
        let allowed = GetProcessAffinityMask(GetCurrentProcess(), &mut mine, &mut system)
            .ok()
            .filter(|_| mine != system)
            .map(|_| mine.count_ones());
        (job_mb, allowed)
    }
}

#[cfg(not(windows))]
fn process_limits() -> (Option<u32>, Option<u32>) {
    (None, None)
}

#[cfg(not(windows))]
fn probe_gpu() -> (Option<String>, bool, bool) {
    // SPEC.md §2.4: Windows only. This exists so `cargo test` runs elsewhere,
    // not as a portability layer.
    (None, false, false)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_gpus_decoder_profiles_say_which_codecs_it_decodes() {
        use super::{
            codecs_from, Codecs, PROFILE_AV1_PROFILE0, PROFILE_HEVC_MAIN, PROFILE_HEVC_MAIN10,
        };
        let h264_only = 0x1b81be68_a0c7_11d3_b984_00c04f2e73c5;
        assert_eq!(codecs_from(&[h264_only]), Codecs::default());
        assert_eq!(
            codecs_from(&[h264_only, PROFILE_HEVC_MAIN10]),
            Codecs {
                hevc: true,
                av1: false
            }
        );
        assert_eq!(
            codecs_from(&[PROFILE_HEVC_MAIN, PROFILE_AV1_PROFILE0]),
            Codecs {
                hevc: true,
                av1: true
            }
        );
    }

    use super::*;

    #[test]
    fn a_job_caps_memory_and_an_affinity_caps_cores() {
        // A 32 GB, 12-core machine, the app held to 4 GB and two CPUs (ADR-0061): Tier 0, as the machine it stands for.
        let (mem, physical, logical) = within(32_768, Some(4_096), 12, 24, Some(2));
        assert_eq!((mem, physical, logical), (4_096, 2, 2));
        assert_eq!(classify(mem, physical, true, true), Tier::Modest);
        // Nothing narrower than the machine: the machine.
        assert_eq!(within(32_768, None, 12, 24, None), (32_768, 12, 24));
        // A job limit above the machine changes nothing.
        assert_eq!(within(8_192, Some(65_536), 4, 8, None), (8_192, 4, 8));
    }

    #[test]
    fn hardware_decode_is_switched_off_only_by_the_word() {
        assert!(decode_switched_off(Some("off")));
        assert!(decode_switched_off(Some(" OFF ")));
        assert!(!decode_switched_off(Some("on")));
        assert!(!decode_switched_off(None));
    }

    // §8's table, exercised at its boundaries. These are the cases where an
    // off-by-one silently gives a weak machine features it cannot carry.
    #[test]
    fn under_8gb_is_modest_regardless_of_everything_else() {
        assert_eq!(classify(7_500, 16, true, true), Tier::Modest);
    }

    #[test]
    fn no_hardware_decode_is_modest_regardless_of_everything_else() {
        assert_eq!(classify(64_000, 16, false, true), Tier::Modest);
    }

    #[test]
    fn two_or_fewer_physical_cores_is_modest() {
        assert_eq!(classify(32_000, 2, true, true), Tier::Modest);
        assert_eq!(classify(32_000, 3, true, true), Tier::Standard);
    }

    #[test]
    fn standard_needs_8gb_and_decode() {
        assert_eq!(classify(8_192, 4, true, false), Tier::Standard);
    }

    #[test]
    fn capable_needs_all_three_of_16gb_six_cores_and_a_gpu() {
        assert_eq!(classify(16_384, 6, true, true), Tier::Capable);
        assert_eq!(classify(16_384, 6, true, false), Tier::Standard, "no GPU");
        assert_eq!(
            classify(16_384, 5, true, true),
            Tier::Standard,
            "too few cores"
        );
        assert_eq!(
            classify(15_000, 8, true, true),
            Tier::Standard,
            "too little RAM"
        );
    }

    #[test]
    fn tier_2_only_capabilities_are_not_granted_below_tier_2() {
        for tier in [Tier::Modest, Tier::Standard] {
            assert!(!tier.allows(Capability::FaceRecognition));
            assert!(!tier.allows(Capability::LocalTranscription));
            assert!(!tier.allows(Capability::BackgroundPreEmbedding));
        }
        assert!(Tier::Capable.allows(Capability::FaceRecognition));
    }

    #[test]
    fn modest_gets_no_gated_capability_at_all() {
        use Capability::*;
        for cap in [
            LocalDocumentEmbedding,
            VadSubtitleAlignment,
            BingeDetection,
            HighResPlayback,
            FaceRecognition,
            LocalTranscription,
            BingeReadAhead,
            BackgroundPreEmbedding,
            FullMotion,
        ] {
            assert!(!Tier::Modest.allows(cap), "Modest must not allow {cap:?}");
        }
    }

    #[test]
    fn tiers_order_by_capability_not_declaration() {
        assert!(Tier::Capable > Tier::Standard);
        assert!(Tier::Standard > Tier::Modest);
    }
}
