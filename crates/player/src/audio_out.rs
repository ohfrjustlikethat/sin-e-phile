//! Appendix F, I17: where the sound goes (an output device, or Windows' default) and whether surround formats pass
//! through untouched to a receiver. Windows names an output by its endpoint id; mpv's WASAPI output takes
//! `wasapi/<that id>`.

/// The codecs a receiver decodes itself when passthrough is on (mpv's `audio-spdif`): Dolby Digital and Digital Plus,
/// DTS and DTS-HD, Dolby TrueHD.
pub const PASSTHROUGH: &str = "ac3,eac3,dts,dts-hd,truehd";

/// mpv's `audio-device` for a Windows endpoint id, or `auto` (Windows' default device).
pub fn mpv_device(endpoint: Option<&str>) -> String {
    match endpoint.map(str::trim).filter(|e| !e.is_empty()) {
        Some(id) => format!("wasapi/{id}"),
        None => "auto".into(),
    }
}

/// mpv's `audio-spdif` for passthrough on or off.
pub fn mpv_spdif(passthrough: bool) -> &'static str {
    if passthrough {
        PASSTHROUGH
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_endpoint_becomes_mpvs_device_and_passthrough_its_codecs() {
        assert_eq!(
            mpv_device(Some("{0.0.0.00000000}.{aaaa-bbbb}")),
            "wasapi/{0.0.0.00000000}.{aaaa-bbbb}"
        );
        assert_eq!(mpv_device(None), "auto");
        assert_eq!(mpv_device(Some("  ")), "auto");
        assert_eq!(mpv_spdif(true), "ac3,eac3,dts,dts-hd,truehd");
        assert_eq!(mpv_spdif(false), "");
    }
}
