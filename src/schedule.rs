use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub struct Local {
    pub date: u32,
    pub minute: u32,
    pub within_minute: u32,
}
#[derive(Default, Serialize, Deserialize, Debug)]
pub struct Agenda {
    pub date: u32,
    pub entries: Vec<Activity>,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Activity {
    pub name: String,
    pub start: u32,
    pub duration: Option<u32>,
    pub done: bool,
    pub reminder: bool,
    pub notified: bool,
}
pub fn parse_time(input: &str) -> Option<u32> {
    let (h, m) = input.trim().split_once(':')?;
    if h.len() > 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let h = h.parse::<u32>().ok()?;
    let m = m.parse::<u32>().ok()?;
    (h < 24 && m < 60).then_some(60 * h + m)
}
pub fn time(m: u32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

impl Agenda {
    pub fn rollover(&mut self, date: u32) -> bool {
        if self.date == date {
            return false;
        }
        self.entries.clear();
        self.date = date;
        true
    }
    pub fn upsert(&mut self, index: usize, mut entry: Activity, now: u32) {
        entry.notified = entry.start < now;
        if let Some(old) = self.entries.get_mut(index) {
            entry.done = old.done;
            entry.notified |= old.start == entry.start && old.notified;
            *old = entry;
        } else {
            self.entries.push(entry);
        }
        self.entries.sort_by_key(|a| a.start);
    }
    pub fn current(&self, now: u32) -> Option<usize> {
        let index = self.entries.iter().rposition(|a| a.start <= now)?;
        let a = &self.entries[index];
        (!a.done && a.duration.is_none_or(|d| now < a.start + d)).then_some(index)
    }
    pub fn due(&mut self, now: u32) -> impl Iterator<Item = &Activity> {
        self.entries.iter_mut().filter_map(move |a| {
            if a.start > now || a.done || !a.reminder || a.notified {
                return None;
            }
            a.notified = true;
            Some(&*a)
        })
    }
    pub fn wake_in(&self, now: Local, visible: bool) -> u64 {
        let mut next = 1440;
        for a in &self.entries {
            if a.start > now.minute && (visible || (a.reminder && !a.done && !a.notified)) {
                next = next.min(a.start);
            }
            if visible
                && let Some(d) = a.duration
                && a.start + d > now.minute
            {
                next = next.min(a.start + d);
            }
        }
        ((next - now.minute) * 60_000 - now.within_minute) as u64
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn task(start: u32) -> Activity {
        Activity {
            name: "Read".into(),
            start,
            duration: Some(15),
            done: false,
            reminder: true,
            notified: false,
        }
    }
    #[test]
    fn reminder_after_wake_survives_edits_and_clock_rewind() {
        let mut a = Agenda::default();
        a.upsert(0, task(600), 0);
        a.upsert(1, task(500), 0);
        assert_eq!(a.due(499).count(), 0);
        assert_eq!(a.due(650).count(), 2);
        a.upsert(0, task(500), 400);
        assert_eq!(a.due(650).count(), 0);
    }
    #[test]
    fn skips_silent_and_completed_and_resets_at_midnight() {
        let mut a = Agenda::default();
        a.upsert(0, task(600), 0);
        a.upsert(1, task(500), 0);
        a.entries[0].done = true;
        a.entries[1].reminder = false;
        assert_eq!(a.due(650).count(), 0);
        assert_eq!(a.current(610), Some(1));
        assert_eq!(a.current(615), None);
        assert!(a.rollover(20270101));
        assert!(a.entries.is_empty());
        assert!(!a.rollover(20270101));
    }
    #[test]
    fn hidden_wakes_only_for_reminders_or_midnight() {
        let mut a = Agenda::default();
        a.upsert(0, task(600), 500);
        a.entries[0].reminder = false;
        let now = Local {
            date: 20261227,
            minute: 550,
            within_minute: 2500,
        };
        assert_eq!(a.wake_in(now, true), 50 * 60_000 - 2500);
        assert_eq!(a.wake_in(now, false), 890 * 60_000 - 2500);
        a.upsert(1, task(700), 550);
        assert_eq!(a.wake_in(now, false), 150 * 60_000 - 2500);
    }
    #[test]
    fn valid_local_times() {
        assert_eq!(parse_time("9:00"), Some(540));
        for s in ["24:00", "12:60", "1:1", "01:0x", "-1:00"] {
            assert_eq!(parse_time(s), None);
        }
    }
}
