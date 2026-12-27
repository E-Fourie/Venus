//! The window. Plain AppKit, so there's no web page or framework in memory, and closing it quits.
use crate::convert::{combine, parse_size, Options};
use crate::types::{self, Kind};
use crate::{all, choices, places, raycast, text, time};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{OnceCell, RefCell};
use std::path::PathBuf;
use std::sync::Mutex;

const W: f64 = 460.;
const H: f64 = 430.;

struct Ui { _window: Retained<NSWindow>, title: Retained<NSTextField>, note: Retained<NSTextField>, to: Retained<NSPopUpButton>, size: Retained<NSTextField>, go: Retained<NSButton>, busy: Retained<NSProgressIndicator>, status: Retained<NSTextField>, show: Retained<NSButton>,
    words: Retained<NSTextView>, style: Retained<NSPopUpButton>, changed: Retained<NSTextView>, when: Retained<NSTextField>, zones: Retained<NSTextField> }
#[derive(Default)]
struct Ivars { ui: OnceCell<Ui>, files: RefCell<Vec<PathBuf>>, ids: RefCell<Vec<String>>, saved: RefCell<Vec<PathBuf>> }

/// What a background job has to say, picked up on the main thread.
enum News { Done(Vec<PathBuf>, Vec<(PathBuf, String)>), Say(String), Types(Vec<PathBuf>, Vec<(String, String)>) }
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

define_class!(
    /// Where files are dropped. Clicking it chooses some instead.
    #[unsafe(super(NSBox))]
    #[thread_kind = MainThreadOnly]
    #[name = "VenusDropView"]
    struct DropView;
    impl DropView {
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
impl DropView { fn glow(&self, on: bool) { let c = if on { rose() } else { NSColor::separatorColor() }; self.setBorderColor(&c); self.setBorderWidth(if on { 3. } else { 1. }) } }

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
            std::thread::spawn(move || match raycast::sync() { Ok(Some(m)) | Err(m) => b.tell(News::Say(m)), Ok(None) => {} });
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
        #[unsafe(method(website:))]
        fn website(&self, _: Option<&AnyObject>) { if let Some(u) = NSURL::URLWithString(&ns("https://github.com/E-Fourie/Venus/releases/latest")) { NSWorkspace::sharedWorkspace().openURL(&u); } }
    }
);

fn ns(s: &str) -> Retained<NSString> { NSString::from_str(s) }
/// Venus rose, lighter on dark so it stays readable
fn rose() -> Retained<NSColor> { NSColor::colorWithSRGBRed_green_blue_alpha(0.89, 0.35, 0.40, 1.) }
fn copy(s: &str) { let p = NSPasteboard::generalPasteboard(); p.clearContents(); p.setString_forType(&ns(s), unsafe { NSPasteboardTypeString }); }
fn boss(mtm: MainThreadMarker) -> Option<Retained<App>> { NSApplication::sharedApplication(mtm).delegate().and_then(|d| { let o: Retained<AnyObject> = d.into(); o.downcast::<App>().ok() }) }
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect { NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)) }

impl App {
    fn ui(&self) -> &Ui { self.ivars().ui.get().expect("built before anything can happen") }
    fn boss(&self) -> Boss { Boss(objc2::Message::retain(self)) }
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
            if known.iter().filter(|f| types::kind(f) == Some(Kind::Image)).count() > 1 { l.push(("combined".into(), "One PDF  –  all the images, one per page".into())) }
            b.tell(News::Types(known, l));
        });
    }
    fn hear(&self, n: News) {
        let u = self.ui();
        match n {
            News::Say(s) => self.say(&s),
            News::Types(files, l) => {
                if files.is_empty() { return self.say("Venus can't convert that type of file.") }
                let name = files[0].file_name().unwrap_or_default().to_string_lossy().into_owned();
                u.title.setStringValue(&ns(&if files.len() == 1 { name } else { format!("{} files", files.len()) }));
                u.note.setStringValue(&ns("Drop others here to change them"));
                u.to.removeAllItems();
                for (_, t) in &l { u.to.addItemWithTitle(&ns(t)) }
                let images = files.iter().any(|f| types::kind(f) == Some(Kind::Image));
                if images { u.to.addItemWithTitle(&ns("Same type  –  only change the size")) }
                u.size.setEnabled(images);
                u.to.setEnabled(true);
                u.go.setEnabled(true);
                u.show.setHidden(true);
                *self.ivars().ids.borrow_mut() = l.into_iter().map(|x| x.0).chain(images.then(|| "same".into())).collect();
                *self.ivars().files.borrow_mut() = files;
                self.say("Copies are saved next to the originals.");
            }
            News::Done(saved, failed) => {
                unsafe { u.busy.stopAnimation(None) };
                u.go.setEnabled(true);
                u.show.setHidden(saved.is_empty());
                let name = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let mut s = match saved.len() { 0 => String::new(), 1 => format!("Saved {}. ", name(&saved[0])), n => format!("Saved {n} files. ") };
                if let Some((f, why)) = failed.first() { s += &if failed.len() == 1 { format!("{}: {why}", name(f)) } else { format!("{} couldn't be converted. {why}", failed.len()) } }
                self.say(s.trim());
                *self.ivars().saved.borrow_mut() = saved;
            }
        }
    }
    fn convert(&self) {
        let u = self.ui();
        let files = self.ivars().files.borrow().clone();
        let Some(to) = usize::try_from(u.to.indexOfSelectedItem()).ok().and_then(|i| self.ivars().ids.borrow().get(i).cloned()) else { return };
        let size = u.size.stringValue().to_string();
        let mut o = Options::default();
        if !size.trim().is_empty() { match parse_size(&size) { Ok(r) => o.resize = Some(r), Err(e) => return self.say(&e) } }
        if to == "same" && o.resize.is_none() { return self.say("Type a size first: 50%, 1200, 1200x800 or 500 KB.") }
        u.go.setEnabled(false);
        u.show.setHidden(true);
        unsafe { u.busy.startAnimation(None) };
        self.say("Converting…");
        let b = self.boss();
        std::thread::spawn(move || {
            let (saved, failed) = if to == "combined" {
                let l: Vec<_> = files.iter().filter(|f| types::kind(f) == Some(Kind::Image)).cloned().collect();
                match combine(&l, &o) { Ok(p) => (vec![p], vec![]), Err(e) => (vec![], vec![(l[0].clone(), e)]) }
            } else {
                // Of a mixed lot, only those that can become it
                let l: Vec<_> = files.into_iter().filter(|f| if to == "same" { types::kind(f) == Some(Kind::Image) } else { types::targets(f).contains(&to.as_str()) }).collect();
                all(&l, (to != "same").then_some(to.as_str()), &o, |_, _| {})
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
        let s = match time::read(if q.trim().is_empty() { "now" } else { &q }, chrono::Utc::now(), time::home()) {
            Err(e) => e,
            Ok(m) => std::iter::once(m.from).chain(places(&m)).map(|z| { let s = time::show(&m, z); format!("{}\t{}\t{}", s.place, s.time, s.date) }).chain(m.note.clone()).collect::<Vec<_>>().join("\n"),
        };
        u.zones.setStringValue(&ns(&s));
    }

    fn build(&self) {
        let mtm = self.mtm();
        let label = |s: &str, r: NSRect, size: f64, bold: bool, dim: bool| {
            let l = NSTextField::wrappingLabelWithString(&ns(s), mtm);
            l.setFrame(r);
            let f = if bold { NSFont::boldSystemFontOfSize(size) } else { NSFont::systemFontOfSize(size) };
            l.setFont(Some(&f));
            if dim { l.setTextColor(Some(&NSColor::secondaryLabelColor())) }
            l
        };
        let button = |s: &str, r: NSRect, a: Sel| { let b = unsafe { NSButton::buttonWithTitle_target_action(&ns(s), Some(self), Some(a), mtm) }; b.setFrame(r); b };
        let popup = |r: NSRect| { let p = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), r, false); p };
        let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), rect(0., 0., W, H), NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable, NSBackingStoreType::Buffered, false) };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&ns("Venus"));
        let tabs = NSTabView::initWithFrame(NSTabView::alloc(mtm), rect(10., 8., W - 20., H - 16.));
        let (w, h) = (W - 44., H - 64.); // inside a tab
        let page = |name: &str| { let v = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., w, h)); let i = NSTabViewItem::new(); i.setLabel(&ns(name)); i.setView(Some(&v)); tabs.addTabViewItem(&i); v };

        // Files
        let v = page("Files");
        let drop: Retained<DropView> = unsafe { msg_send![DropView::alloc(mtm), initWithFrame: rect(8., h - 170., w - 16., 160.)] };
        drop.setBoxType(NSBoxType::Custom);
        drop.setTitlePosition(NSTitlePosition::NoTitle);
        drop.setCornerRadius(14.);
        drop.setFillColor(&NSColor::controlBackgroundColor());
        drop.glow(false);
        drop.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        let icon = NSImageView::initWithFrame(NSImageView::alloc(mtm), rect((w - 72.) / 2., h - 90., 56., 56.));
        if let Some(i) = NSImage::imageNamed(unsafe { NSImageNameApplicationIcon }) { icon.setImage(Some(&i)) }
        let inside = |y: f64, hh: f64| rect(8., y, w - 44., hh);
        let title = label("Drop files here", inside(44., 22.), 15., true, false);
        let note = label("or click to choose. Images, documents, PDFs and 3D models.", inside(20., 18.), 12., false, true);
        for l in [&title, &note] { l.setAlignment(NSTextAlignment::Center); l.setMaximumNumberOfLines(1); l.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle); drop.addSubview(l) }
        icon.setFrame(rect((w - 16. - 60.) / 2., 76., 56., 56.));
        drop.addSubview(&icon);
        v.addSubview(&drop);
        let y = h - 212.;
        v.addSubview(&label("Convert to", rect(8., y + 3., 76., 18.), 13., false, false));
        let to = popup(rect(86., y - 2., w - 94., 26.));
        to.setEnabled(false);
        v.addSubview(&to);
        v.addSubview(&label("Size", rect(8., y - 33., 76., 18.), 13., false, false));
        let size = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(89., y - 35., w - 100., 23.));
        size.setPlaceholderString(Some(&ns("As it is, or 50%, 1200, 1200x800, 500 KB")));
        size.setEnabled(false);
        v.addSubview(&size);
        let go = button("Convert", rect(w - 108., y - 78., 104., 32.), sel!(go:));
        go.setKeyEquivalent(&ns("\r"));
        go.setEnabled(false);
        v.addSubview(&go);
        let show = button("Show in Finder", rect(w - 240., y - 78., 132., 32.), sel!(reveal:));
        show.setHidden(true);
        v.addSubview(&show);
        let busy = NSProgressIndicator::initWithFrame(NSProgressIndicator::alloc(mtm), rect(w - 134., y - 71., 18., 18.));
        busy.setStyle(NSProgressIndicatorStyle::Spinning);
        busy.setDisplayedWhenStopped(false);
        v.addSubview(&busy);
        let status = label("", rect(8., 6., w - 16., 52.), 12., false, true);
        v.addSubview(&status);

        // Text
        let v = page("Text");
        let area = |r: NSRect, edit: bool| {
            let s = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), r);
            s.setHasVerticalScroller(true);
            s.setBorderType(NSBorderType::BezelBorder);
            let t = NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0., 0., r.size.width - 4., r.size.height - 4.));
            t.setFont(Some(&NSFont::systemFontOfSize(13.)));
            t.setTextContainerInset(NSSize::new(4., 6.));
            t.setRichText(false);
            t.setEditable(edit);
            t.setAutomaticQuoteSubstitutionEnabled(false);
            t.setAutomaticDashSubstitutionEnabled(false);
            t.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
            t.setVerticallyResizable(true);
            s.setDocumentView(Some(&t));
            v.addSubview(&s);
            t
        };
        let words = area(rect(8., h - 140., w - 16., 130.), true);
        words.setDelegate(Some(ProtocolObject::from_ref(self)));
        let changed = area(rect(8., 50., w - 16., 130.), false);
        let style = popup(rect(6., h - 176., 200., 26.));
        for (_, n, _) in text::STYLES { style.addItemWithTitle(&ns(n)) }
        unsafe { style.setTarget(Some(self)); style.setAction(Some(sel!(styled:))) };
        v.addSubview(&style);
        v.addSubview(&button("Copy", rect(w - 88., 10., 84., 32.), sel!(copyText:)));

        // Time
        let v = page("Time");
        let when = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(8., h - 38., w - 16., 26.));
        when.setPlaceholderString(Some(&ns("3pm Friday Sydney to London")));
        when.setFont(Some(&NSFont::systemFontOfSize(14.)));
        unsafe { when.setDelegate(Some(ProtocolObject::from_ref(self))) };
        v.addSubview(&when);
        let zones = label("", rect(10., 8., w - 20., h - 58.), 13., false, false);
        zones.setSelectable(true);
        v.addSubview(&zones);

        let all = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., W, H));
        all.addSubview(&tabs);
        window.setContentView(Some(&all));
        window.center();
        window.makeKeyAndOrderFront(None);
        let _ = self.ivars().ui.set(Ui { _window: window, title, note, to, size, go, busy, status, show, words, style, changed, when, zones });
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
        add(&m, "About Venus", sel!(orderFrontStandardAboutPanel:), "", false);
        add(&m, "Latest Version…", sel!(website:), "", true);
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
