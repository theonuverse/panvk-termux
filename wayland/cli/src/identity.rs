//! What the system reports about the hardware, in words people know: the SoC's marketing name for `/proc/cpuinfo` (about dialogs show "Mt6993"
//! otherwise) and a clear GPU string for OpenGL (Mesa's own is "zink Vulkan 1.4(Mali-G1-Ultra MC12 (MESA_PANVK))"). The CPU name reaches programs
//! through the shim's /proc/cpuinfo; the GPU string through its glGetString, which only programs calling it directly see (GTK's about dialog does
//! not: it needs a patch in Mesa's zink naming).

use std::process::Command;

/// Marketing names of SoC model codes (Android's `ro.soc.model`), the common recent ones.
const SOCS: &[(&str, &str)] = &[
    ("MT6993", "MediaTek Dimensity 9500"),
    ("MT6991", "MediaTek Dimensity 9400"),
    ("MT6989", "MediaTek Dimensity 9300"),
    ("MT6985", "MediaTek Dimensity 9200"),
    ("MT6983", "MediaTek Dimensity 9000"),
    ("SM8850", "Snapdragon 8 Elite Gen 5"),
    ("SM8750", "Snapdragon 8 Elite"),
    ("SM8650", "Snapdragon 8 Gen 3"),
    ("SM8550", "Snapdragon 8 Gen 2"),
    ("SM8475", "Snapdragon 8+ Gen 1"),
    ("SM8450", "Snapdragon 8 Gen 1"),
    ("GS101", "Google Tensor"),
    ("GS201", "Google Tensor G2"),
    ("ZUMA", "Google Tensor G3"),
    ("ZUMAPRO", "Google Tensor G4"),
];

fn getprop(name: &str) -> String {
    Command::new("getprop").arg(name).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// The name for a model code and manufacturer: the table, else "<manufacturer> <model>".
pub fn soc_name(model: &str, manufacturer: &str) -> Option<String> {
    let m = model.trim();
    if m.is_empty() {
        return None;
    }
    let key = m.to_ascii_uppercase();
    if let Some((_, n)) = SOCS.iter().find(|(k, _)| *k == key) {
        return Some((*n).to_string());
    }
    Some(if manufacturer.trim().is_empty() { m.to_string() } else { format!("{} {}", manufacturer.trim(), m) })
}

/// The SoC name of this phone (Android properties), None where they do not exist (a plain Linux, where /proc/cpuinfo is already fine).
pub fn cpu_name() -> Option<String> {
    soc_name(&getprop("ro.soc.model"), &getprop("ro.soc.manufacturer"))
}

/// "Mali G1 Ultra MC12 (zink Vulkan 1.4, Mesa PanVK-KBase-Mali)" from the Vulkan device name the compositor reports.
pub fn gl_renderer(device: &str, vulkan: &str) -> Option<String> {
    let d = device.trim();
    if d.is_empty() {
        return None;
    }
    let pretty = d.replace('-', " ");
    let v = if vulkan.is_empty() { String::new() } else { format!(" {vulkan}") };
    Some(format!("{pretty} (zink Vulkan{v}, Mesa PanVK-KBase-Mali)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_socs_get_their_marketing_name() {
        assert_eq!(soc_name("MT6993", "MediaTek").as_deref(), Some("MediaTek Dimensity 9500"));
        assert_eq!(soc_name("sm8750", "QTI").as_deref(), Some("Snapdragon 8 Elite"));
    }

    #[test]
    fn unknown_socs_fall_back_to_manufacturer_and_model() {
        assert_eq!(soc_name("XYZ123", "Acme").as_deref(), Some("Acme XYZ123"));
        assert_eq!(soc_name("XYZ123", "").as_deref(), Some("XYZ123"));
        assert_eq!(soc_name("", "Acme"), None);
    }

    #[test]
    fn the_gl_renderer_reads_like_a_product_name() {
        assert_eq!(gl_renderer("Mali-G1-Ultra MC12", "1.4").as_deref(), Some("Mali G1 Ultra MC12 (zink Vulkan 1.4, Mesa PanVK-KBase-Mali)"));
        assert_eq!(gl_renderer("", "1.4"), None);
    }
}
