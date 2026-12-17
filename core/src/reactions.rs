//! Keep the ten most useful reactions for this account, using `MatterLeast`'s
//! familiarity decay and halving counts before they can grow without bound.
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
struct Use {
    name: String,
    count: u64,
    heat: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "Vec<Use>")]
pub struct Ranking(Vec<Use>);
impl Default for Ranking {
    fn default() -> Self {
        Self(
            ["+1", "fire", "heart"]
                .map(|name| Use {
                    name: name.into(),
                    count: 1,
                    heat: 0.5,
                })
                .into(),
        )
    }
}
impl From<Vec<Use>> for Ranking {
    fn from(entries: Vec<Use>) -> Self {
        let mut ranking = Self(vec![]);
        for mut entry in entries {
            entry.name = entry.name.trim().into();
            if entry.name.is_empty()
                || entry.count == 0
                || !entry.heat.is_finite()
                || entry.heat <= 0.0
            {
                continue;
            }
            entry.heat = entry.heat.min(1.);
            if let Some(other) = ranking.0.iter_mut().find(|v| v.name == entry.name) {
                other.heat = other.heat.max(entry.heat);
                other.count = other.count.max(entry.count);
            } else {
                ranking.0.push(entry);
            }
        }
        ranking.rank();
        if ranking.0.is_empty() {
            Self::default()
        } else {
            ranking
        }
    }
}
impl Ranking {
    pub fn top(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|r| r.name.as_str())
    }
    pub fn forget(&mut self, name: &str) {
        self.0.retain(|entry| entry.name != name);
        if self.0.is_empty() {
            *self = Self::default();
        }
    }
    fn rank(&mut self) {
        while self.0.iter().any(|e| e.count >= 128) {
            for e in &mut self.0 {
                e.count = e.count.div_ceil(2);
            }
        }
        self.0.sort_by(|a, b| {
            b.heat
                .total_cmp(&a.heat)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| a.name.cmp(&b.name))
        });
        self.0.truncate(10);
    }
    pub fn record(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let mut found = false;
        for r in &mut self.0 {
            if r.name == name {
                r.count += 1;
                r.heat = 1.;
                found = true;
            } else {
                let n = u8::try_from(r.count).unwrap_or(127);
                r.heat *= (-0.5 / f64::from(n).sqrt()).exp();
            }
        }
        if !found {
            self.0.push(Use {
                name: name.into(),
                count: 1,
                heat: 1.,
            });
        }
        self.rank();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seeded_per_account_then_ranked_by_familiarity_and_recent_usage() {
        let mut one = Ranking::default();
        let other = one.clone();
        assert_eq!(one.top().collect::<Vec<_>>(), ["+1", "fire", "heart"]);
        for _ in 0..15 {
            one.record("fire");
        }
        one.record("eyes");
        assert_eq!(one.0[1].count, 16);
        one.record(" rocket ");
        assert_eq!(
            one.top().take(3).collect::<Vec<_>>(),
            ["rocket", "fire", "eyes"]
        );
        assert_eq!(other.top().next(), Some("+1"));
        let mut removed = one.clone();
        removed.forget("rocket");
        assert_eq!(removed.top().next(), Some("fire"));
        assert_eq!(one.top().next(), Some("rocket"));
        for k in one.top() {
            removed.forget(k);
        }
        assert_eq!(removed.top().next(), Some("+1"));
        assert!((one.0[2].heat - (-0.5f64).exp()).abs() < 1e-12);
        one.record(" ");
        for i in 0..11 {
            one.record(&format!("emoji_{i}"));
        }
        assert_eq!(one.top().count(), 10);
        assert_eq!(one.top().next(), Some("emoji_10"));
        assert!(!one.top().any(|k| k == "emoji_0"));
    }
    #[test]
    fn restore_merges_and_ages_old_counts() -> serde_json::Result<()> {
        let mut r: Ranking = serde_json::from_str(
            r#"[{"name":"fire","count":4096,"heat":0.8},{"name":"eyes","count":1024,"heat":0.7},{"name":"fire","count":1,"heat":0.6},{"name":"bad","count":1,"heat":0}]"#,
        )?;
        assert_eq!((r.0.len(), r.0[0].count, r.0[1].count), (2, 64, 16));
        for _ in 0..63 {
            r.record("fire");
        }
        assert_eq!(r.0[0].count, 127);
        r.record("fire");
        assert_eq!(r.0[0].count, 64);
        r.record("eyes");
        let copy: Ranking = serde_json::from_slice(&serde_json::to_vec(&r)?)?;
        assert_eq!(r.top().collect::<Vec<_>>(), copy.top().collect::<Vec<_>>());
        for (one, two) in r.0.iter().zip(copy.0.iter()) {
            assert_eq!(one.count, two.count);
            assert!((one.heat - two.heat).abs() < 1e-12);
        }
        let empty: Ranking = serde_json::from_str("[]")?;
        assert_eq!(empty.top().next(), Some("+1"));
        Ok(())
    }
}
