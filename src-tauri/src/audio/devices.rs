use cpal::traits::{DeviceTrait, HostTrait};
use serde::{Deserialize, Serialize};

use crate::config::AudioPreference;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VirtualMicKind {
    Steam,
    VbCable,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub kind: VirtualMicKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualMicStatus {
    pub recommended_id: Option<String>,
    pub steam_device: Option<AudioDeviceInfo>,
    pub vbcable_device: Option<AudioDeviceInfo>,
    pub active_id: Option<String>,
    pub all_output_devices: Vec<AudioDeviceInfo>,
}

/// Classify an output (Render) device name case-insensitively across localized Windows names
/// (e.g. "扬声器 (Steam Streaming Microphone)" or "Speakers (Steam Streaming Microphone)").
pub fn classify_device_name(name: &str) -> VirtualMicKind {
    let lower = name.to_lowercase();
    if lower.contains("steam streaming microphone") {
        VirtualMicKind::Steam
    } else if lower.contains("cable input") || lower.contains("vb-audio") {
        VirtualMicKind::VbCable
    } else {
        VirtualMicKind::Other
    }
}

/// Choose the preferred device from a list of available output devices.
/// Priority for Auto: Steam Streaming Microphone > VB-CABLE.
pub fn pick_device_id(
    devices: &[AudioDeviceInfo],
    preference: &AudioPreference,
) -> Option<String> {
    let steam = devices.iter().find(|d| d.kind == VirtualMicKind::Steam);
    let vb = devices.iter().find(|d| d.kind == VirtualMicKind::VbCable);

    match preference {
        AudioPreference::Auto => steam.or(vb).map(|d| d.id.clone()),
        AudioPreference::Steam => steam.map(|d| d.id.clone()),
        AudioPreference::VbCable => vb.map(|d| d.id.clone()),
        AudioPreference::Custom(id) => devices
            .iter()
            .find(|d| d.id == *id || d.name == *id)
            .map(|d| d.id.clone()),
    }
}

pub fn detect_virtual_mics(preference: &AudioPreference) -> VirtualMicStatus {
    let mut all_output_devices = Vec::new();
    let host = cpal::default_host();

    if let Ok(devices) = host.output_devices() {
        for dev in devices {
            if let Ok(name) = dev.name() {
                let kind = classify_device_name(&name);
                all_output_devices.push(AudioDeviceInfo {
                    id: name.clone(),
                    name,
                    kind,
                });
            }
        }
    }

    let steam_device = all_output_devices
        .iter()
        .find(|d| d.kind == VirtualMicKind::Steam)
        .cloned();
    let vbcable_device = all_output_devices
        .iter()
        .find(|d| d.kind == VirtualMicKind::VbCable)
        .cloned();

    let recommended_id = pick_device_id(&all_output_devices, &AudioPreference::Auto);
    let active_id = pick_device_id(&all_output_devices, preference)
        .or_else(|| recommended_id.clone());

    VirtualMicStatus {
        recommended_id,
        steam_device,
        vbcable_device,
        active_id,
        all_output_devices,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_localized_steam_and_vbcable_names() {
        assert_eq!(
            classify_device_name("扬声器 (Steam Streaming Microphone)"),
            VirtualMicKind::Steam
        );
        assert_eq!(
            classify_device_name("Speakers (Steam Streaming Microphone)"),
            VirtualMicKind::Steam
        );
        assert_eq!(
            classify_device_name("CABLE Input (VB-Audio Virtual Cable)"),
            VirtualMicKind::VbCable
        );
        assert_eq!(
            classify_device_name("扬声器 (VB-Audio Virtual Cable)"),
            VirtualMicKind::VbCable
        );
        assert_eq!(
            classify_device_name("扬声器 (Steam Streaming Speakers)"),
            VirtualMicKind::Other
        );
    }

    #[test]
    fn auto_prefers_steam_over_vbcable() {
        let both = vec![
            AudioDeviceInfo {
                id: "vb".into(),
                name: "CABLE Input (VB-Audio Virtual Cable)".into(),
                kind: VirtualMicKind::VbCable,
            },
            AudioDeviceInfo {
                id: "steam".into(),
                name: "扬声器 (Steam Streaming Microphone)".into(),
                kind: VirtualMicKind::Steam,
            },
        ];
        assert_eq!(pick_device_id(&both, &AudioPreference::Auto), Some("steam".into()));
        assert_eq!(pick_device_id(&both, &AudioPreference::VbCable), Some("vb".into()));

        let only_vb = vec![both[0].clone()];
        assert_eq!(pick_device_id(&only_vb, &AudioPreference::Auto), Some("vb".into()));
        assert_eq!(pick_device_id(&[], &AudioPreference::Auto), None);
    }
}
