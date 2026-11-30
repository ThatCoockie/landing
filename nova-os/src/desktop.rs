//! Der Schreibtisch: Menueleiste, Dock, Fenster und Mauszeiger.
//!
//! Gezeichnet wird in einen unsichtbaren Zwischenspeicher und nur der
//! geaenderte Bereich ("dirty") wird auf den Bildschirm kopiert. Ohne Eingabe
//! passiert gar nichts - bis auf die Uhr, die einmal pro Sekunde nachsieht.

use crate::boot::Framebuffer;
use crate::font::{BOLD_LARGE, REGULAR, SEMIBOLD};
use crate::gfx::{blend, rgb, Canvas, Rect};
use crate::input::{self, Decoder, Event, Special};
use crate::rtc::{self, Time};
use crate::util::StrBuf;
use crate::{arch, wallpaper};
use core::fmt::Write;
use core::ptr::addr_of_mut;

const MAX_W: usize = 1920;
const MAX_H: usize = 1200;
const PIXELS: usize = MAX_W * MAX_H;

static mut BACK: [u32; PIXELS] = [0; PIXELS];
static mut WALL: [u32; PIXELS] = [0; PIXELS];
static mut WALL_BLUR: [u32; PIXELS] = [0; PIXELS];
static mut LINE: [u32; MAX_W] = [0; MAX_W];

fn back_ptr() -> *mut u32 {
    addr_of_mut!(BACK) as *mut u32
}
fn wall_ptr() -> *const u32 {
    addr_of_mut!(WALL) as *const u32
}
fn blur_ptr() -> *const u32 {
    addr_of_mut!(WALL_BLUR) as *const u32
}

const MENU_H: i32 = 28;
const TITLE_H: i32 = 34;
const WIN_RADIUS: i32 = 12;
const SHADOW: i32 = 28;
const SHADOW_MARGIN: i32 = SHADOW + 14;
const MAX_WINDOWS: usize = 8;
const NOTES_MAX: usize = 2000;

const DOCK_ICON: i32 = 50;
const DOCK_GAP: i32 = 12;
const DOCK_PAD: i32 = 9;
const DOCK_SEP: i32 = 17;

const TEXT: u32 = rgb(29, 29, 31);
const TEXT_DIM: u32 = rgb(110, 110, 115);
const ACCENT: u32 = rgb(10, 132, 255);
const WHITE: u32 = 0xFFFFFF;

#[derive(Clone, Copy, PartialEq)]
enum App {
    About,
    Files,
    Notes,
    Terminal,
    Calculator,
    Settings,
    Trash,
}

const DOCK_APPS: [App; 6] = [App::Files, App::Notes, App::Terminal, App::Calculator, App::Settings, App::Trash];

impl App {
    fn title(self) -> &'static str {
        match self {
            App::About => "Über NovaOS",
            App::Files => "Dateien",
            App::Notes => "Notizen",
            App::Terminal => "Terminal",
            App::Calculator => "Rechner",
            App::Settings => "Einstellungen",
            App::Trash => "Papierkorb",
        }
    }

    fn message(self) -> &'static [&'static str] {
        match self {
            App::Files => &["Deine Dateien – verschlüsselt auf der", "Festplatte. Kommt in Meilenstein 3."],
            App::Terminal => &["Die Kommandozeile kommt", "in Meilenstein 2."],
            App::Calculator => &["Der Rechner kommt, sobald", "eigene Programme laufen können."],
            App::Settings => &["Einstellungen kommen in", "einem späteren Meilenstein."],
            App::Trash => &["Der Papierkorb ist leer."],
            _ => &[],
        }
    }
}

#[derive(Clone, Copy)]
struct Window {
    app: App,
    rect: Rect,
}

pub struct Desktop {
    fb: Framebuffer,
    w: i32,
    h: i32,
    direct: bool,
    windows: [Window; MAX_WINDOWS],
    count: usize,
    mouse_x: i32,
    mouse_y: i32,
    buttons: u8,
    drag: Option<(i32, i32)>,
    hover: Option<usize>,
    decoder: Decoder,
    notes: [char; NOTES_MAX],
    notes_len: usize,
    time: Time,
    wakeups: u32,
    wakeups_per_sec: u32,
    dirty: Rect,
}

impl Desktop {
    pub fn new(fb: Framebuffer) -> Desktop {
        let w = fb.width.min(MAX_W) as i32;
        let h = fb.height.min(MAX_H) as i32;
        let direct = fb.red_shift == 16 && fb.green_shift == 8 && fb.blue_shift == 0;
        let n = (w * h) as usize;
        unsafe {
            let wall = core::slice::from_raw_parts_mut(addr_of_mut!(WALL) as *mut u32, n);
            wallpaper::generate(wall, w as usize, h as usize);
            let blur = core::slice::from_raw_parts_mut(addr_of_mut!(WALL_BLUR) as *mut u32, n);
            blur.copy_from_slice(wall);
            let line = core::slice::from_raw_parts_mut(addr_of_mut!(LINE) as *mut u32, MAX_W);
            wallpaper::blur(blur, w as usize, h as usize, 20, line);
        }
        let mut d = Desktop {
            fb,
            w,
            h,
            direct,
            windows: [Window { app: App::About, rect: Rect::EMPTY }; MAX_WINDOWS],
            count: 0,
            mouse_x: w / 2,
            mouse_y: h / 2,
            buttons: 0,
            drag: None,
            hover: None,
            decoder: Decoder::new(),
            notes: ['\0'; NOTES_MAX],
            notes_len: 0,
            time: rtc::now(),
            wakeups: 0,
            wakeups_per_sec: 0,
            dirty: Rect::EMPTY,
        };
        d.open(App::Notes);
        d.open(App::About);
        d.dirty = d.screen();
        d.flush();
        d
    }

    fn screen(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    fn mark(&mut self, r: Rect) {
        self.dirty = self.dirty.union(r);
    }

    // -----------------------------------------------------------------------
    // Hauptschleife
    // -----------------------------------------------------------------------

    pub fn run(&mut self) -> ! {
        loop {
            while let Some((from_mouse, byte)) = input::pop() {
                if let Some(event) = self.decoder.feed(from_mouse, byte) {
                    self.handle(event);
                }
            }
            if rtc::take_tick() {
                self.on_second();
            }
            self.flush();
            arch::sleep_until_interrupt(|| input::is_empty() && !rtc::tick_pending());
            self.wakeups += 1;
        }
    }

    fn flush(&mut self) {
        let r = self.dirty.intersect(self.screen());
        self.dirty = Rect::EMPTY;
        if !r.is_empty() {
            self.render(r);
            self.present(r);
        }
    }

    fn on_second(&mut self) {
        let wps = self.wakeups;
        self.wakeups = 0;
        if wps != self.wakeups_per_sec {
            self.wakeups_per_sec = wps;
            if let Some(i) = self.find(App::About) {
                self.mark(stats_rect(self.windows[i].rect));
            }
        }
        let t = rtc::now();
        if t.minute != self.time.minute || t.hour != self.time.hour || t.day != self.time.day {
            self.mark(Rect::new(0, 0, self.w, MENU_H));
        }
        self.time = t;
    }

    // -----------------------------------------------------------------------
    // Eingaben
    // -----------------------------------------------------------------------

    fn handle(&mut self, event: Event) {
        match event {
            Event::Mouse { dx, dy, buttons } => self.on_mouse(dx, dy, buttons),
            Event::Char(c) => self.on_char(c),
            Event::Key(k) => self.on_key(k),
        }
    }

    fn on_mouse(&mut self, dx: i32, dy: i32, buttons: u8) {
        let accel = |d: i32| if d.abs() > 5 { d * 2 } else { d };
        let (ox, oy) = (self.mouse_x, self.mouse_y);
        self.mouse_x = (self.mouse_x + accel(dx)).clamp(0, self.w - 1);
        self.mouse_y = (self.mouse_y - accel(dy)).clamp(0, self.h - 1);

        if (ox, oy) != (self.mouse_x, self.mouse_y) {
            self.mark(cursor_rect(ox, oy));
            self.mark(cursor_rect(self.mouse_x, self.mouse_y));
            if let Some((off_x, off_y)) = self.drag {
                if self.count > 0 {
                    let top = self.count - 1;
                    let old = self.windows[top].rect;
                    let nx = (self.mouse_x - off_x).clamp(-old.w + 80, self.w - 80);
                    let ny = (self.mouse_y - off_y).clamp(MENU_H, self.h - TITLE_H);
                    self.windows[top].rect.x = nx;
                    self.windows[top].rect.y = ny;
                    self.mark(old.expand(SHADOW_MARGIN));
                    self.mark(self.windows[top].rect.expand(SHADOW_MARGIN));
                }
            }
            let hover = self.dock_hit(self.mouse_x, self.mouse_y);
            if hover != self.hover {
                self.hover = hover;
                self.mark(self.dock_area());
            }
        }

        let was = self.buttons & 1 != 0;
        let now = buttons & 1 != 0;
        self.buttons = buttons;
        if now && !was {
            self.click(self.mouse_x, self.mouse_y);
        } else if !now && was {
            self.drag = None;
        }
    }

    fn click(&mut self, x: i32, y: i32) {
        if y < MENU_H {
            if x < 40 {
                self.open(App::About);
            }
            return;
        }
        if let Some(i) = self.dock_hit(x, y) {
            self.open(DOCK_APPS[i]);
            return;
        }
        for i in (0..self.count).rev() {
            if self.windows[i].rect.contains(x, y) {
                let top = self.raise(i);
                let r = self.windows[top].rect;
                let (bx, by) = (r.x + 20, r.y + TITLE_H / 2);
                if (x - bx) * (x - bx) + (y - by) * (y - by) <= 64 {
                    self.close(top);
                } else if y < r.y + TITLE_H {
                    self.drag = Some((x - r.x, y - r.y));
                }
                return;
            }
        }
    }

    fn notes_focused(&self) -> bool {
        self.count > 0 && self.windows[self.count - 1].app == App::Notes
    }

    fn mark_notes(&mut self) {
        if let Some(i) = self.find(App::Notes) {
            self.mark(self.windows[i].rect);
        }
    }

    fn on_char(&mut self, c: char) {
        if self.notes_focused() && self.notes_len < NOTES_MAX {
            self.notes[self.notes_len] = c;
            self.notes_len += 1;
            self.mark_notes();
        }
    }

    fn on_key(&mut self, k: Special) {
        if !self.notes_focused() {
            return;
        }
        match k {
            Special::Backspace => self.notes_len = self.notes_len.saturating_sub(1),
            Special::Enter => self.on_char('\n'),
            Special::Tab => {
                for _ in 0..4 {
                    self.on_char(' ');
                }
            }
            _ => {}
        }
        self.mark_notes();
    }

    // -----------------------------------------------------------------------
    // Fensterverwaltung
    // -----------------------------------------------------------------------

    fn find(&self, app: App) -> Option<usize> {
        (0..self.count).find(|&i| self.windows[i].app == app)
    }

    fn initial_rect(&self, app: App) -> Rect {
        match app {
            App::About => {
                let (ww, wh) = (540, 340);
                Rect::new((self.w - ww) / 2, MENU_H + ((self.h - MENU_H - wh - 90) / 2).max(10), ww, wh)
            }
            App::Notes => Rect::new((self.w / 20).max(20), MENU_H + 44, 360, 300),
            _ => {
                let i = DOCK_APPS.iter().position(|&a| a == app).unwrap_or(0) as i32;
                let (ww, wh) = (420, 150);
                Rect::new((self.w - ww) / 2 - 60 + i * 26, MENU_H + 70 + i * 26, ww, wh)
            }
        }
    }

    fn open(&mut self, app: App) {
        if let Some(i) = self.find(app) {
            self.raise(i);
            return;
        }
        if self.count == MAX_WINDOWS {
            return;
        }
        let rect = self.initial_rect(app);
        self.windows[self.count] = Window { app, rect };
        self.count += 1;
        if self.count > 1 {
            self.mark(self.windows[self.count - 2].rect.expand(SHADOW_MARGIN));
        }
        self.mark(rect.expand(SHADOW_MARGIN));
        self.mark(Rect::new(0, 0, self.w, MENU_H));
        self.mark(self.dock_area());
    }

    fn raise(&mut self, i: usize) -> usize {
        let top = self.count - 1;
        if i == top {
            return top;
        }
        self.mark(self.windows[top].rect.expand(SHADOW_MARGIN));
        let w = self.windows[i];
        for j in i..top {
            self.windows[j] = self.windows[j + 1];
        }
        self.windows[top] = w;
        self.mark(w.rect.expand(SHADOW_MARGIN));
        self.mark(Rect::new(0, 0, self.w, MENU_H));
        top
    }

    fn close(&mut self, i: usize) {
        self.mark(self.windows[i].rect.expand(SHADOW_MARGIN));
        for j in i..self.count - 1 {
            self.windows[j] = self.windows[j + 1];
        }
        self.count -= 1;
        self.drag = None;
        if self.count > 0 {
            self.mark(self.windows[self.count - 1].rect.expand(SHADOW_MARGIN));
        }
        self.mark(Rect::new(0, 0, self.w, MENU_H));
        self.mark(self.dock_area());
    }

    // -----------------------------------------------------------------------
    // Dock-Geometrie
    // -----------------------------------------------------------------------

    fn dock_rect(&self) -> Rect {
        let n = DOCK_APPS.len() as i32;
        let w = DOCK_PAD * 2 + n * DOCK_ICON + (n - 1) * DOCK_GAP + DOCK_SEP;
        let h = DOCK_ICON + DOCK_PAD * 2 + 4;
        Rect::new((self.w - w) / 2, self.h - h - 8, w, h)
    }

    fn icon_rect(&self, i: usize) -> Rect {
        let d = self.dock_rect();
        let mut x = d.x + DOCK_PAD + i as i32 * (DOCK_ICON + DOCK_GAP);
        if i == DOCK_APPS.len() - 1 {
            x += DOCK_SEP;
        }
        Rect::new(x, d.y + DOCK_PAD, DOCK_ICON, DOCK_ICON)
    }

    fn dock_area(&self) -> Rect {
        let d = self.dock_rect();
        Rect::new(d.x - 90, d.y - 48, d.w + 180, d.h + 48)
    }

    fn dock_hit(&self, x: i32, y: i32) -> Option<usize> {
        (0..DOCK_APPS.len()).find(|&i| self.icon_rect(i).contains(x, y))
    }

    // -----------------------------------------------------------------------
    // Zeichnen
    // -----------------------------------------------------------------------

    fn render(&self, clip: Rect) {
        let mut c = Canvas::new(back_ptr(), self.w, self.h, clip);
        c.copy_from(wall_ptr(), clip);
        for i in 0..self.count {
            self.draw_window(&mut c, &self.windows[i], i == self.count - 1);
        }
        self.draw_menubar(&mut c);
        self.draw_dock(&mut c);
        draw_cursor(&mut c, self.mouse_x, self.mouse_y);
    }

    fn present(&self, r: Rect) {
        let back = back_ptr();
        for y in r.y..r.bottom() {
            unsafe {
                let src = back.add((y * self.w + r.x) as usize);
                let dst = self.fb.addr.add(y as usize * self.fb.pitch + r.x as usize * 4) as *mut u32;
                if self.direct {
                    core::ptr::copy_nonoverlapping(src, dst, r.w as usize);
                } else {
                    for i in 0..r.w as usize {
                        let p = *src.add(i);
                        let v = (((p >> 16) & 0xFF) << self.fb.red_shift)
                            | (((p >> 8) & 0xFF) << self.fb.green_shift)
                            | ((p & 0xFF) << self.fb.blue_shift);
                        dst.add(i).write_volatile(v);
                    }
                }
            }
        }
    }

    fn frosted(&self, alpha: u32) -> impl Fn(i32, i32) -> (u32, u32) {
        let blur = blur_ptr();
        let w = self.w;
        move |x, y| (blend(unsafe { *blur.add((y * w + x) as usize) }, WHITE, alpha), 256)
    }

    fn draw_menubar(&self, c: &mut Canvas) {
        let bar = Rect::new(0, 0, self.w, MENU_H);
        if !c.visible(bar) {
            return;
        }
        c.round_shape(bar, 0, self.frosted(150));
        c.fill(Rect::new(0, MENU_H - 1, self.w, 1), 0, 22);
        draw_logo(c, 22, MENU_H / 2, 7, false);

        let base = MENU_H / 2 + 5;
        let app = if self.count > 0 { self.windows[self.count - 1].app.title() } else { "Schreibtisch" };
        let mut x = c.text(44, base, app, &SEMIBOLD, TEXT) + 22;
        for m in ["Ablage", "Bearbeiten", "Darstellung", "Fenster", "Hilfe"] {
            x = c.text(x, base, m, &REGULAR, TEXT) + 20;
        }

        const DAYS: [&str; 7] = ["So.", "Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa."];
        const MONTHS: [&str; 12] =
            ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."];
        let t = &self.time;
        let mut s = StrBuf::<48>::new();
        let _ = write!(
            s,
            "{} {}. {}   {:02}:{:02}",
            DAYS[rtc::weekday(t)],
            t.day,
            MONTHS[(t.month as usize).clamp(1, 12) - 1],
            t.hour,
            t.minute
        );
        let tw = REGULAR.width(s.as_str());
        c.text(self.w - tw - 18, base, s.as_str(), &REGULAR, TEXT);
    }

    fn draw_dock(&self, c: &mut Canvas) {
        if !c.visible(self.dock_area()) {
            return;
        }
        let d = self.dock_rect();
        c.shadow(d, 20, 22, 6, 60);
        c.round_rect(d.expand(1), 21, WHITE, 90);
        c.round_shape(d, 20, self.frosted(95));

        let last = self.icon_rect(DOCK_APPS.len() - 1);
        let sx = last.x - DOCK_GAP / 2 - DOCK_SEP / 2;
        c.fill(Rect::new(sx, d.y + 14, 1, d.h - 28), 0, 45);

        for (i, &app) in DOCK_APPS.iter().enumerate() {
            let r = self.icon_rect(i);
            draw_icon(c, app, r);
            if self.find(app).is_some() {
                c.circle(r.x + r.w / 2, d.bottom() - 5, 2, rgb(40, 40, 45), 230);
            }
        }

        if let Some(i) = self.hover {
            let label = DOCK_APPS[i].title();
            let r = self.icon_rect(i);
            let tw = REGULAR.width(label) + 22;
            let tip = Rect::new(r.x + r.w / 2 - tw / 2, d.y - 36, tw, 26);
            c.shadow(tip, 8, 10, 3, 50);
            c.round_rect(tip, 8, rgb(246, 246, 248), 240);
            c.text_centered(r.x + r.w / 2, tip.y + 18, label, &REGULAR, TEXT);
        }
    }

    fn draw_window(&self, c: &mut Canvas, win: &Window, focused: bool) {
        let r = win.rect;
        if !c.visible(r.expand(SHADOW_MARGIN)) {
            return;
        }
        c.shadow(r, WIN_RADIUS, SHADOW, 12, if focused { 120 } else { 60 });
        c.round_rect(r.expand(1), WIN_RADIUS + 1, 0, 50);
        c.round_rect(r, WIN_RADIUS, rgb(246, 246, 246), 255);

        let content = Rect::new(r.x, r.y + TITLE_H, r.w, r.h - TITLE_H);
        c.round_rect(content, WIN_RADIUS, WHITE, 255);
        c.fill(Rect::new(content.x, content.y, content.w, WIN_RADIUS), WHITE, 255);
        c.fill(Rect::new(r.x, content.y - 1, r.w, 1), rgb(222, 222, 224), 255);

        let cy = r.y + TITLE_H / 2;
        let lights = if focused {
            [rgb(255, 95, 87), rgb(254, 188, 46), rgb(40, 200, 64)]
        } else {
            [rgb(210, 210, 212); 3]
        };
        for (i, &col) in lights.iter().enumerate() {
            let cx = r.x + 20 + i as i32 * 20;
            c.circle(cx, cy, 6, 0, 40);
            c.round_rect(Rect::new(cx - 6, cy - 6, 12, 12).expand(-1).expand(0), 5, col, 255);
        }
        c.text_centered(r.x + r.w / 2, cy + 5, win.app.title(), &SEMIBOLD, if focused { TEXT } else { TEXT_DIM });

        let saved = c.clip;
        c.clip = c.clip.intersect(content);
        match win.app {
            App::About => self.draw_about(c, r),
            App::Notes => self.draw_notes(c, content, focused),
            app => draw_message(c, content, app),
        }
        c.clip = saved;
    }

    fn draw_about(&self, c: &mut Canvas, r: Rect) {
        let left = r.x + 32;
        let top = r.y + TITLE_H;
        draw_logo(c, left + 30, top + 52, 30, true);
        c.text(left + 80, top + 52, "Willkommen bei NovaOS", &BOLD_LARGE, TEXT);
        c.text(left + 81, top + 75, "Version 0.1 · Meilenstein 1: Kernel und Oberfläche", &REGULAR, TEXT_DIM);
        c.fill(Rect::new(left, top + 102, r.w - 64, 1), rgb(229, 229, 234), 255);

        const ITEMS: [&str; 4] = [
            "Kernel in Rust – speichersicher von Grund auf",
            "Die CPU schläft, solange nichts passiert",
            "Keine Hintergrundprozesse, kein Konto, keine Telemetrie",
            "Kein Netzwerkdienst – nichts lauscht von außen",
        ];
        for (i, s) in ITEMS.iter().enumerate() {
            let base = top + 134 + i as i32 * 30;
            c.circle(left + 9, base - 5, 9, rgb(52, 199, 89), 255);
            c.text_centered(left + 9, base, "✓", &SEMIBOLD, WHITE);
            c.text(left + 28, base, s, &REGULAR, TEXT);
        }

        let mut s = StrBuf::<96>::new();
        let _ = write!(
            s,
            "CPU-Weckrufe: {} pro Sekunde  ·  Bildschirm: {} × {}",
            self.wakeups_per_sec, self.w, self.h
        );
        c.text(left, stats_baseline(r), s.as_str(), &REGULAR, TEXT_DIM);
    }

    fn draw_notes(&self, c: &mut Canvas, content: Rect, focused: bool) {
        let left = content.x + 16;
        let right = content.right() - 16;
        let mut x = left;
        let mut base = content.y + 28;
        if self.notes_len == 0 {
            c.text(left, base, "Hier tippen …", &REGULAR, rgb(175, 175, 180));
        }
        for &ch in &self.notes[..self.notes_len] {
            if ch == '\n' {
                x = left;
                base += 20;
                continue;
            }
            let adv = REGULAR.glyph(ch).map(|g| g.adv as i32).unwrap_or(0);
            if x + adv > right {
                x = left;
                base += 20;
            }
            if base - 16 > content.bottom() {
                break;
            }
            let mut buf = [0u8; 4];
            x = c.text(x, base, ch.encode_utf8(&mut buf), &REGULAR, TEXT);
        }
        if focused {
            c.fill(Rect::new(x, base - 14, 2, 18), ACCENT, 255);
        }
    }
}

fn stats_baseline(r: Rect) -> i32 {
    r.y + TITLE_H + 280
}

fn stats_rect(r: Rect) -> Rect {
    Rect::new(r.x, stats_baseline(r) - 16, r.w, 22)
}

fn cursor_rect(x: i32, y: i32) -> Rect {
    Rect::new(x - 1, y - 1, 14, 20)
}

fn draw_message(c: &mut Canvas, content: Rect, app: App) {
    let icon = Rect::new(content.x + 26, content.y + 28, DOCK_ICON, DOCK_ICON);
    draw_icon(c, app, icon);
    let x = icon.right() + 20;
    c.text(x, content.y + 44, app.title(), &SEMIBOLD, TEXT);
    for (i, line) in app.message().iter().enumerate() {
        c.text(x, content.y + 68 + i as i32 * 20, line, &REGULAR, TEXT_DIM);
    }
}

/// Das NovaOS-Logo: ein Ring ("Nova" = neuer Stern).
fn draw_logo(c: &mut Canvas, cx: i32, cy: i32, r: i32, colorful: bool) {
    let outer = Rect::new(cx - r, cy - r, r * 2, r * 2);
    if colorful {
        c.round_gradient(outer, r, rgb(120, 90, 255), rgb(255, 120, 90));
        c.circle(cx, cy, r * 48 / 100, WHITE, 255);
        let inner = r * 26 / 100;
        c.round_gradient(Rect::new(cx - inner, cy - inner, inner * 2, inner * 2), inner, rgb(150, 100, 255), rgb(255, 130, 100));
    } else {
        c.circle(cx, cy, r, TEXT, 255);
        c.circle(cx, cy, r * 45 / 100, rgb(235, 235, 240), 255);
    }
}

fn draw_icon(c: &mut Canvas, app: App, r: Rect) {
    if !c.visible(r) {
        return;
    }
    let s = r.w;
    let p = |v: i32| v * s / 50;
    let rad = p(12);
    match app {
        App::Files => {
            c.round_gradient(r, rad, rgb(110, 205, 255), rgb(25, 125, 240));
            c.round_rect(Rect::new(r.x + p(10), r.y + p(14), p(15), p(8)), p(3), WHITE, 190);
            c.round_rect(Rect::new(r.x + p(10), r.y + p(18), p(30), p(20)), p(4), WHITE, 255);
        }
        App::Notes => {
            let band = r.y + p(15);
            c.round_shape(r, rad, |_, y| {
                if y < band {
                    (blend(rgb(255, 220, 80), rgb(250, 195, 40), ((y - r.y) * 256 / p(15)) as u32), 256)
                } else {
                    (rgb(252, 250, 244), 256)
                }
            });
            for i in 0..3 {
                c.fill(Rect::new(r.x + p(10), r.y + p(25) + i * p(7), p(30), 1), rgb(200, 200, 205), 255);
            }
        }
        App::Terminal => {
            c.round_gradient(r, rad, rgb(72, 72, 76), rgb(26, 26, 28));
            c.text(r.x + p(9), r.y + p(30), ">_", &SEMIBOLD, rgb(90, 235, 130));
        }
        App::Calculator => {
            c.round_gradient(r, rad, rgb(62, 62, 66), rgb(30, 30, 32));
            for row in 0..3 {
                for col in 0..3 {
                    let color = if col == 2 { rgb(255, 159, 10) } else { rgb(165, 165, 170) };
                    c.circle(r.x + p(13) + col * p(12), r.y + p(14) + row * p(11), p(4), color, 255);
                }
            }
        }
        App::Settings => {
            c.round_gradient(r, rad, rgb(205, 205, 212), rgb(140, 140, 150));
            let (cx, cy) = (r.x + s / 2, r.y + s / 2);
            const TEETH: [(i32, i32); 8] = [(15, 0), (11, 11), (0, 15), (-11, 11), (-15, 0), (-11, -11), (0, -15), (11, -11)];
            for (dx, dy) in TEETH {
                c.circle(cx + p(dx), cy + p(dy), p(4), rgb(85, 85, 92), 255);
            }
            c.circle(cx, cy, p(13), rgb(85, 85, 92), 255);
            c.circle(cx, cy, p(6), rgb(180, 180, 188), 255);
        }
        App::Trash => {
            c.round_gradient(r, rad, rgb(238, 238, 242), rgb(196, 196, 204));
            c.round_rect(Rect::new(r.x + p(21), r.y + p(9), p(8), p(4)), p(2), rgb(110, 110, 118), 255);
            c.round_rect(Rect::new(r.x + p(13), r.y + p(12), p(24), p(4)), p(2), rgb(110, 110, 118), 255);
            c.round_rect(Rect::new(r.x + p(15), r.y + p(17), p(20), p(23)), p(3), rgb(130, 130, 138), 255);
            for i in 0..3 {
                c.fill(Rect::new(r.x + p(20) + i * p(5), r.y + p(21), 1, p(15)), rgb(175, 175, 182), 255);
            }
        }
        App::About => draw_logo(c, r.x + s / 2, r.y + s / 2, s / 2, true),
    }
}

/// Mauszeiger: schwarzer Pfeil mit weissem Rand.
fn draw_cursor(c: &mut Canvas, x: i32, y: i32) {
    const ARROW: [&[u8; 12]; 18] = [
        b"X           ",
        b"XX          ",
        b"X.X         ",
        b"X..X        ",
        b"X...X       ",
        b"X....X      ",
        b"X.....X     ",
        b"X......X    ",
        b"X.......X   ",
        b"X........X  ",
        b"X.........X ",
        b"X......XXXXX",
        b"X...X..X    ",
        b"X..XX..X    ",
        b"X.X  X..X   ",
        b"XX   X..X   ",
        b"X     X..X  ",
        b"      XXX   ",
    ];
    if !c.visible(cursor_rect(x, y)) {
        return;
    }
    for (j, row) in ARROW.iter().enumerate() {
        for (i, &p) in row.iter().enumerate() {
            let color = match p {
                b'X' => WHITE,
                b'.' => 0,
                _ => continue,
            };
            c.fill(Rect::new(x + i as i32, y + j as i32, 1, 1), color, 255);
        }
    }
}
