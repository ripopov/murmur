//! Ephemeral WebSocket actions and the timers behind typing and presence.
//! The queue belongs to one open socket. Never replay a keystroke on reconnect.
use crate::{Capabilities, Feature, Result, Session, quote::safe_id, response};
use async_channel::{Receiver, Sender};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

const MINUTE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
pub struct Policy {
    pub interval: Duration,
    pub max_members: u64,
}
impl Policy {
    pub(crate) fn parse(config: &Value) -> Self {
        let number = |key: &str| {
            config[key]
                .as_u64()
                .or_else(|| config[key].as_str()?.parse().ok())
        };
        Self {
            interval: Duration::from_millis(
                number("TimeBetweenUserTypingUpdatesMilliseconds")
                    .filter(|&n| n >= 1000)
                    .unwrap_or(5000)
                    .min(600_000),
            ),
            max_members: number("MaxNotificationsPerChannel")
                .filter(|&n| n > 0)
                .unwrap_or(1000),
        }
    }
    fn lifetime(self) -> Duration {
        (self.interval + Duration::from_millis(1800)).max(Duration::from_secs(5))
    }
}
#[derive(Clone, PartialEq, Eq)]
pub struct Writer {
    pub channel: String,
    pub root: String,
    pub user: String,
}
impl Writer {
    pub(crate) fn parse(v: &Value, me: &str) -> Option<Self> {
        let data = &v["data"];
        let channel = v["broadcast"]["channel_id"].as_str()?;
        let root = data["parent_id"].as_str().unwrap_or_default();
        let user = data["user_id"].as_str()?;
        (user != me && safe_id(user) && safe_id(channel) && (root.is_empty() || safe_id(root)))
            .then(|| Self {
                channel: channel.into(),
                root: root.into(),
                user: user.into(),
            })
    }
    fn matches(&self, channel: &str, root: &str) -> bool {
        self.channel == channel && self.root == root
    }
}
#[derive(Default)]
pub struct Writers(Vec<(Writer, Instant)>);
impl Writers {
    pub fn observe(&mut self, writer: Writer, now: Instant, policy: Policy) -> bool {
        let expiry = now + policy.lifetime();
        if let Some((_, end)) = self.0.iter_mut().find(|(w, _)| *w == writer) {
            *end = expiry;
            return false;
        }
        self.0.push((writer, expiry));
        true
    }
    pub fn posted(&mut self, channel: &str, root: &str, user: &str) {
        self.0
            .retain(|(w, _)| !w.matches(channel, root) || w.user != user);
    }
    pub fn clear(&mut self, channel: &str, root: &str) {
        self.0.retain(|(w, _)| !w.matches(channel, root));
    }
    pub fn expire(&mut self, now: Instant) {
        self.0.retain(|(_, end)| *end > now);
    }
    #[must_use]
    pub fn next_expiry(&self) -> Option<Instant> {
        self.0.iter().map(|(_, at)| *at).min()
    }
    pub fn users<'a>(
        &'a self,
        channel: &'a str,
        root: &'a str,
        now: Instant,
    ) -> impl Iterator<Item = &'a str> {
        self.0
            .iter()
            .filter(move |(w, end)| *end > now && w.matches(channel, root))
            .map(|(w, _)| w.user.as_str())
    }
}

enum Action {
    Active,
    Typing(String, String),
}
struct Packet(Instant, Action);
pub struct Output(Sender<Packet>);
pub(crate) struct Pipe {
    queue: Receiver<Packet>,
    sequence: u64,
}
impl Pipe {
    pub fn open() -> (Output, Self) {
        let (sender, queue) = async_channel::bounded(12);
        (Output(sender), Self { queue, sequence: 1 })
    }
    pub fn ping(&mut self) -> (u64, String) {
        self.sequence = self.sequence.saturating_add(1);
        (
            self.sequence,
            json!({"seq":self.sequence,"action":"ping"}).to_string(),
        )
    }
    pub fn drain(&mut self, now: Instant) -> Vec<String> {
        let mut frames = Vec::new();
        while let Ok(Packet(at, action)) = self.queue.try_recv() {
            if now.saturating_duration_since(at) > Duration::from_secs(2) {
                continue;
            }
            let (action, data) = match action {
                Action::Active => (
                    "user_update_active_status",
                    json!({"user_is_active":true,"manual":false}),
                ),
                Action::Typing(channel, root) => (
                    "user_typing",
                    json!({"channel_id":channel,"parent_id":root}),
                ),
            };
            self.sequence = self.sequence.saturating_add(1);
            frames.push(json!({"seq":self.sequence,"action":action,"data":data}).to_string());
        }
        frames
    }
}
#[derive(Default)]
pub struct Publisher {
    output: Option<Output>,
    reported: Option<Instant>,
    input: Option<Instant>,
    sent: Vec<(String, String, Instant)>,
}
impl Publisher {
    pub fn connect(&mut self, output: Option<Output>, now: Instant) {
        self.output = output;
        self.sent.clear();
        self.reported = None;
        self.poll(now);
    }
    fn enqueue(&self, now: Instant, action: Action) -> bool {
        self.output
            .as_ref()
            .is_some_and(|o| o.0.try_send(Packet(now, action)).is_ok())
    }
    /// Only call after a real input event, or with a measured native idle time.
    pub fn record(&mut self, now: Instant, idle: Duration) {
        if self.input.is_some_and(|t| t > now) || self.reported.is_some_and(|t| t > now) {
            self.input = None;
            self.reported = None;
        }
        if let Some(last) = now.checked_sub(idle)
            && self.input.is_none_or(|i| i < last)
        {
            if self
                .input
                .is_none_or(|i| last.saturating_duration_since(i) >= MINUTE)
            {
                self.reported = None;
            }
            self.input = Some(last);
        }
        self.poll(now);
    }
    pub fn poll(&mut self, now: Instant) {
        if self
            .input
            .is_none_or(|t| now.saturating_duration_since(t) >= MINUTE)
        {
            self.reported = None;
            return;
        }
        if self
            .reported
            .is_none_or(|t| now.saturating_duration_since(t) >= MINUTE)
            && self.enqueue(now, Action::Active)
        {
            self.reported = Some(now);
        }
    }
    pub fn typing(
        &mut self,
        channel: &str,
        root: &str,
        members: Option<u64>,
        config: &Capabilities,
        now: Instant,
    ) {
        if !config.enabled(Feature::Typing)
            || !safe_id(channel)
            || (!root.is_empty() && !safe_id(root))
            || members.is_some_and(|n| n >= config.typing.max_members)
        {
            return;
        }
        self.sent
            .retain(|(_, _, t)| now.saturating_duration_since(*t) < config.typing.interval);
        if !self.sent.iter().any(|(c, r, _)| c == channel && r == root)
            && self.enqueue(now, Action::Typing(channel.into(), root.into()))
        {
            self.sent.push((channel.into(), root.into(), now));
        }
    }
}
impl Session {
    pub(crate) fn member_count(&self, room: &str) -> Result<u64> {
        if !safe_id(room) {
            return Err("Invalid channel");
        }
        let stats = response(self.get(&format!("channels/{room}/stats")))?;
        stats["member_count"]
            .as_u64()
            .ok_or("Member count unavailable")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Test;

    fn writer(user: &str, root: &str) -> Writer {
        Writer {
            user: user.into(),
            channel: "room".into(),
            root: root.into(),
        }
    }
    #[test]
    fn track_refresh_post_and_expire_per_context() {
        let mut list = Writers::default();
        let now = Instant::now();
        let policy = Policy::parse(&Value::Null);
        let later = now + Duration::from_secs(3);
        assert!(list.observe(writer("Ada", ""), now, policy));
        assert!(list.observe(writer("Leo", ""), now, policy));
        assert!(list.observe(writer("Ada", "root"), now, policy));
        assert!(!list.observe(writer("Ada", ""), later, policy));
        assert_eq!(
            list.users("room", "", later).collect::<Vec<_>>(),
            ["Ada", "Leo"]
        );
        list.posted("room", "root", "Ada");
        assert_eq!(list.users("room", "root", later).count(), 0);
        let end = now + policy.lifetime();
        assert_eq!(list.next_expiry(), Some(end));
        list.expire(end);
        assert_eq!(list.users("room", "", end).collect::<Vec<_>>(), ["Ada"]);
        assert_eq!(list.next_expiry(), Some(later + policy.lifetime()));
        list.clear("room", "");
        assert!(list.next_expiry().is_none());
    }
    #[test]
    fn fresh_input_and_reconnect_respect_presence_policy() -> Test {
        let now = Instant::now();
        let (output, mut pipe) = Pipe::open();
        let mut p = Publisher::default();
        p.connect(Some(output), now);
        assert_eq!(pipe.drain(now), Vec::<String>::new());
        p.record(now, Duration::ZERO);
        p.record(now + Duration::from_millis(100), Duration::ZERO);
        let frames = pipe.drain(now);
        assert_eq!(frames.len(), 1);
        assert_eq!(
            serde_json::from_str::<Value>(&frames[0])?,
            json!({"seq":2,"action":"user_update_active_status","data":{"manual":false,"user_is_active":true}})
        );
        p.poll(now + Duration::from_secs(59));
        assert_eq!(pipe.drain(now), Vec::<String>::new());
        p.poll(now + MINUTE);
        assert_eq!(pipe.drain(now + MINUTE).len(), 1);
        let idle = now + MINUTE + Duration::from_secs(2);
        p.record(idle, MINUTE);
        assert_eq!(pipe.drain(idle), Vec::<String>::new());
        p.record(idle, Duration::ZERO);
        assert_eq!(pipe.drain(idle).len(), 1);
        p.connect(None, idle);
        p.record(idle, Duration::ZERO);
        assert_eq!(pipe.drain(idle), Vec::<String>::new());
        let (other, mut fresh) = Pipe::open();
        p.connect(Some(other), idle);
        assert_eq!(fresh.drain(idle).len(), 1);
        Ok(())
    }
    #[test]
    fn monotonic_jump_resets_presence_deadline() {
        let now = Instant::now();
        let (output, mut pipe) = Pipe::open();
        let mut p = Publisher::default();
        p.connect(Some(output), now);
        p.record(now + Duration::from_secs(10), Duration::ZERO);
        p.record(now, Duration::ZERO);
        assert_eq!(pipe.drain(now).len(), 2);
    }
    #[test]
    fn send_scoped_and_rate_limited_typing() -> Test {
        let mut p = Publisher::default();
        let (output, mut pipe) = Pipe::open();
        let now = Instant::now();
        let config = Capabilities::parse(
            &json!({
            "TimeBetweenUserTypingUpdatesMilliseconds":"3100","MaxNotificationsPerChannel":12}),
            "",
        );
        assert_eq!(config.typing.lifetime(), Duration::from_secs(5));
        p.connect(Some(output), now);
        p.typing(
            "c",
            "",
            None,
            &Capabilities::parse(&json!({"EnableUserTypingMessages":false}), ""),
            now,
        );
        p.typing("c", "", Some(12), &config, now);
        p.typing("bad id", "", None, &config, now);
        assert_eq!(pipe.drain(now), Vec::<String>::new());
        p.typing("c", "", Some(11), &config, now);
        p.typing("c", "", None, &config, now);
        p.typing("c", "p", None, &config, now);
        let frames = pipe.drain(now);
        assert_eq!(frames.len(), 2);
        assert_eq!(
            serde_json::from_str::<Value>(&frames[1])?,
            json!({"action":"user_typing","seq":3,"data":{"channel_id":"c","parent_id":"p"}})
        );
        let next = now + config.typing.interval;
        p.typing("c", "", None, &config, next);
        assert_eq!(pipe.drain(next).len(), 1);
        p.typing("c", "late", None, &config, next);
        assert_eq!(
            pipe.drain(next + Duration::from_secs(3)),
            Vec::<String>::new()
        );
        Ok(())
    }
    #[test]
    fn ignore_self_and_spoofed_contexts() {
        let event = json!({"broadcast":{"channel_id":"room"},"data":{"user_id":"Ada","parent_id":"thread"}});
        assert!(Writer::parse(&event, "Leo") == Some(writer("Ada", "thread")));
        assert!(Writer::parse(&event, "Ada").is_none());
        assert!(Writer::parse(&json!({"data":{"user_id":"Ada"}}), "Leo").is_none());
    }
}
