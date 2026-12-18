#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod graphics;
mod instance;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let request = args.next().unwrap_or_default();
    let Some(link) = request.to_str() else { return };
    let extra = args.next().is_some();
    if !extra && matches!(link, "--version" | "-V") {
        println!("Murmur {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if !extra && link == murmur_documents::SWITCH {
        if murmur_documents::worker().is_err() {
            std::process::exit(1);
        }
        return;
    }
    if extra || (!link.is_empty() && !link.starts_with("mattermost://")) {
        eprintln!("Usage: murmur [--version | mattermost://…]");
        return;
    }
    #[cfg(target_os = "linux")]
    graphics::prepare();
    let links = match instance::launch(link) {
        Ok(instance::Launch::Window(inbox)) => Some(inbox),
        Ok(instance::Launch::Delivered) => return,
        Err(error) => {
            eprintln!("Could not open the desktop link service.");
            if !link.is_empty() || error.kind() == std::io::ErrorKind::WouldBlock {
                return;
            }
            None
        }
    };
    murmur::run_with_links(gpui_kit::application(), || {}, links);
}
