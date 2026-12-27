use crate::{
    App, Result,
    schedule::{Activity, parse_time, time},
    store,
    timer::{Mode, State},
    view,
    windows::{self, local, now},
};
use slint::ComponentHandle;

impl App {
    pub fn row(&mut self, msg: &str, index: i32) {
        self.check_due();
        let Some(ui) = &self.main else { return };
        let minute = local().minute;
        let entry = self.data.agenda.entries.get_mut(index as usize);
        if msg == "edit" {
            ui.set_index(index);
            ui.set_warning("".into());
            if let Some(a) = entry {
                ui.set_task_name(a.name.as_str().into());
                ui.set_task_time(time(a.start).into());
                ui.set_length(a.duration.map(|v| v.to_string()).unwrap_or_default().into());
                ui.set_remind(a.reminder);
                ui.set_panel("Edit activity".into());
            } else {
                ui.set_task_name("".into());
                ui.set_task_time(time((minute + 1).min(1439)).into());
                ui.set_length("".into());
                ui.set_remind(true);
                ui.set_panel("New activity".into());
            }
        } else if let Some(a) = entry {
            if msg == "done" {
                a.done = !a.done;
            } else {
                a.reminder = !a.reminder;
            }
            if a.start <= minute {
                a.notified = true;
            }
            self.save();
            view::agenda(ui, &self.data);
        }
        self.refresh();
    }
    fn update_task(&mut self, msg: &str) -> Result<()> {
        let Some(ui) = &self.main else { return Ok(()) };
        let index = ui.get_index() as usize;
        if msg == "delete" {
            if index < self.data.agenda.entries.len() {
                self.data.agenda.entries.remove(index);
            }
        } else {
            let name = ui.get_task_name().trim().to_owned();
            if name.is_empty() || name.chars().count() > 180 {
                return Err("Enter an activity name of 1–180 characters.".into());
            }
            let start =
                parse_time(&ui.get_task_time()).ok_or("Use a 24-hour time, for example 09:15.")?;
            let length = ui.get_length();
            let duration = if length.trim().is_empty() {
                None
            } else {
                Some(
                    length
                        .trim()
                        .parse::<u32>()
                        .ok()
                        .filter(|v| (1..=1440).contains(v))
                        .ok_or("Enter 1–1440 minutes or leave the duration blank.")?,
                )
            };
            if msg == "task-focus" {
                if self.data.timer.active() {
                    return Err("Reset the current session first.".into());
                }
                self.data.timer.reset(Mode::Focus);
                self.data.timer.activity.clone_from(&name);
                self.data.timer.toggle(now());
            }
            self.data.agenda.upsert(
                index,
                Activity {
                    name,
                    start,
                    duration,
                    reminder: ui.get_remind(),
                    done: false,
                    notified: false,
                },
                local().minute,
            );
        }
        ui.set_panel("Today".into());
        view::agenda(ui, &self.data);
        self.check_due();
        Ok(())
    }
    fn preference(&mut self, msg: &str) -> Result<()> {
        let Some(ui) = &self.main else { return Ok(()) };
        let d = &mut self.data;
        match msg {
            "light" | "dark" => d.light = msg == "light",
            "defaults" => *d.theme_mut() = store::defaults(d.light),
            "dial" => d.theme_mut().dial = !d.theme().dial,
            "background" => d.theme_mut().background = !d.theme().background,
            "clear-image" => {
                d.theme_mut().file = None;
                d.theme_mut().background = !d.light;
            }
            "mini" => d.mini = !d.mini,
            "notifications" => d.notifications = !d.notifications,
            "sound" => d.sound = !d.sound,
            "startup" => {
                if self.bench {
                    return Err("Startup is disabled during benchmarking.".into());
                }
                windows::set_startup(!d.startup)?;
                d.startup = !d.startup;
            }
            "smaller" => d.scale = (d.scale - 10).max(80),
            "larger" => d.scale = (d.scale + 10).min(150),
            "dimmer" => d.opacity = (d.opacity - 10).max(40),
            "brighter" => d.opacity = (d.opacity + 10).min(100),
            "hex" => {
                let input = ui.get_hex();
                let raw = input.trim().strip_prefix('#').unwrap_or(input.trim());
                if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("Enter six HEX digits, for example #46B893.".into());
                }
                d.theme_mut().accent = u32::from_str_radix(raw, 16)?;
            }
            "color0" | "color1" | "color2" | "color3" => {
                d.theme_mut().accent = view::palette(d.light)[(msg.as_bytes()[5] - b'0') as usize]
            }
            _ => return Ok(()),
        }
        view::preferences(
            ui,
            d,
            matches!(
                msg,
                "dark" | "light" | "defaults" | "clear-image" | "background"
            ),
        );
        Ok(())
    }
    pub fn command(&mut self, msg: &str) -> Result<()> {
        match msg {
            "tick" => return Ok(()),
            "open" | "settings" => {
                self.show_main()?;
                if msg == "settings"
                    && let Some(ui) = &self.main
                {
                    ui.set_panel("Appearance".into());
                    ui.set_warning("".into());
                }
                return Ok(());
            }
            "close" => {
                if !self.shell.available() {
                    self.shell.add();
                    if !self.shell.available() {
                        return self.command("quit");
                    }
                }
                if self.main.is_some() {
                    self.hide_main();
                    if self.data.mini && self.data.timer.running() {
                        self.show_mini()?;
                    }
                }
                return Ok(());
            }
            "hide" => {
                self.hide_mini();
                return Ok(());
            }
            "mini-toggle" => {
                if self.mini.is_some() {
                    self.hide_mini();
                } else {
                    self.show_mini()?;
                }
                return Ok(());
            }
            "pass" => {
                self.pass = !self.pass;
                if let Some(ui) = &self.mini {
                    windows::setup_mini(ui.window(), self.data.opacity, self.pass);
                    self.place(false);
                }
                return Ok(());
            }
            "displays" => {
                self.place(false);
                return Ok(());
            }
            "clock" => {
                if !self.data.timer.running() {
                    return Ok(());
                }
                self.data.timer.rebase(now());
            }
            "restore-icon" => {
                self.shell.add();
                if !self.shell.available() {
                    self.show_main()?;
                    self.warn("Tray unavailable. Closing Dadoro will quit.");
                }
                return Ok(());
            }
            "quit" => {
                self.hide_mini();
                self.hide_main();
                slint::quit_event_loop()?;
                return Ok(());
            }
            "maximize" => {
                if let Some(ui) = &self.main {
                    ui.window().set_maximized(!ui.window().is_maximized());
                }
                return Ok(());
            }
            "toggle" => self.data.timer.toggle(now()),
            "reset" | "focus" | "break" => {
                let t = &mut self.data.timer;
                let mode = match msg {
                    "break" => Mode::Break,
                    "focus" => Mode::Focus,
                    _ => t.mode,
                };
                if mode == t.mode && msg != "reset" {
                    return Ok(());
                }
                t.reset(mode);
                if let Some(ui) = &self.main
                    && ui.get_panel() == "Timer duration"
                {
                    ui.set_panel("Today".into());
                }
            }
            "sample" if self.bench => {
                let sample = self.store.0.join("fixture.json");
                self.data.agenda.entries = serde_json::from_slice(&std::fs::read(sample)?)?;
                self.data.timer.state = State::Paused(1_122_000);
                if let Some(ui) = &self.main {
                    view::agenda(ui, &self.data);
                }
            }
            "expire" if self.bench => {
                self.data.timer.state = State::Paused(1100);
                self.data.timer.toggle(now());
            }
            "edit-sample" if self.bench => {
                self.row("edit", 0);
                return Ok(());
            }
            _ => {
                let Some(ui) = &self.main else { return Ok(()) };
                ui.set_warning("".into());
                match msg {
                    "back" => {
                        ui.set_panel("Today".into());
                        return Ok(());
                    }
                    "duration" => {
                        ui.set_length((self.data.timer.total() / 60_000).to_string().into());
                        ui.set_panel("Timer duration".into());
                        return Ok(());
                    }
                    "apply" => {
                        let minutes = ui
                            .get_length()
                            .trim()
                            .parse::<u32>()
                            .ok()
                            .filter(|v| (1..=99).contains(v))
                            .ok_or("Enter a whole number from 1 to 99.")?;
                        let t = &mut self.data.timer;
                        t.minutes[t.mode as usize] = minutes;
                        t.reset(t.mode);
                        ui.set_panel("Today".into());
                    }
                    "delete" | "save" | "task-focus" => self.update_task(msg)?,
                    _ => self.preference(msg)?,
                }
            }
        }
        self.save();
        Ok(())
    }
}
