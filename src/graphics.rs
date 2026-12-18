//! Ubuntu 22.04's software Vulkan device advertises a usable X11 surface
//! but presents black frames in GPUI. Let GPUI use EGL on these desktops.
use std::{env, fs, os::unix::process::CommandExt, path::Path, process::Command};

const OVERRIDES: [&str; 7] = [
    "GPUI_DEVICE_ID",
    "VK_ICD_FILENAMES",
    "VK_DRIVER_FILES",
    "VK_ADD_DRIVER_FILES",
    "VK_LOADER_DRIVERS_SELECT",
    "VK_LOADER_DRIVERS_DISABLE",
    "MESA_VK_DEVICE_SELECT",
];

fn legacy_software_only(dev: &Path, drivers: &Path) -> bool {
    // A virtual display can expose a modesetting card without a render node.
    if ["nvidiactl", "dxg", "kfd"]
        .iter()
        .any(|name| dev.join(name).exists())
        || fs::read_dir(dev.join("dri")).is_ok_and(|nodes| {
            nodes
                .flatten()
                .any(|node| node.file_name().as_encoded_bytes().starts_with(b"renderD"))
        })
    {
        return false;
    }
    ["lvp_icd.x86_64.json", "lvp_icd.json"].iter().any(|name| {
        fs::read(drivers.join(name))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|manifest| manifest["ICD"]["api_version"] == "1.1.255")
    })
}

pub fn prepare() {
    if env::var_os("DISPLAY").is_none()
        || env::var_os("WAYLAND_DISPLAY").is_some()
        || OVERRIDES.iter().any(|key| env::var_os(key).is_some())
        || !legacy_software_only(Path::new("/dev"), Path::new("/usr/share/vulkan/icd.d"))
    {
        return;
    }
    // Re-exec once before starting the IPC service or GPUI. Preserve the PID,
    // the original command line and AppImage mount. Setting the override on
    // Command avoids changing the environment of a running process.
    let mut args = env::args_os();
    let mut command = Command::new("/proc/self/exe");
    if let Some(name) = args.next() {
        command.arg0(name);
    }
    let error = command.args(args).env("VK_ICD_FILENAMES", "").exec();
    eprintln!("Could not select the OpenGL renderer: {error}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restrict_fallback_to_legacy_software_rendering() -> std::io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let icd = root.join("lvp_icd.x86_64.json");
        assert!(!legacy_software_only(root, root));
        fs::write(&icd, r#"{"ICD":{"api_version":"1.4.354"}}"#)?;
        assert!(!legacy_software_only(root, root));
        fs::write(&icd, r#"{"ICD":{"api_version":"1.1.255"}}"#)?;
        assert!(legacy_software_only(root, root));
        fs::create_dir(root.join("dri"))?;
        fs::write(root.join("dri/card0"), [])?;
        assert!(legacy_software_only(root, root));
        fs::write(root.join("dri/renderD128"), [])?;
        assert!(!legacy_software_only(root, root));
        Ok(())
    }
}
