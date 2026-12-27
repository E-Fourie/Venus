//! The window. Plain AppKit with a few shapes drawn here in the logo's colours, so there's no web page or
//! framework in memory, and closing it quits. Everything is measured from the top left.
use crate::convert::{combine, parse_size, Options};
use crate::types::{self, Kind};
use crate::{all, change, choices, dna, edit, pdf, places, raycast, text, time, update};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::Mutex;

const W: f64 = 460.;
const H: f64 = 504.;
const M: f64 = 24.; // space round the edge
const IN: f64 = W - 2. * M;

/// What the size box says when it can be used
const SIZES: &str = "As it is, or 50%, 1200, 500 KB";

struct Ui { _window: Retained<NSWindow>, title: Retained<NSTextField>, note: Retained<NSTextField>, to: Retained<Drop>, size: Retained<NSTextField>, asks: Retained<NSTextField>, go: Retained<NSButton>, busy: Retained<NSProgressIndicator>, status: Retained<NSTextField>, show: Retained<NSButton>, update: Retained<NSButton>,
    pages: Vec<Retained<Skin>>, tabs: Vec<Retained<Pill>>, words: Retained<NSTextView>, style: Retained<Drop>, changed: Retained<NSTextView>, when: Retained<NSTextField>, zones: Retained<NSTextField> }
#[derive(Default)]
struct Ivars { ui: OnceCell<Ui>, files: RefCell<Vec<PathBuf>>, ids: RefCell<Vec<String>>, saved: RefCell<Vec<PathBuf>>, version: RefCell<String> }

/// What a background job has to say, picked up on the main thread.
enum News { Done(Vec<PathBuf>, Vec<(PathBuf, String)>), Say(String), /// files, what they can become, and what to say if they're not all one type
    Types(Vec<PathBuf>, Vec<(String, String)>, Option<String>), /// a newer version, and whether to say so out loud
    Newer(String, bool), Updated(Result<PathBuf, String>) }
static NEWS: Mutex<Vec<News>> = Mutex::new(vec![]);
struct Boss(Retained<App>);
// SAFETY: only ever used to send a message to the main thread, which is where it's then run
unsafe impl Send for Boss {}
impl Boss {
    fn tell(&self, n: News) {
        NEWS.lock().unwrap().push(n);
        unsafe { let _: () = msg_send![&*self.0, performSelectorOnMainThread: sel!(news:), withObject: None::<&AnyObject>, waitUntilDone: false]; }
    }
}

/// (red, green, blue, opacity), 0 to 255 and 0 to 1
type Paint = (u8, u8, u8, f64);
/// Each colour by day and by night, all taken from the logo's sunset and plum
const INK: [Paint; 2] = [(0x3A, 0x12, 0x26, 1.), (0xFF, 0xF1, 0xE8, 1.)];
const DIM: [Paint; 2] = [(0x86, 0x58, 0x6A, 1.), (0xC9, 0xA5, 0xAE, 1.)];
const ROSE: [Paint; 2] = [(0xB8, 0x25, 0x58, 1.), (0xFF, 0x9A, 0x86, 1.)];
const CARD: [Paint; 2] = [(255, 255, 255, 0.85), (255, 255, 255, 0.07)];
const EDGE: [Paint; 2] = [(0x8F, 0x1D, 0x50, 0.08), (255, 255, 255, 0.08)];
const TRACK: [Paint; 2] = [(0x8F, 0x1D, 0x50, 0.07), (0, 0, 0, 0.2)];
const RAISED: [Paint; 2] = [(255, 255, 255, 1.), (255, 255, 255, 0.14)];
const SKY: [[Paint; 3]; 2] = [[(0xFF, 0xF4, 0xE6, 1.), (0xFF, 0xE1, 0xD9, 1.), (0xF9, 0xCC, 0xD6, 1.)], [(0x43, 0x18, 0x2F, 1.), (0x2B, 0x12, 0x22, 1.), (0x1F, 0x0F, 0x1B, 1.)]];
/// Behind the open list. Solid, as other windows can be under it
const PAPER: [Paint; 2] = [(0xFF, 0xFA, 0xF7, 1.), (0x3A, 0x19, 0x2C, 1.)];
const SUNSET: [Paint; 2] = [(0xD9, 0x43, 0x4F, 1.), (0xB8, 0x25, 0x58, 1.)];

fn paint((r, g, b, a): Paint) -> Retained<NSColor> { NSColor::colorWithSRGBRed_green_blue_alpha(r as f64 / 255., g as f64 / 255., b as f64 / 255., a) }
fn is_dark(a: &NSAppearance) -> bool {
    let names = unsafe { [NSAppearanceNameAqua, NSAppearanceNameDarkAqua] };
    a.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&names)).is_some_and(|n| &*n == unsafe { NSAppearanceNameDarkAqua })
}
/// A colour that follows the Mac between light and dark, for text
fn tone(c: [Paint; 2]) -> Retained<NSColor> {
    let pick = block2::RcBlock::new(move |a: NonNull<NSAppearance>| -> NonNull<NSColor> {
        // SAFETY: AppKit passes a real appearance, and expects a colour it doesn't have to release
        unsafe { NonNull::new_unchecked(Retained::autorelease_ptr(paint(c[is_dark(a.as_ref()) as usize]))) }
    });
    unsafe { NSColor::colorWithName_dynamicProvider(None, &pick) }
}
fn rounded(r: NSRect, inset: f64, radius: f64) -> Retained<NSBezierPath> {
    let r = rect(r.origin.x + inset, r.origin.y + inset, r.size.width - 2. * inset, r.size.height - 2. * inset);
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius)
}
fn fill(p: &NSBezierPath, c: Paint) { paint(c).setFill(); p.fill() }
fn stroke(p: &NSBezierPath, c: Paint, width: f64) { paint(c).setStroke(); p.setLineWidth(width); p.stroke() }
fn blend(p: &NSBezierPath, colours: &[Paint], angle: f64) {
    let l: Vec<_> = colours.iter().map(|c| paint(*c)).collect();
    if let Some(g) = NSGradient::initWithColors(NSGradient::alloc(), &NSArray::from_retained_slice(&l)) { g.drawInBezierPath_angle(p, angle) }
}

#[derive(Clone, Copy, PartialEq)]
enum Look { Sky, Card, Track, Clear }
define_class!(
    /// A surface: the sunset behind everything, a rounded card, or the groove the tabs sit in.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "VenusSkin"]
    #[ivars = (Look, f64)]
    struct Skin;
    impl Skin {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            let (look, radius) = *self.ivars();
            let d = is_dark(&self.effectiveAppearance()) as usize;
            let b = self.bounds();
            match look {
                Look::Sky => blend(&NSBezierPath::bezierPathWithRect(b), &SKY[d], 65.),
                Look::Card => { fill(&rounded(b, 0., radius), CARD[d]); stroke(&rounded(b, 0.5, radius - 0.5), EDGE[d], 1.) }
                Look::Track => fill(&rounded(b, 0., radius), TRACK[d]),
                Look::Clear => {}
            }
        }
    }
);
impl Skin { fn make(mtm: MainThreadMarker, r: NSRect, look: Look, radius: f64) -> Retained<Self> { let v = Self::alloc(mtm).set_ivars((look, radius)); unsafe { msg_send![super(v), initWithFrame: r] } } }

#[derive(Clone, Copy, PartialEq)]
enum Kindness { Go, Soft, Tab }
define_class!(
    /// A button with round ends.
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    #[name = "VenusPill"]
    #[ivars = (Kindness, Cell<bool>)]
    struct Pill;
    impl Pill {
        #[unsafe(method(drawRect:))]
        fn draw(&self, r: NSRect) {
            let (kind, on) = self.ivars();
            let d = is_dark(&self.effectiveAppearance()) as usize;
            let b = self.bounds();
            let shape = rounded(b, 0., b.size.height / 2.);
            let faded = if !self.isEnabled() { 0.45 } else if self.isHighlighted() { 0.8 } else { 1. };
            match kind {
                Kindness::Go => blend(&shape, &SUNSET.map(|(r, g, b, _)| (r, g, b, faded)), 0.),
                Kindness::Soft => { let c = CARD[d]; fill(&shape, (c.0, c.1, c.2, c.3 * faded)); stroke(&rounded(b, 0.5, b.size.height / 2.), EDGE[d], 1.) }
                Kindness::Tab => if on.get() { fill(&shape, RAISED[d]) },
            }
            let _: () = unsafe { msg_send![super(self), drawRect: r] };
        }
    }
);
impl Pill {
    fn make(app: &App, title: &str, r: NSRect, kind: Kindness, a: Sel) -> Retained<Self> {
        let v = Self::alloc(app.mtm()).set_ivars((kind, Cell::new(false)));
        let b: Retained<Self> = unsafe { msg_send![super(v), initWithFrame: r] };
        b.setButtonType(NSButtonType::MomentaryChange);
        b.setBordered(false);
        b.setTitle(&ns(title));
        b.setFont(Some(&NSFont::systemFontOfSize_weight(13.5, unsafe { NSFontWeightSemibold })));
        let words = if kind == Kindness::Go { NSColor::whiteColor() } else { tone(ROSE) };
        b.setContentTintColor(Some(&words));
        unsafe { b.setTarget(Some(app)); b.setAction(Some(a)) };
        b
    }
    fn choose(&self, on: bool) { self.ivars().1.set(on); self.setContentTintColor(Some(&tone(if on { ROSE } else { DIM }))); let v: &NSView = self; v.setNeedsDisplay(true) }
}

define_class!(
    /// Where files are dropped. Clicking it chooses some instead.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "VenusDropView"]
    #[ivars = Cell<bool>]
    struct DropView;
    impl DropView {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            let d = is_dark(&self.effectiveAppearance()) as usize;
            let on = self.ivars().get();
            let shape = rounded(self.bounds(), 1.5, 24.);
            let (c, e) = (CARD[d], ROSE[d]);
            fill(&shape, if on { (0xFA, 0x7B, 0x5C, 0.22) } else { (c.0, c.1, c.2, c.3 * 0.7) });
            if !on { let dash = [5., 4.]; unsafe { shape.setLineDash_count_phase(dash.as_ptr(), 2, 0.) } }
            stroke(&shape, (e.0, e.1, e.2, if on { 1. } else { 0.4 }), if on { 2.5 } else { 1.5 });
        }
        #[unsafe(method(draggingEntered:))]
        fn entered(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation { self.glow(true); NSDragOperation::Copy }
        #[unsafe(method(draggingExited:))]
        fn exited(&self, _: Option<&ProtocolObject<dyn NSDraggingInfo>>) { self.glow(false) }
        #[unsafe(method(prepareForDragOperation:))]
        fn prepare(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> bool { self.glow(false); true }
        #[unsafe(method(performDragOperation:))]
        fn dropped(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let files: Vec<PathBuf> = info.draggingPasteboard().pasteboardItems().map(|l| l.iter().filter_map(|i| i.stringForType(unsafe { NSPasteboardTypeFileURL })).filter_map(|s| NSURL::URLWithString(&s)).filter_map(|u| u.path()).map(|p| PathBuf::from(p.to_string())).collect()).unwrap_or_default();
            if let Some(a) = boss(self.mtm()) { a.take(files) }
            true
        }
        #[unsafe(method(mouseUp:))]
        fn clicked(&self, _: &NSEvent) { if let Some(a) = boss(self.mtm()) { a.pick() } }
        #[unsafe(method(hitTest:))]
        fn hit(&self, p: NSPoint) -> *mut NSView {
            // The labels on top shouldn't swallow the click
            let hit: *mut NSView = unsafe { msg_send![super(self), hitTest: p] };
            if hit.is_null() { hit } else { let v: &NSView = self; v as *const NSView as *mut NSView }
        }
    }
);
impl DropView { fn glow(&self, on: bool) { self.ivars().set(on); self.setNeedsDisplay(true) } }

/// Each line of the open list, the space round them, and how many show before it scrolls (the half says there's more)
const LINE: f64 = 32.;
const PAD: f64 = 6.;
const SHOWN: f64 = 9.5;
struct Lines { names: Vec<String>, now: Option<usize>, hot: Cell<Option<usize>>, down: Cell<f64> }
define_class!(
    /// The list a drop-down opens, drawn to match the window.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "VenusLines"]
    #[ivars = Lines]
    struct List;
    impl List {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            let d = is_dark(&self.effectiveAppearance()) as usize;
            let (b, l) = (self.bounds(), self.ivars());
            let shape = rounded(b, 0., 14.);
            fill(&shape, PAPER[d]);
            stroke(&rounded(b, 0.5, 13.5), EDGE[d], 1.);
            shape.addClip();
            for (i, name) in l.names.iter().enumerate() {
                let y = PAD + i as f64 * LINE - l.down.get();
                if y > b.size.height || y + LINE < 0. { continue }
                let (hot, now) = (l.hot.get() == Some(i), l.now == Some(i));
                if hot { blend(&rounded(rect(PAD, y, b.size.width - 2. * PAD, LINE), 0., 9.), &SUNSET, 0.) }
                let (white, bold) = ((255, 255, 255, 1.), unsafe { NSFontWeightSemibold });
                write(name, rect(PAD + 12., y + 7.5, b.size.width - 2. * PAD - 48., 18.), if now { bold } else { unsafe { NSFontWeightMedium } }, if hot { white } else { INK[d] });
                if now { write("✓", rect(b.size.width - PAD - 26., y + 7.5, 18., 18.), bold, if hot { white } else { ROSE[d] }) }
            }
        }
    }
);
/// One line of text, cut short with "…" if it doesn't fit
fn write(s: &str, r: NSRect, weight: NSFontWeight, c: Paint) {
    let (font, colour, para) = (NSFont::systemFontOfSize_weight(13.5, weight), paint(c), NSMutableParagraphStyle::new());
    para.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    let looks: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> = NSDictionary::from_slices(unsafe { &[NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName] }, &[font.as_ref(), colour.as_ref(), para.as_ref()]);
    unsafe { ns(s).drawInRect_withAttributes(r, Some(&looks)) }
}
impl List {
    fn most(&self) -> f64 { (self.ivars().names.len() as f64 * LINE + 2. * PAD - self.bounds().size.height).max(0.) }
    fn scroll(&self, to: f64) { self.ivars().down.set(to.clamp(0., self.most())); self.setNeedsDisplay(true) }
    fn light(&self, i: Option<usize>) { if self.ivars().hot.replace(i) != i { self.setNeedsDisplay(true) } }
    /// Light a line and bring it into view
    fn go(&self, i: usize) {
        self.light(Some(i));
        let (y, h) = (i as f64 * LINE, self.bounds().size.height);
        self.scroll(self.ivars().down.get().clamp((y + LINE + 2. * PAD - h).max(0.), y))
    }
    /// Which line is `y` down from the top
    fn at(&self, y: f64) -> Option<usize> { let n = (y - PAD + self.ivars().down.get()) / LINE; (n >= 0. && (n as usize) < self.ivars().names.len()).then_some(n as usize) }
}

define_class!(
    /// A drop-down. Still the system's in every other way, so VoiceOver works with it as usual.
    #[unsafe(super(NSPopUpButton))]
    #[thread_kind = MainThreadOnly]
    #[name = "VenusDrop"]
    struct Drop;
    impl Drop {
        /// The system would run a long name under the arrow
        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            let (d, b) = (is_dark(&self.effectiveAppearance()) as usize, self.bounds());
            let c = if self.isEnabled() { INK[d] } else { DIM[d] };
            if let Some(t) = self.titleOfSelectedItem() { write(&t.to_string(), rect(7., 5.5, b.size.width - 40., 18.), unsafe { NSFontWeightMedium }, c) }
        }
        #[unsafe(method(mouseDown:))]
        fn pressed(&self, _: &NSEvent) { self.open() }
        #[unsafe(method(keyDown:))]
        fn key(&self, e: &NSEvent) { if matches!(e.keyCode(), 49 | 125 | 126) { self.open() } else { unsafe { msg_send![super(self), keyDown: e] } } }
    }
);
impl Drop {
    fn make(mtm: MainThreadMarker, r: NSRect) -> Retained<Self> { let v = Self::alloc(mtm).set_ivars(()); unsafe { msg_send![super(v), initWithFrame: r, pullsDown: false] } }
    fn open(&self) {
        let (mtm, names) = (self.mtm(), self.itemTitles().iter().map(|t| t.to_string()).collect::<Vec<_>>());
        let (Some(window), Some(card)) = (self.window(), unsafe { self.superview() }) else { return };
        if !self.isEnabled() || names.is_empty() { return }
        let from = window.convertRectToScreen(card.convertRect_toView(card.bounds(), None));
        let h = (names.len() as f64).min(SHOWN) * LINE + 2. * PAD;
        // Under its card, or over it if there isn't room
        let mut y = from.origin.y - 6. - h;
        if let Some(s) = window.screen().map(|s| s.visibleFrame()) { if y < s.origin.y { y = (from.origin.y + from.size.height + 6.).min(s.origin.y + s.size.height - h) } }
        let r = rect(from.origin.x, y, from.size.width, h);
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), r, NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel, NSBackingStoreType::Buffered, false);
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setLevel(NSPopUpMenuWindowLevel);
        let now = usize::try_from(self.indexOfSelectedItem()).ok();
        let list: Retained<List> = unsafe { msg_send![super(List::alloc(mtm).set_ivars(Lines { names, now, hot: Cell::new(None), down: Cell::new(0.) })), initWithFrame: rect(0., 0., r.size.width, h)] };
        panel.setContentView(Some(&list));
        if let Some(i) = now { list.go(i) }
        panel.orderFront(None);
        let pick = self.follow(&panel, &list);
        panel.orderOut(None);
        // What's on offer can change while it's open, if a file has just been looked at
        let Some(i) = pick.filter(|i| self.itemTitleAtIndex(*i as isize).to_string() == list.ivars().names[*i]) else { return };
        self.selectItemAtIndex(i as isize);
        unsafe { self.sendAction_to(self.action(), self.target().as_deref()) };
    }
    /// Until something's chosen or it's dismissed. The way menus work: one click to open and one to choose, or press, drag and let go.
    fn follow(&self, panel: &NSPanel, list: &List) -> Option<usize> {
        let app = NSApplication::sharedApplication(self.mtm());
        let last = list.ivars().names.len() - 1;
        let (start, mut mouse) = (NSEvent::mouseLocation(), NSEvent::mouseLocation());
        let mut moved = false;
        while app.isActive() {
            let e = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&NSDate::dateWithTimeIntervalSinceNow(0.03)), unsafe { NSEventTrackingRunLoopMode }, true);
            let at = NSEvent::mouseLocation();
            let f = panel.frame();
            let inside = at.x >= f.origin.x && at.x < f.origin.x + f.size.width && at.y >= f.origin.y && at.y < f.origin.y + f.size.height;
            let under = || if inside { list.at(f.origin.y + f.size.height - at.y) } else { None };
            // Only when it moves, so a still mouse doesn't fight the arrow keys
            if at != mouse { mouse = at; moved |= (at.x - start.x).abs() + (at.y - start.y).abs() > 4.; list.light(under()) }
            let Some(e) = e else { continue };
            match e.r#type() {
                NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::OtherMouseDown => { if !inside { return None } moved = true }
                NSEventType::LeftMouseUp => if let Some(i) = under().filter(|_| moved) { return Some(i) },
                NSEventType::LeftMouseDragged | NSEventType::MouseMoved | NSEventType::KeyUp => {}
                NSEventType::ScrollWheel => if inside {
                    list.scroll(list.ivars().down.get() - e.scrollingDeltaY() * if e.hasPreciseScrollingDeltas() { 1. } else { LINE });
                    list.light(under())
                },
                NSEventType::KeyDown => { let hot = list.ivars().hot.get(); match e.keyCode() {
                    53 | 48 => return None, // Esc, Tab
                    36 | 76 | 49 => return hot, // Return, Enter, Space
                    125 => list.go(hot.map_or(0, |i| (i + 1).min(last))),
                    126 => list.go(hot.map_or(last, |i| i.saturating_sub(1))),
                    115 | 116 => list.go(0), // Home, Page Up
                    119 | 121 => list.go(last), // End, Page Down
                    // A letter goes to the next line that starts with it
                    _ => { let c = e.charactersIgnoringModifiers().map(|c| c.to_string().to_lowercase()).unwrap_or_default();
                        let from = hot.map_or(0, |i| i + 1);
                        if let Some(i) = (0..=last).map(|i| (from + i) % (last + 1)).find(|i| !c.is_empty() && list.ivars().names[*i].to_lowercase().starts_with(&c)) { list.go(i) } }
                } }
                _ => app.sendEvent(&e),
            }
        }
        None
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VenusApp"]
    #[ivars = Ivars]
    struct App;
    unsafe impl NSObjectProtocol for App {}
    unsafe impl NSApplicationDelegate for App {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn launched(&self, _: &NSNotification) {
            #[allow(deprecated)]
            NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
            let b = self.boss();
            std::thread::spawn(move || {
                match raycast::sync() { Ok(Some(m)) | Err(m) => b.tell(News::Say(m)), Ok(None) => {} }
                if let Ok(Some(v)) = update::check(false) { b.tell(News::Newer(v, false)) }
            });
        }
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn quits(&self, _: &NSApplication) -> bool { true }
        #[unsafe(method(application:openURLs:))]
        fn open(&self, _: &NSApplication, urls: &NSArray<NSURL>) { self.take(urls.iter().filter_map(|u| u.path()).map(|p| PathBuf::from(p.to_string())).collect()) }
    }
    unsafe impl NSControlTextEditingDelegate for App {
        #[unsafe(method(controlTextDidChange:))]
        fn typed(&self, _: &NSNotification) { self.show_time() }
    }
    unsafe impl NSTextFieldDelegate for App {}
    unsafe impl NSTextDelegate for App {
        #[unsafe(method(textDidChange:))]
        fn wrote(&self, _: &NSNotification) { self.show_case() }
    }
    unsafe impl NSTextViewDelegate for App {}
    impl App {
        #[unsafe(method(news:))]
        fn news(&self, _: Option<&AnyObject>) { let l = std::mem::take(&mut *NEWS.lock().unwrap()); for n in l { self.hear(n) } }
        #[unsafe(method(go:))]
        fn go(&self, _: Option<&AnyObject>) { self.convert() }
        #[unsafe(method(pick:))]
        fn pick_menu(&self, _: Option<&AnyObject>) { self.pick() }
        #[unsafe(method(tab:))]
        fn tab(&self, b: &NSButton) { self.turn_to(b.tag() as usize) }
        #[unsafe(method(picked:))]
        fn picked_type(&self, _: Option<&AnyObject>) { self.picked() }
        #[unsafe(method(styled:))]
        fn styled(&self, _: Option<&AnyObject>) { self.show_case() }
        #[unsafe(method(copyText:))]
        fn copy_text(&self, _: Option<&AnyObject>) { copy(&self.ui().changed.string().to_string()) }
        #[unsafe(method(reveal:))]
        fn reveal(&self, _: Option<&AnyObject>) {
            let l: Vec<_> = self.ivars().saved.borrow().iter().map(|p| NSURL::fileURLWithPath(&ns(&p.to_string_lossy()))).collect();
            NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&l));
        }
        #[unsafe(method(addRaycast:))]
        fn add_raycast(&self, _: Option<&AnyObject>) { let b = self.boss(); std::thread::spawn(move || b.tell(News::Say(raycast::install().unwrap_or_else(|e| e)))); }
        #[unsafe(method(addCommand:))]
        fn add_command(&self, _: Option<&AnyObject>) { self.alert("Command line", &raycast::link().unwrap_or_else(|e| e)) }
        #[unsafe(method(copyMcp:))]
        fn copy_mcp(&self, _: Option<&AnyObject>) { copy(&raycast::mcp_setup()); self.alert("Copied", "Paste this into your assistant's MCP settings. For Claude Desktop that's Settings, Developer, Edit Config.") }
        #[unsafe(method(checkUpdate:))]
        fn check_update(&self, _: Option<&AnyObject>) {
            let b = self.boss();
            std::thread::spawn(move || b.tell(match update::check(true) { Ok(Some(v)) => News::Newer(v, true), Ok(None) => News::Newer(String::new(), true), Err(e) => News::Say(e) }));
        }
        #[unsafe(method(daily:))]
        fn daily(&self, i: &NSMenuItem) { let on = !update::daily(); update::set_daily(on); i.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff }) }
        #[unsafe(method(getUpdate:))]
        fn get_update(&self, _: Option<&AnyObject>) {
            let (u, v) = (self.ui(), self.ivars().version.borrow().clone());
            u.update.setEnabled(false);
            u.go.setEnabled(false);
            self.turn_to(0);
            self.say(&format!("Getting Venus {v}. It reopens by itself when it's ready."));
            let b = self.boss();
            std::thread::spawn(move || b.tell(News::Updated(update::install(&v))));
        }
        /// The Mac's own About window, with who made it and what it's made with
        #[unsafe(method(about:))]
        fn about(&self, _: Option<&AnyObject>) {
            let all = NSMutableAttributedString::new();
            let para = NSMutableParagraphStyle::new();
            para.setAlignment(NSTextAlignment::Center);
            para.setParagraphSpacing(6.);
            let small = NSFont::systemFontOfSize(11.);
            let put = |words: &str, link: Option<&str>| {
                let colour = NSColor::labelColor();
                let looks: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> = NSDictionary::from_slices(unsafe { &[NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName] }, &[small.as_ref(), colour.as_ref(), para.as_ref()]);
                let piece = NSMutableAttributedString::from_attributed_nsstring(&*unsafe { NSAttributedString::new_with_attributes(&ns(words), &looks) });
                if let Some(u) = link.and_then(|l| NSURL::URLWithString(&ns(l))) { unsafe { piece.addAttribute_value_range(NSLinkAttributeName, &u, NSRange::new(0, words.encode_utf16().count())) } }
                all.appendAttributedString(&piece);
            };
            put("Made by Elliott Fourie\n", None);
            put("github.com/E-Fourie/Venus\n", Some("https://github.com/E-Fourie/Venus"));
            put("Free and open source under the ", None);
            put("MIT licence", Some("https://github.com/E-Fourie/Venus/blob/main/LICENSE"));
            put(". CAD files are read and written by ", None);
            put("Open CASCADE Technology", Some("https://dev.opencascade.org"));
            put(" (LGPL 2.1 with its exception). All the licences are under Venus, Licences.", None);
            let o: Retained<NSDictionary<NSAboutPanelOptionKey, AnyObject>> = NSDictionary::from_slices(&[unsafe { NSAboutPanelOptionCredits }], &[all.as_ref()]);
            unsafe { NSApplication::sharedApplication(self.mtm()).orderFrontStandardAboutPanelWithOptions(&o) };
        }
        #[unsafe(method(licences:))]
        fn licences(&self, _: Option<&AnyObject>) {
            if let Some(p) = NSBundle::mainBundle().resourcePath() { NSWorkspace::sharedWorkspace().openURL(&NSURL::fileURLWithPath(&ns(&format!("{p}/licences")))); }
        }
        #[unsafe(method(website:))]
        fn website(&self, _: Option<&AnyObject>) { if let Some(u) = NSURL::URLWithString(&ns("https://github.com/E-Fourie/Venus/releases/latest")) { NSWorkspace::sharedWorkspace().openURL(&u); } }
    }
);

fn ns(s: &str) -> Retained<NSString> { NSString::from_str(s) }
fn copy(s: &str) { let p = NSPasteboard::generalPasteboard(); p.clearContents(); p.setString_forType(&ns(s), unsafe { NSPasteboardTypeString }); }
fn boss(mtm: MainThreadMarker) -> Option<Retained<App>> { NSApplication::sharedApplication(mtm).delegate().and_then(|d| { let o: Retained<AnyObject> = d.into(); o.downcast::<App>().ok() }) }
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect { NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)) }

impl App {
    fn ui(&self) -> &Ui { self.ivars().ui.get().expect("built before anything can happen") }
    fn boss(&self) -> Boss { Boss(objc2::Message::retain(self)) }
    fn turn_to(&self, n: usize) {
        let u = self.ui();
        for (i, (p, t)) in u.pages.iter().zip(&u.tabs).enumerate() { p.setHidden(i != n); t.choose(i == n) }
        // Ready to type, on the pages where that's the first thing you do
        match n { 1 => { u._window.makeFirstResponder(Some(&u.words)); } 2 => { u._window.makeFirstResponder(Some(&u.when)); } _ => {} }
    }
    fn say(&self, s: &str) { self.ui().status.setStringValue(&ns(s)) }
    fn alert(&self, title: &str, body: &str) { let a = NSAlert::new(self.mtm()); a.setMessageText(&ns(title)); a.setInformativeText(&ns(body)); a.runModal(); }
    fn pick(&self) {
        let p = NSOpenPanel::openPanel(self.mtm());
        p.setAllowsMultipleSelection(true);
        if p.runModal() == NSModalResponseOK { self.take(p.URLs().iter().filter_map(|u| u.path()).map(|p| PathBuf::from(p.to_string())).collect()) }
    }
    /// New files: find out what they can become, away from the main thread.
    fn take(&self, files: Vec<PathBuf>) {
        if files.is_empty() { return }
        let b = self.boss();
        std::thread::spawn(move || {
            let c = choices(&files);
            let known: Vec<PathBuf> = c["files"].as_array().into_iter().flatten().filter_map(|f| f["path"].as_str()).map(PathBuf::from).collect();
            let mut l: Vec<(String, String)> = c["types"].as_array().into_iter().flatten().filter_map(|t| Some((t["id"].as_str()?.into(), format!("{}  –  {}", t["name"].as_str()?, t["note"].as_str()?)))).collect();
            if known.iter().any(|f| types::kind(f) == Some(Kind::Dna)) { l.extend(dna::ACTS.iter().map(|(id, name, note, _)| (format!("dna:{id}"), format!("{name}  –  {note}")))) }
            let pdfs = known.iter().any(|f| types::kind(f) == Some(Kind::Pdf));
            if pdfs { l.splice(0..0, pdf::ACTS.iter().map(|(id, name, note, _)| (format!("pdf:{id}"), format!("{name}  –  {note}")))); }
            let mixed = c["mixed"].as_str().map(str::to_string);
            // All of them, with any Venus can't read, so nothing is left out without saying so
            let shown = if mixed.is_some() && !known.is_empty() { l.clear(); files } else { known };
            if c["together"] == true { l.insert(if pdfs && mixed.is_none() { 0 } else { l.len() }, ("combined".into(), "One PDF  –  all of them, in name order".into())) }
            b.tell(News::Types(shown, l, mixed));
        });
    }
    fn hear(&self, n: News) {
        let u = self.ui();
        match n {
            News::Say(s) => self.say(&s),
            News::Newer(v, aloud) => {
                if v.is_empty() { return self.alert("Venus is up to date", concat!("You have version ", env!("CARGO_PKG_VERSION"), ".")) }
                u.update.setTitle(&ns(&format!("Update to {v}")));
                u.update.setHidden(false);
                *self.ivars().version.borrow_mut() = v.clone();
                if aloud { self.turn_to(0); self.say(&format!("Venus {v} is out.")) }
            }
            News::Updated(Ok(app)) => { update::reopen(&app); NSApplication::sharedApplication(self.mtm()).terminate(None) }
            News::Updated(Err(e)) => { u.update.setEnabled(true); u.go.setEnabled(self.chosen().is_some()); self.say(&e) }
            News::Types(files, l, mixed) => {
                if files.is_empty() { return self.say("Venus can't convert that type of file.") }
                let name = files[0].file_name().unwrap_or_default().to_string_lossy().into_owned();
                u.title.setStringValue(&ns(&if files.len() == 1 { name } else if mixed.is_some() { format!("{} files of different types", files.len()) } else { format!("{} {} files", files.len(), types::same(&types::ext(&files[0])).to_uppercase()) }));
                u.note.setStringValue(&ns("Drop others here to change them"));
                u.to.removeAllItems();
                for (_, t) in &l { u.to.addItemWithTitle(&ns(t)) }
                let images = files.iter().all(|f| types::kind(f) == Some(Kind::Image));
                if images { u.to.addItemWithTitle(&ns("Same type  –  only change the size")) }
                let any = images || !l.is_empty();
                if !any { u.to.addItemWithTitle(&ns("Select files of the same type")); u.size.setStringValue(&ns("")); u.size.setEnabled(false) }
                u.to.setEnabled(any);
                u.go.setEnabled(any);
                u.show.setHidden(true);
                *self.ivars().ids.borrow_mut() = l.into_iter().map(|x| x.0).chain(images.then(|| "same".into())).collect();
                *self.ivars().files.borrow_mut() = files;
                self.picked();
                self.say(mixed.as_deref().unwrap_or("Copies are saved next to the originals."));
            }
            News::Done(saved, failed) => {
                unsafe { u.busy.stopAnimation(None) };
                u.go.setEnabled(true);
                u.show.setHidden(saved.is_empty());
                let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let mut s = match saved.len() { 0 => String::new(), 1 => format!("Saved {}. ", name(&saved[0])), n => format!("Saved {n} files. ") };
                if let Some((f, why)) = failed.first() { s += &if failed.len() == 1 { format!("{}: {why}", name(f)) } else { format!("{} didn't work. {why}", failed.len()) } }
                self.say(s.trim());
                *self.ivars().saved.borrow_mut() = saved;
            }
        }
    }
    fn chosen(&self) -> Option<String> { usize::try_from(self.ui().to.indexOfSelectedItem()).ok().and_then(|i| self.ivars().ids.borrow().get(i).cloned()) }
    /// The second line asks for whatever goes with what's chosen: a size, pages, or nothing.
    fn picked(&self) {
        let u = self.ui();
        let Some(to) = self.chosen() else { return };
        let images = self.ivars().files.borrow().iter().any(|f| types::kind(f) == Some(Kind::Image));
        let (name, hint, on) = match to.strip_prefix("pdf:").and_then(|t| pdf::ACTS.iter().find(|a| a.0 == t)).map(|a| a.3) {
            Some("size") => ("Size", "Best balance, or a limit like 2 MB", true),
            Some("pages") => ("Pages", "1-3, 5", true),
            Some(_) => ("Size", "Not needed for this", false),
            None if images && to != "combined" => ("Size", SIZES, true),
            None => ("Size", "For images", false),
        };
        // What was typed for one thing makes no sense for another
        if u.size.placeholderString().is_none_or(|p| p.to_string() != hint) { u.size.setStringValue(&ns("")) }
        u.asks.setStringValue(&ns(name));
        u.size.setPlaceholderString(Some(&ns(hint)));
        u.size.setEnabled(on);
        u.go.setTitle(&ns(if to.contains(':') { "Go" } else { "Convert" }));
    }
    fn convert(&self) {
        let u = self.ui();
        let files = self.ivars().files.borrow().clone();
        let Some(to) = self.chosen() else { return };
        let size = u.size.stringValue().to_string();
        let mut o = Options::default();
        let act = match to.strip_prefix("pdf:").map(|t| pdf::act(t, &size)) { Some(Err(e)) => return self.say(&e), Some(Ok(a)) => Some(a), None => None };
        if act.is_none() && !size.trim().is_empty() { match parse_size(&size) { Ok(r) => o.resize = Some(r), Err(e) => return self.say(&e) } }
        if to == "same" && o.resize.is_none() { return self.say("Type a size first: 50%, 1200, 1200x800 or 500 KB.") }
        u.go.setEnabled(false);
        u.show.setHidden(true);
        unsafe { u.busy.startAnimation(None) };
        self.say(if act.is_some() || to.starts_with("dna:") { "Working…" } else { "Converting…" });
        let b = self.boss();
        std::thread::spawn(move || {
            let (saved, failed) = if let Some(a) = act {
                let l: Vec<_> = files.into_iter().filter(|f| types::kind(f) == Some(Kind::Pdf)).collect();
                edit(&l, &a, &o)
            } else if let Some(a) = to.strip_prefix("dna:") {
                let l: Vec<_> = files.into_iter().filter(|f| types::kind(f) == Some(Kind::Dna)).collect();
                change(&l, a, &o)
            } else if to == "combined" {
                let l: Vec<_> = files.iter().filter(|f| matches!(types::kind(f), Some(Kind::Image | Kind::Pdf))).cloned().collect();
                match combine(&l, &o) { Ok(p) => (vec![p], vec![]), Err(e) => (vec![], vec![(l[0].clone(), e)]) }
            } else {
                // Of a mixed lot, only those that can become it
                let l: Vec<_> = files.into_iter().filter(|f| if to == "same" { types::kind(f) == Some(Kind::Image) } else { types::targets(f).contains(&to.as_str()) }).collect();
                let (mut done, many) = (0, l.len());
                all(&l, (to != "same").then_some(to.as_str()), &o, |_, _| { done += 1; if done < many { b.tell(News::Say(format!("Converting… {done} of {many} done"))) } })
            };
            b.tell(News::Done(saved, failed));
        });
    }
    fn show_case(&self) {
        let u = self.ui();
        let i = u.style.indexOfSelectedItem().max(0) as usize;
        if let Ok(t) = text::change(&u.words.string().to_string(), text::STYLES[i].0) { u.changed.setString(&ns(&t)) }
    }
    fn show_time(&self) {
        let u = self.ui();
        let q = u.when.stringValue().to_string();
        let lines: Vec<Vec<String>> = match time::read(if q.trim().is_empty() { "now" } else { &q }, chrono::Utc::now(), time::home()) {
            Err(e) => vec![vec![e]],
            Ok(m) => std::iter::once(m.from).chain(places(&m)).map(|z| { let s = time::show(&m, z); vec![s.place, s.time, s.date] }).chain(m.note.clone().map(|n| vec![n])).collect(),
        };
        let para = NSMutableParagraphStyle::new();
        para.setMinimumLineHeight(28.);
        let stop = |x: f64| unsafe { NSTextTab::initWithTextAlignment_location_options(NSTextTab::alloc(), NSTextAlignment::Left, x, &NSDictionary::new()) };
        para.setTabStops(Some(&NSArray::from_retained_slice(&[stop(136.), stop(248.)])));
        let all = NSMutableAttributedString::new();
        for (n, line) in lines.iter().enumerate() {
            for (i, part) in line.iter().enumerate() {
                let words = format!("{}{part}", if i > 0 { "\t" } else if n > 0 { "\n" } else { "" });
                let font = if i == 1 { NSFont::systemFontOfSize_weight(14., unsafe { NSFontWeightSemibold }) } else { NSFont::systemFontOfSize(14.) };
                let colour = tone(if i == 2 { DIM } else { INK });
                let looks: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> = NSDictionary::from_slices(unsafe { &[NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName] }, &[font.as_ref(), colour.as_ref(), para.as_ref()]);
                let piece = unsafe { NSAttributedString::new_with_attributes(&ns(&words), &looks) };
                all.appendAttributedString(&piece);
            }
        }
        u.zones.setAttributedStringValue(&all);
    }

    fn build(&self) {
        let mtm = self.mtm();
        let label = |s: &str, r: NSRect, size: f64, c: [Paint; 2]| {
            let l = NSTextField::wrappingLabelWithString(&ns(s), mtm);
            l.setFrame(r);
            l.setFont(Some(&NSFont::systemFontOfSize(size)));
            l.setTextColor(Some(&tone(c)));
            l.setSelectable(false);
            l
        };
        let card = |r: NSRect, radius: f64| Skin::make(mtm, r, Look::Card, radius);
        // One line of settings: its name, then what goes on the right
        let row = |page: &Skin, y: f64, name: &str| {
            let c = card(rect(M, y, IN, 44.), 14.);
            let l = label(name, rect(14., 13., 84., 18.), 13.5, DIM);
            c.addSubview(&l);
            page.addSubview(&c);
            (c, l)
        };
        let popup = |c: &Skin| {
            let knob = Skin::make(mtm, rect(IN - 37., 9., 26., 26.), Look::Track, 13.);
            if let Some(i) = NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns("chevron.down"), None) {
                let v = NSImageView::imageViewWithImage(&i, mtm);
                v.setFrame(rect(6., 6., 14., 14.));
                v.setContentTintColor(Some(&tone(ROSE)));
                knob.addSubview(&v);
            }
            c.addSubview(&knob);
            let p = Drop::make(mtm, rect(96., 8., IN - 108., 28.));
            p.setBordered(false);
            p.setFont(Some(&NSFont::systemFontOfSize_weight(13.5, unsafe { NSFontWeightMedium })));
            if let Some(cell) = p.cell().and_then(|c| c.downcast::<NSPopUpButtonCell>().ok()) { cell.setArrowPosition(NSPopUpArrowPosition::NoArrow) }
            c.addSubview(&p);
            p
        };
        let field = |c: &Skin, r: NSRect, size: f64, hint: &str| {
            let f = NSTextField::initWithFrame(NSTextField::alloc(mtm), r);
            f.setBordered(false);
            f.setDrawsBackground(false);
            f.setFocusRingType(NSFocusRingType::None); // the card is its outline
            f.setFont(Some(&NSFont::systemFontOfSize(size)));
            f.setTextColor(Some(&tone(INK)));
            f.setPlaceholderString(Some(&ns(hint)));
            c.addSubview(&f);
            f
        };

        let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), rect(0., 0., W, H), NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::FullSizeContentView, NSBackingStoreType::Buffered, false) };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&ns("Venus"));
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setTitlebarAppearsTransparent(true);
        let sky = Skin::make(mtm, rect(0., 0., W, H), Look::Sky, 0.);
        let pages: Vec<_> = (0..3).map(|_| { let p = Skin::make(mtm, rect(0., 0., W, H), Look::Clear, 0.); sky.addSubview(&p); p }).collect();
        // The tabs, below the title bar, which keeps clicks on itself for moving the window
        let track = Skin::make(mtm, rect((W - 216.) / 2., 36., 216., 32.), Look::Track, 16.);
        let tabs: Vec<_> = ["Files", "Text", "Time"].iter().enumerate().map(|(i, t)| {
            let b = Pill::make(self, t, rect(3. + 70. * i as f64, 3., 70., 26.), Kindness::Tab, sel!(tab:));
            b.setTag(i as isize);
            track.addSubview(&b);
            b
        }).collect();
        sky.addSubview(&track);

        // Files
        let v = &pages[0];
        let drop: Retained<DropView> = unsafe { msg_send![super(DropView::alloc(mtm).set_ivars(Cell::new(false))), initWithFrame: rect(M, 84., IN, 196.)] };
        drop.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        let icon = NSImageView::initWithFrame(NSImageView::alloc(mtm), rect((IN - 84.) / 2., 24., 84., 84.));
        icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        if let Some(i) = NSImage::imageNamed(unsafe { NSImageNameApplicationIcon }) { icon.setImage(Some(&i)) }
        drop.addSubview(&icon);
        let title = label("Drop files here", rect(16., 116., IN - 32., 22.), 17., INK);
        title.setFont(Some(&NSFont::systemFontOfSize_weight(17., unsafe { NSFontWeightSemibold })));
        let note = label("or click to choose: images, documents, PDFs, DNA, 3D models", rect(16., 142., IN - 32., 18.), 12.5, DIM);
        for l in [&title, &note] { l.setAlignment(NSTextAlignment::Center); l.setMaximumNumberOfLines(1); l.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle); drop.addSubview(l) }
        v.addSubview(&drop);
        let to = popup(&row(v, 292., "Do this").0);
        unsafe { to.setTarget(Some(self)); to.setAction(Some(sel!(picked:))) };
        to.addItemWithTitle(&ns("Drop a file first"));
        to.setEnabled(false);
        let (line, asks) = row(v, 344., "Size");
        let size = field(&line, rect(103., 13., IN - 116., 19.), 13.5, "For images");
        size.setEnabled(false);
        let status = label("", rect(M + 4., 396., IN - 8., 34.), 12.5, DIM);
        v.addSubview(&status);
        let go = Pill::make(self, "Convert", rect(W - M - 120., 442., 120., 38.), Kindness::Go, sel!(go:));
        go.setKeyEquivalent(&ns("\r"));
        go.setEnabled(false);
        v.addSubview(&go);
        let show = Pill::make(self, "Show in Finder", rect(W - M - 264., 442., 136., 38.), Kindness::Soft, sel!(reveal:));
        show.setHidden(true);
        v.addSubview(&show);
        let update = Pill::make(self, "Update", rect(M, 442., 136., 38.), Kindness::Soft, sel!(getUpdate:));
        update.setHidden(true);
        v.addSubview(&update);
        let busy = NSProgressIndicator::initWithFrame(NSProgressIndicator::alloc(mtm), rect(W - M - 150., 452., 18., 18.));
        busy.setStyle(NSProgressIndicatorStyle::Spinning);
        busy.setDisplayedWhenStopped(false);
        v.addSubview(&busy);

        // Text
        let v = &pages[1];
        let area = |y: f64, edit: bool| {
            let c = card(rect(M, y, IN, 142.), 18.);
            let s = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(8., 8., IN - 16., 126.));
            s.setHasVerticalScroller(true);
            s.setScrollerStyle(NSScrollerStyle::Overlay);
            s.setBorderType(NSBorderType::NoBorder);
            s.setDrawsBackground(false);
            let t = NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0., 0., IN - 16., 126.));
            t.setDrawsBackground(false);
            t.setFont(Some(&NSFont::systemFontOfSize(14.)));
            t.setTextColor(Some(&tone(INK)));
            t.setInsertionPointColor(Some(&tone(ROSE)));
            t.setTextContainerInset(NSSize::new(3., 6.));
            t.setRichText(false);
            t.setEditable(edit);
            t.setAutomaticQuoteSubstitutionEnabled(false);
            t.setAutomaticDashSubstitutionEnabled(false);
            t.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
            t.setVerticallyResizable(true);
            s.setDocumentView(Some(&t));
            c.addSubview(&s);
            v.addSubview(&c);
            t
        };
        let words = area(84., true);
        words.setDelegate(Some(ProtocolObject::from_ref(self)));
        let style = popup(&row(v, 236., "Style").0);
        for (_, n, _) in text::STYLES { style.addItemWithTitle(&ns(n)) }
        unsafe { style.setTarget(Some(self)); style.setAction(Some(sel!(styled:))) };
        let changed = area(290., false);
        v.addSubview(&Pill::make(self, "Copy", rect(W - M - 100., 442., 100., 38.), Kindness::Go, sel!(copyText:)));

        // Time
        let v = &pages[2];
        let c = card(rect(M, 84., IN, 48.), 16.);
        let when = field(&c, rect(14., 13., IN - 28., 22.), 16., "3pm Friday Sydney to London");
        unsafe { when.setDelegate(Some(ProtocolObject::from_ref(self))) };
        v.addSubview(&c);
        let c = card(rect(M, 144., IN, 336.), 18.);
        let zones = label("", rect(14., 12., IN - 28., 312.), 14., INK);
        zones.setSelectable(true);
        zones.setAllowsEditingTextAttributes(true); // keeps the columns' looks while text is being selected
        c.addSubview(&zones);
        v.addSubview(&c);

        window.setContentView(Some(&sky));
        window.center();
        window.makeKeyAndOrderFront(None);
        let _ = self.ivars().ui.set(Ui { _window: window, title, note, to, size, asks, go: go.into_super(), busy, status, show: show.into_super(), update: update.into_super(), pages, tabs, words, style, changed, when, zones });
        self.turn_to(0);
        self.show_time();
        self.menu();
    }
    fn menu(&self) {
        let mtm = self.mtm();
        let bar = NSMenu::new(mtm);
        let sub = |name: &str| { let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns(name)); let i = NSMenuItem::new(mtm); i.setSubmenu(Some(&m)); bar.addItem(&i); m };
        // No target: whoever is in front answers, which is how copy and paste reach the text boxes
        let add = |m: &NSMenu, name: &str, a: Sel, key: &str, mine: bool| unsafe { let i = NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(name), Some(a), &ns(key)); if mine { i.setTarget(Some(self)) } m.addItem(&i) };
        let line = |m: &NSMenu| m.addItem(&NSMenuItem::separatorItem(mtm));
        let m = sub("Venus");
        add(&m, "About Venus", sel!(about:), "", true);
        add(&m, "Licences", sel!(licences:), "", true);
        add(&m, "Check for Updates…", sel!(checkUpdate:), "", true);
        add(&m, "Check Once a Day", sel!(daily:), "", true);
        if let Some(i) = m.itemWithTitle(&ns("Check Once a Day")) { i.setState(if update::daily() { NSControlStateValueOn } else { NSControlStateValueOff }) }
        add(&m, "What's New", sel!(website:), "", true);
        line(&m);
        add(&m, "Add to Raycast", sel!(addRaycast:), "", true);
        add(&m, "Add the \"venus\" Command", sel!(addCommand:), "", true);
        add(&m, "Copy MCP Settings", sel!(copyMcp:), "", true);
        line(&m);
        add(&m, "Hide Venus", sel!(hide:), "h", false);
        add(&m, "Quit Venus", sel!(terminate:), "q", false);
        let m = sub("File");
        add(&m, "Open…", sel!(pick:), "o", true);
        add(&m, "Close", sel!(performClose:), "w", false);
        let m = sub("Edit");
        for (n, a, k) in [("Undo", sel!(undo:), "z"), ("Cut", sel!(cut:), "x"), ("Copy", sel!(copy:), "c"), ("Paste", sel!(paste:), "v"), ("Select All", sel!(selectAll:), "a")] { add(&m, n, a, k, false) }
        NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
    }
}

pub fn open() {
    let mtm = MainThreadMarker::new().expect("starts on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let me: Retained<App> = { let a = App::alloc(mtm).set_ivars(Ivars::default()); unsafe { msg_send![super(a), init] } };
    app.setDelegate(Some(ProtocolObject::from_ref(&*me)));
    me.build();
    app.run();
}
