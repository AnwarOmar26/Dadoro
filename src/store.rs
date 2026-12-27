use crate::{
    schedule::Agenda,
    timer::{State, Timer},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Theme {
    pub accent: u32,
    pub dial: bool,
    pub background: bool,
    pub file: Option<PathBuf>,
}
pub fn defaults(light: bool) -> Theme {
    Theme {
        accent: if light { 0xc54d04 } else { 0x9af5c7 },
        dial: light,
        background: !light,
        file: None,
    }
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Data {
    pub timer: Timer,
    pub agenda: Agenda,
    pub light: bool,
    pub themes: [Theme; 2],
    pub mini: bool,
    pub scale: u32,
    pub opacity: u32,
    pub position: Option<(i32, i32)>,
    pub notifications: bool,
    pub sound: bool,
    pub startup: bool,
}
impl Default for Data {
    fn default() -> Self {
        Self {
            timer: Timer::default(),
            agenda: Agenda::default(),
            light: false,
            themes: [defaults(false), defaults(true)],
            mini: true,
            scale: 100,
            opacity: 100,
            position: None,
            notifications: true,
            sound: true,
            startup: false,
        }
    }
}
impl Data {
    pub fn theme(&self) -> &Theme {
        &self.themes[self.light as usize]
    }
    pub fn theme_mut(&mut self) -> &mut Theme {
        &mut self.themes[self.light as usize]
    }
    fn valid(&self) -> bool {
        (80..=150).contains(&self.scale)
            && (40..=100).contains(&self.opacity)
            && self.timer.minutes.iter().all(|v| (1..=99).contains(v))
            && !matches!(self.timer.state,State::Paused(t) if t==0 || t>self.timer.total())
            && self.themes.iter().all(|t| t.accent <= 0xffffff)
            && self
                .agenda
                .entries
                .iter()
                .all(|a| a.start < 1440 && a.duration.is_none_or(|v| (1..=1440).contains(&v)))
    }
}
pub struct Store(pub PathBuf);
impl Store {
    pub fn load(&self) -> io::Result<(Data, bool)> {
        fs::create_dir_all(&self.0)?;
        let path = self.0.join("state.json");
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Data::default(), false)),
            Err(e) => return Err(e),
        };
        if let Ok(mut d) = serde_json::from_slice::<Data>(&bytes)
            && d.valid()
        {
            d.agenda.entries.sort_by_key(|a| a.start);
            return Ok((d, false));
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        fs::rename(path, self.0.join(format!("state-damaged-{stamp}.json")))?;
        Ok((Data::default(), true))
    }
    pub fn save(&self, data: &Data) -> io::Result<()> {
        let tmp = self.0.join("state.tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(data)?)?;
        f.sync_all()?;
        drop(f);
        // Rust uses MoveFileExW with replacement on Windows. Both paths share a volume.
        fs::rename(tmp, self.0.join("state.json"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_roundtrip_and_corruption_preserved() {
        let s = Store(std::env::temp_dir().join(format!(
                "dadoro-test-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            )));
        let (mut d, _) = s.load().unwrap();
        d.theme_mut().accent = 0xffaaaa;
        d.light = true;
        d.opacity = 75;
        assert!(d.theme().dial);
        s.save(&d).unwrap();
        let (mut d, damaged) = s.load().unwrap();
        assert!(!damaged && d.light);
        assert_eq!(d.opacity, 75);
        d.light = false;
        assert_eq!(d.theme().accent, 0xffaaaa);
        s.save(&d).unwrap();
        fs::write(s.0.join("state.json"), b"{broken").unwrap();
        assert!(s.load().unwrap().1);
        assert_eq!(
            fs::read(fs::read_dir(&s.0).unwrap().next().unwrap().unwrap().path()).unwrap(),
            b"{broken"
        );
        fs::remove_dir_all(&s.0).unwrap();
    }
}
