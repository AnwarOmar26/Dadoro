use crate::{
    Entry, Main, Mini, Preview, Style, schedule,
    store::Data,
    timer::{Mode, Now, State},
    windows,
};
use slint::{Color, ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer};
use std::{path::Path, rc::Rc};

const DARK: [u32; 4] = [0x9af5c7, 0x81bfff, 0xffc566, 0xb9a9f4];
const LIGHT: [u32; 4] = [0xc54d04, 0x2465ae, 0x17745a, 0x7953ab];
pub fn palette(light: bool) -> [u32; 4] {
    if light { LIGHT } else { DARK }
}
fn color(c: u32) -> Color {
    Color::from_argb_encoded(0xff000000 | c)
}
fn contrast(c: u32) -> Color {
    let [_, r, g, b] = c.to_be_bytes();
    let channel = |v: u8| {
        let v = v as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
    color(if l > 0.179 { 0x080b0c } else { 0xffffff })
}
pub fn style(s: Style<'_>, data: &Data) {
    s.set_light(data.light);
    s.set_accent(color(data.theme().accent));
    s.set_on_accent(contrast(data.theme().accent));
}

pub fn image(path: Option<&Path>) -> Result<Image, Box<dyn std::error::Error>> {
    let decoded = if let Some(path) = path {
        let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        reader.decode()?
    } else {
        image::load_from_memory_with_format(
            include_bytes!("../assets/forest.png"),
            image::ImageFormat::Png,
        )?
    };
    let rgb = decoded.thumbnail(850, 850).into_rgb8();
    Ok(Image::from_rgb8(
        SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(rgb.as_raw(), rgb.width(), rgb.height()),
    ))
}

pub fn preferences(ui: &Main, data: &Data, reload: bool) {
    style(ui.global::<Style>(), data);
    let theme = data.theme();
    let mut pic = ui.get_picture();
    if !theme.background {
        pic = Image::default();
    } else if reload || pic.size().width == 0 {
        match image(theme.file.as_deref()) {
            Ok(value) => pic = value,
            Err(_) => {
                pic = Image::default();
                ui.set_warning("Image unavailable. Choose another PNG or JPEG.".into());
            }
        }
    }
    ui.set_picture(pic.clone());
    ui.set_art(theme.background && pic.size().width > 0);
    ui.set_dial(theme.dial);
    ui.set_file(theme.file.is_some());
    ui.set_hex(format!("#{:06X}", theme.accent).into());
    ui.set_colors(palette(data.light).map(color).as_slice().into());
    ui.set_previews(
        data.themes
            .each_ref()
            .map(|t| {
                let show = std::ptr::eq(t, theme) && ui.get_art();
                Preview {
                    tint: color(t.accent),
                    dial: t.dial,
                    picture: if show { pic.clone() } else { Image::default() },
                    show,
                }
            })
            .as_slice()
            .into(),
    );
    ui.set_mini(data.mini);
    ui.set_scale(data.scale as i32);
    ui.set_opacity_value(data.opacity as i32);
    ui.set_notifications(data.notifications);
    ui.set_sound(data.sound);
    ui.set_startup(data.startup);
}
pub fn agenda(ui: &Main, data: &Data) {
    let current = data.agenda.current(windows::local().minute);
    let entries: Vec<_> = data
        .agenda
        .entries
        .iter()
        .enumerate()
        .map(|(i, a)| Entry {
            title: a.name.as_str().into(),
            time: schedule::time(a.start).into(),
            done: a.done,
            current: current == Some(i),
            reminder: a.reminder,
        })
        .collect();
    ui.set_entries(Rc::new(slint::VecModel::from(entries)).into());
}
pub fn countdown(ui: Option<&Main>, mini: Option<&Mini>, data: &Data, now: Now) {
    if ui.is_none() && mini.is_none() {
        return;
    }
    let t = &data.timer;
    let remaining = t.remaining(now);
    let seconds = remaining.div_ceil(1000);
    let progress = 1.0 - remaining as f32 / t.total() as f32;
    let digits = slint::format!("{:02}:{:02}", seconds / 60, seconds % 60);
    if let Some(ui) = ui {
        ui.set_digits(digits.clone());
        ui.set_seconds(seconds as i32);
        ui.set_progress(progress);
        ui.set_rest(t.mode == Mode::Break);
        ui.set_active(t.active());
        ui.set_caption(
            match t.state {
                State::Idle => "Start",
                State::Running { .. } => "Pause",
                State::Paused(_) => "Resume",
                State::Finished if t.mode == Mode::Focus => "Start break",
                State::Finished => "Start focus",
            }
            .into(),
        );
        ui.set_activity(t.activity.as_str().into());
    }
    if let Some(ui) = mini {
        ui.set_digits(digits);
        ui.set_seconds(seconds as i32);
        ui.set_progress(progress);
        ui.set_running(t.running());
    }
}
