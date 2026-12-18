fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        use winresource::{VersionInfo, WindowsResource};
        println!("cargo:rerun-if-changed=assets/murmur.ico");
        let mut resource = WindowsResource::new();
        resource
            .set_icon("assets/murmur.ico")
            .set("FileDescription", "Murmur")
            .set("ProductName", "Murmur")
            .set("OriginalFilename", "murmur.exe");
        if !env!("CARGO_PKG_VERSION_PRE").is_empty() {
            resource.set_version_info(VersionInfo::FILEFLAGS, VersionInfo::VS_FF_PRERELEASE);
        }
        resource
            .compile_for("murmur")
            .expect("compile the Windows icon and version resource");
    }
}
