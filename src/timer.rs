use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub ticks: u64,
    pub utc: u64,
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq)]
pub enum Mode {
    #[default]
    Focus,
    Break,
}

impl Mode {
    pub fn next(self) -> Self {
        match self {
            Self::Focus => Self::Break,
            Self::Break => Self::Focus,
        }
    }
}

#[derive(Default, Serialize, Deserialize, Debug, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Running {
        utc_end: u64,
        #[serde(skip)]
        end: u64,
    },
    Paused(u64),
    Finished,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Timer {
    pub mode: Mode,
    pub minutes: [u32; 2],
    pub state: State,
    pub activity: String,
}
impl Default for Timer {
    fn default() -> Self {
        Self {
            mode: Mode::Focus,
            minutes: [25, 5],
            state: State::Idle,
            activity: String::new(),
        }
    }
}
impl Timer {
    pub fn total(&self) -> u64 {
        self.minutes[self.mode as usize] as u64 * 60_000
    }
    pub fn running(&self) -> bool {
        matches!(self.state, State::Running { .. })
    }
    pub fn active(&self) -> bool {
        self.running() || matches!(self.state, State::Paused(_))
    }
    pub fn remaining(&self, now: Now) -> u64 {
        match self.state {
            State::Idle => self.total(),
            State::Paused(left) => left,
            State::Running { end, .. } => end.saturating_sub(now.ticks),
            State::Finished => 0,
        }
    }
    fn run(&mut self, now: Now, left: u64) {
        self.state = State::Running {
            utc_end: now.utc.saturating_add(left),
            end: now.ticks.saturating_add(left),
        };
    }
    pub fn recover(&mut self, now: Now) {
        if let State::Running { utc_end, .. } = self.state {
            self.run(now, utc_end.saturating_sub(now.utc).min(self.total()));
        }
    }
    pub fn rebase(&mut self, now: Now) {
        if self.running() {
            self.run(now, self.remaining(now))
        }
    }
    pub fn toggle(&mut self, now: Now) {
        if self.running() {
            let left = self.remaining(now);
            if left > 0 {
                self.state = State::Paused(left);
            }
        } else {
            if self.state == State::Finished {
                self.reset(self.mode.next());
            }
            self.run(now, self.remaining(now));
        }
    }
    pub fn reset(&mut self, mode: Mode) {
        self.mode = mode;
        self.state = State::Idle;
        self.activity.clear();
    }
    pub fn finish_if_due(&mut self, now: Now) -> bool {
        if self.running() && self.remaining(now) == 0 {
            self.state = State::Finished;
            return true;
        }
        false
    }
    pub fn wake_in(&self, now: Now, visible: bool) -> Option<u64> {
        self.running().then(|| {
            let left = self.remaining(now);
            if visible {
                left.saturating_sub(1) % 1000 + 1
            } else {
                left
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(ms: u64) -> Now {
        Now {
            ticks: ms,
            utc: 100_000_000 + ms,
        }
    }
    #[test]
    fn exact_progress_and_digit_boundaries() {
        let mut t = Timer::default();
        t.toggle(at(0));
        let left = t.remaining(at(378_000));
        assert_eq!(left, 1_122_000);
        assert_eq!(1000 * (t.total() - left) / t.total(), 252);
        assert_eq!(t.remaining(at(900_999)).div_ceil(1000), 600);
        assert_eq!(t.remaining(at(901_000)).div_ceil(1000), 599);
        assert_eq!(t.wake_in(at(901_000), false), Some(599_000));
    }
    #[test]
    fn delayed_ticks_and_subsecond_pause_preserve_deadline() {
        let mut t = Timer::default();
        t.toggle(at(100));
        assert_eq!(t.wake_in(at(1655), true), Some(445));
        t.toggle(at(1655));
        assert_eq!(t.remaining(at(4000)), 1_498_445);
        t.toggle(at(5000));
        assert_eq!(t.wake_in(at(6445), false), Some(1_497_000));
        t.reset(Mode::Break);
        assert_eq!(t.remaining(at(9000)), 300_000);
        assert!(!t.active());
    }
    #[test]
    fn sleep_completes_once_and_waits_for_input() {
        let mut t = Timer::default();
        t.toggle(at(0));
        assert!(t.finish_if_due(at(3_600_000)));
        assert!(!t.finish_if_due(at(3_601_000)));
        assert_eq!(t.state, State::Finished);
        t.toggle(at(4_000_000));
        assert_eq!(t.mode, Mode::Break);
        assert!(t.running());
    }
    #[test]
    fn clock_jump_preserves_session_and_updates_recovery() {
        let mut t = Timer::default();
        t.toggle(at(0));
        let now = Now {
            ticks: 60_000,
            utc: 1_000_000,
        };
        t.rebase(now);
        assert_eq!(t.remaining(now), 1_440_000);
        let mut restored: Timer = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        let restart = Now {
            ticks: 0,
            utc: 1_120_000,
        };
        restored.recover(restart);
        assert_eq!(restored.remaining(restart), 1_320_000);
    }
}
