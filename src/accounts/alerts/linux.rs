//! GPUI's current XDG implementation cannot retract delivered alerts. Use
//! its underlying notify-rust crate so a read, removal or logout can close
//! the original handle while the action listener is still waiting.
use super::{Accounts, Action};
use async_channel::Sender;
use gpui_kit::Context;
use murmur_core::alerts::Banner;
use notify_rust::{Hint, Notification, NotificationResponse};

pub(super) fn deliver(
    id: u64,
    banner: Banner,
    feedback: Sender<(u64, Action)>,
    cx: &Context<Accounts>,
) -> Sender<()> {
    let (cancel, done) = async_channel::bounded(1);
    cx.background_executor()
        .spawn(async move {
            let mut notification = Notification::new();
            notification
                .appname("Murmur")
                .icon("mail-message-new")
                .summary(&banner.title)
                .body(&quick_xml::escape::partial_escape(banner.body.as_str()))
                .action("default", "Open")
                .action("read", "Mark as read")
                .hint(Hint::DesktopEntry("io.github.ripopov.Murmur".into()))
                .hint(Hint::Category("im.received".into()))
                .hint(Hint::SuppressSound(banner.sound.is_none()));
            if banner.sound.is_some() {
                notification.sound_name("message-new-instant");
            }
            let Ok(handle) = notification.show_async().await else {
                let _ = feedback.try_send((id, Action::Closed));
                return;
            };
            let mut action = Action::Closed;
            futures_lite::future::or(
                handle.wait_for_action_async(|response| {
                    action = match response {
                        NotificationResponse::Default => Action::from_id(None),
                        NotificationResponse::Action(name) => Action::from_id(Some(name)),
                        _ => Action::Closed,
                    };
                }),
                async {
                    let _ = done.recv().await;
                },
            )
            .await;
            if action != Action::Closed || done.is_closed() {
                handle.close_async().await;
            }
            let _ = feedback.try_send((id, action));
        })
        .detach();
    cancel
}
