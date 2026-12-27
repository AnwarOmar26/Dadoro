#![windows_subsystem = "windows"]
mod actions;
mod schedule;
mod store;
mod timer;
mod view;
mod windows;
slint::include_modules!();

use slint::{
    CloseRequestResponse, ComponentHandle, TimerMode,
    winit_030::{
        EventResult, WinitWindowAccessor,
        winit::{
            event::{ElementState, MouseButton, WindowEvent},
            platform::windows::WindowAttributesExtWindows,
        },
    },
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    time::Duration,
};
use store::{Data, Store};
use windows::{local, now};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct App {
    shell: windows::Shell,
    store: Store,
    data: Data,
    main: Option<Main>,
    mini: Option<Mini>,
    wake: slint::Timer,
    collapse: slint::Timer,
    pass: bool,
    drag: Option<(i32, i32)>,
    last_minute: Option<u32>,
    bench: bool,
}
thread_local! {
    static APP:RefCell<Option<App>>=const{RefCell::new(None)};
    static SMALL:Cell<bool>=const{Cell::new(false)};
}
fn dispatch(f: impl FnOnce(&mut App)) {
    APP.with_borrow_mut(|app| {
        if let Some(app) = app {
            f(app);
        }
    });
}
fn queue(msg: &'static str) {
    let _ = slint::invoke_from_event_loop(move || dispatch(|a| a.handle(msg)));
}
fn handle_ui(msg: slint::SharedString) {
    let _ = slint::invoke_from_event_loop(move || {
        // A native file picker runs a nested message loop. Never hold the controller
        // borrow across it, so a timer or a tray callback can still run.
        let picker = APP.with_borrow(|slot| {
            let app = slot.as_ref()?;
            let theme = app.data.theme();
            let wants_image = msg == "image"
                || (msg == "background"
                    && app.data.light
                    && theme.file.is_none()
                    && !theme.background);
            wants_image
                .then(|| app.main.as_ref().map(|ui| (ui.as_weak(), app.data.light)))
                .flatten()
        });
        if let Some((weak, light)) = picker {
            if let Some(ui) = weak.upgrade()
                && let Some(path) = windows::choose(ui.window())
            {
                dispatch(|app| {
                    if app.data.light != light {
                        return;
                    }
                    match view::image(Some(&path)) {
                        Ok(pic) => {
                            ui.set_warning("".into());
                            ui.set_picture(pic);
                            app.data.theme_mut().file = Some(path);
                            app.data.theme_mut().background = true;
                            view::preferences(&ui, &app.data, false);
                            app.save();
                        }
                        Err(_) => app.warn("Choose a smaller, valid PNG or JPEG."),
                    }
                    app.handle("tick");
                });
            }
        } else {
            dispatch(|a| a.handle(&msg));
        }
    });
}
impl App {
    fn save(&self) {
        if let Err(e) = self.store.save(&self.data) {
            self.warn(&format!("Could not save changes: {e}"));
        }
    }
    fn warn(&self, s: &str) {
        if let Some(ui) = &self.main {
            ui.set_warning(s.into());
        } else {
            self.shell.notify(s);
        }
    }
    fn show_main(&mut self) -> Result<()> {
        self.hide_mini();
        if self.main.is_none() {
            let ui = Main::new()?;
            ui.on_action(handle_ui);
            ui.on_task_action(|action, index| {
                let _ = slint::invoke_from_event_loop(move || dispatch(|a| a.row(&action, index)));
            });
            let weak = ui.as_weak();
            ui.on_drag(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.window().with_winit_window(|w| {
                        let _ = w.drag_window();
                    });
                }
            });
            ui.window().on_close_requested(|| {
                queue("close");
                CloseRequestResponse::KeepWindowShown
            });
            ui.window().on_winit_window_event(|win, event| {
                match event {
                    WindowEvent::KeyboardInput { event, .. }
                        if event.state == ElementState::Pressed
                            && event.logical_key
                                == slint::winit_030::winit::keyboard::Key::Named(
                                    slint::winit_030::winit::keyboard::NamedKey::Escape,
                                ) =>
                    {
                        queue("back")
                    }
                    WindowEvent::Resized(_) if win.is_minimized() => queue("close"),
                    _ => {}
                }
                EventResult::Propagate
            });
            view::preferences(&ui, &self.data, true);
            view::agenda(&ui, &self.data);
            view::countdown(Some(&ui), None, &self.data, now());
            ui.show()?;
            let area = windows::work_area(windows::cursor());
            let size = ui.window().size();
            let w = size.width.min((area.right - area.left).max(1) as u32);
            let h = size.height.min((area.bottom - area.top).max(1) as u32);
            if !self.bench && (w < size.width || h < size.height) {
                ui.window().set_size(slint::PhysicalSize::new(w, h));
                ui.window().set_position(slint::PhysicalPosition::new(
                    area.left + (area.right - area.left - w as i32) / 2,
                    area.top + (area.bottom - area.top - h as i32) / 2,
                ));
            }
            self.main = Some(ui);
        }
        if let Some(ui) = &self.main {
            windows::activate(ui.window());
        }
        Ok(())
    }
    fn hide_main(&mut self) {
        if let Some(ui) = self.main.take() {
            let _ = ui.hide();
        }
    }
    fn hide_mini(&mut self) {
        self.collapse.stop();
        self.drag = None;
        if let Some(ui) = self.mini.take() {
            let _ = ui.hide();
        }
    }
    fn show_mini(&mut self) -> Result<()> {
        self.hide_main();
        SMALL.set(true);
        let result = self.create_mini();
        SMALL.set(false);
        result
    }
    fn create_mini(&mut self) -> Result<()> {
        let ui = Mini::new()?;
        view::style(ui.global::<Style>(), &self.data);
        ui.set_zoom(self.data.scale as f32 / 100.);
        view::countdown(None, Some(&ui), &self.data, now());
        ui.on_action(handle_ui);
        ui.window().on_close_requested(|| {
            queue("hide");
            CloseRequestResponse::KeepWindowShown
        });
        ui.window().on_winit_window_event(|_, e| {
            match e {
                WindowEvent::CursorEntered { .. } => queue("expand"),
                WindowEvent::CursorLeft { .. } => queue("leave"),
                WindowEvent::MouseInput {
                    button: MouseButton::Left,
                    state,
                    ..
                } => queue(if *state == ElementState::Pressed {
                    "press"
                } else {
                    "release"
                }),
                WindowEvent::CursorMoved { .. } => queue("move"),
                WindowEvent::ScaleFactorChanged { .. } => queue("resize"),
                _ => {}
            }
            EventResult::Propagate
        });
        ui.show()?;
        windows::setup_mini(ui.window(), self.data.opacity, self.pass);
        self.mini = Some(ui);
        self.place(false);
        Ok(())
    }
    fn place(&mut self, expanded: bool) {
        if let Some(ui) = &self.mini {
            let pos = self.data.position;
            let area = windows::work_area(pos.unwrap_or_else(windows::cursor));
            let scale = ui.window().scale_factor() as f64 * ui.get_zoom() as f64;
            let p = windows::placement(area, pos, scale, expanded);
            ui.set_left(p.left);
            ui.set_expanded(expanded);
            self.data.position = Some(p.anchor);
            windows::place(ui.window(), &p);
        }
    }
    fn pointer(&mut self, msg: &str) {
        let Some(ui) = &self.mini else { return };
        let (x, y) = windows::cursor();
        let (ax, ay) = self.data.position.unwrap_or_default();
        let scale = ui.window().scale_factor() * ui.get_zoom();
        match msg {
            "expand" if !self.pass => {
                self.collapse.stop();
                if !ui.get_expanded() {
                    self.place(true);
                }
            }
            "leave" if self.drag.is_none() => {
                self.collapse
                    .start(TimerMode::SingleShot, Duration::from_millis(100), || {
                        queue("collapse")
                    })
            }
            "collapse" if self.drag.is_none() => self.place(false),
            "resize" => self.place(ui.get_expanded()),
            "press" if x >= ax && x < ax + (130. * scale).round() as i32 => {
                self.drag = Some((x - ax, y - ay))
            }
            "move" if let Some((dx, dy)) = self.drag => {
                self.data.position = Some((x - dx, y - dy));
                self.place(true);
            }
            "release" if self.drag.take().is_some() => {
                self.save();
                if !(ax..ax + (130. * scale) as i32).contains(&x)
                    || !(ay..ay + (44. * scale) as i32).contains(&y)
                {
                    self.place(false);
                }
            }
            _ => {}
        }
    }
    fn check_due(&mut self) {
        let clock = local();
        let changed = self.data.agenda.rollover(clock.date);
        let mut dirty = changed;
        if changed && let Some(ui) = &self.main {
            ui.set_panel("Today".into());
            ui.set_index(-1);
        }
        if self.data.timer.finish_if_due(now()) {
            dirty = true;
            if self.data.sound {
                windows::alarm();
            }
            if self.data.notifications {
                self.shell
                    .notify(if self.data.timer.mode == timer::Mode::Focus {
                        "Focus complete. Ready for a break?"
                    } else {
                        "Break complete. Ready to focus?"
                    });
            }
        }
        for a in self.data.agenda.due(clock.minute) {
            dirty = true;
            if self.data.notifications {
                self.shell.notify(&format!("Time to start {}.", a.name));
            }
        }
        if (changed || self.last_minute != Some(clock.minute))
            && let Some(ui) = &self.main
        {
            view::agenda(ui, &self.data);
        }
        self.last_minute = Some(clock.minute);
        if dirty {
            self.save();
        }
    }
    fn refresh(&self) {
        let now = now();
        let t = &self.data.timer;
        view::countdown(self.main.as_ref(), self.mini.as_ref(), &self.data, now);
        self.shell
            .menu_state(self.mini.is_some(), t.running(), t.active(), self.pass);
        let clock = local();
        let next = if clock.date != self.data.agenda.date || self.last_minute != Some(clock.minute)
        {
            1
        } else {
            self.data.agenda.wake_in(clock, self.main.is_some())
        };
        let delay = t
            .wake_in(now, self.main.is_some() || self.mini.is_some())
            .map_or(next, |v| v.min(next));
        self.wake.start(
            TimerMode::SingleShot,
            Duration::from_millis(delay.max(1)),
            || queue("tick"),
        );
    }
    fn handle(&mut self, msg: &str) {
        if matches!(
            msg,
            "move" | "expand" | "leave" | "collapse" | "resize" | "press" | "release"
        ) {
            self.pointer(msg);
            return;
        }
        self.check_due();
        if let Err(e) = self.command(msg) {
            self.warn(&e.to_string());
        }
        self.refresh();
    }
}

fn run() -> Result<()> {
    let bench = std::env::args_os().any(|s| s == "--benchmark");
    let Some(shell) = windows::Shell::create(bench)? else {
        return Ok(());
    };
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(|a| {
            if SMALL.get() {
                a.with_active(false)
                    .with_skip_taskbar(true)
                    .with_resizable(false)
            } else {
                a.with_undecorated_shadow(true)
            }
        })
        .select()?;
    let folder = if bench {
        std::env::temp_dir().join(format!("Dadoro-bench-{}", std::process::id()))
    } else {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
            .join("Dadoro")
    };
    let store = Store(folder);
    let (mut data, damaged) = store.load()?;
    if bench {
        data = Data::default();
    }
    data.timer.recover(now());
    let mut app = App {
        shell,
        store,
        data,
        main: None,
        mini: None,
        wake: Default::default(),
        collapse: Default::default(),
        pass: false,
        drag: None,
        last_minute: None,
        bench,
    };
    app.check_due();
    app.show_main()?;
    if !app.shell.available() {
        app.warn("Tray unavailable. Closing Dadoro will quit.");
    }
    if damaged {
        app.warn(
            "Unreadable settings were preserved in the Dadoro data folder. Defaults restored.",
        );
    }
    app.refresh();
    APP.set(Some(app));
    let result = slint::run_event_loop_until_quit();
    APP.set(None);
    result?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        windows::error(&e.to_string());
    }
}
