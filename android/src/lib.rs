//! NativeActivity entry point. The platform owns JNI and the Android event loop.
#![deny(warnings)]
mod vault;
use gpui_mobile::android::jni;

// SAFETY: android-activity expects this unique Rust ABI export in the cdylib.
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("Murmur")
            .with_max_level(log::LevelFilter::Info),
    );
    jni::install_panic_hook();
    let _platform = jni::init_platform(&app);
    keyring::set_default_credential_builder(Box::new(vault::Builder));
    if let Some(path) = app.internal_data_path() {
        murmur::set_data_path(path);
    }
    if let Some(shared) = jni::shared_platform() {
        murmur::run(
            gpui_kit::Application::with_platform(shared.into_rc()),
            notify,
        );
    } else {
        log::error!("Failed to initialize the Android platform");
    }
}

fn notify() {
    use gpui_mobile::packages::notifications::{Notification, NotificationChannel, show};
    if show(&Notification {
        id: 1,
        title: "Murmur".into(),
        body: "New message".into(),
        channel: NotificationChannel {
            id: "messages".into(),
            name: "Messages".into(),
            ..Default::default()
        },
        payload: None,
    })
    .is_err()
    {
        log::warn!("Failed to post message notification");
    }
}
