//! The song outside the window on macOS: its cover and name in the menu bar with a card to open,
//! and, when asked for, the same card growing out of the notch or lying on the desktop.
//!
//! The window may be covered or hidden, and gets no frames then. So the page only hands over what
//! plays, and a timer moves the time and the lyrics while a card is open.
use super::*;
use crate::i18n::tr;
use crate::menubar::Command as C;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{define_class, msg_send, sel, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAnimationContext, NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication, NSBackingStoreType, NSButton,
    NSCellImagePosition, NSColor, NSEvent, NSEventMask, NSFont, NSImage, NSImageScaling, NSImageView, NSLineBreakMode,
    NSPanel, NSPopover, NSPopoverBehavior, NSScreen, NSScrollElasticity, NSScrollView, NSSlider, NSStatusBarButton, NSTextAlignment, NSTextField, NSTrackingArea,
    NSTrackingAreaOptions, NSView, NSViewController, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindowCollectionBehavior, NSWindowOcclusionState, NSWindowStyleMask,
};
use objc2_foundation::{NSData, NSObjectProtocol, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSTimer};
use std::cell::{Cell, RefCell};
use std::sync::Mutex;

pub mod lock;

/// The menu bar card. Its lower part shows the lyrics, or the shelves once they are opened.
const CARD: NSSize = NSSize::new(300., 504.);
/// Below the notch.
const ISLAND: NSSize = NSSize::new(400., 204.);
/// On the desktop, where the shelves are always open.
const WIDGET: NSSize = NSSize::new(344., 464.);
/// Where the lower part of the card and of the island begins.
const LOWER: [f64; 2] = [366., 132.];
/// A row of covers with its title, and two of them.
const SHELF: f64 = 130.;
const SHELVES: f64 = 2. * SHELF + 6.;
/// The side of a cover on a shelf.
const TILE: f64 = 70.;
/// The cover left of the closed notch. Nothing at the right, where the icons of other apps are.
const WING: f64 = 36.;
/// The corners of the open island.
const ROUND: f64 = 22.;
/// Just above the menu bar and its icons.
const LEVEL: isize = 26;
/// `kCGDesktopIconWindowLevelKey`: the widget lies just above the icons and below every window.
const DESKTOP_ICONS: i32 = 18;
/// A long name would push the icons of other apps behind the notch.
const TITLE_CHARS: usize = 28;

#[derive(Default)]
pub struct Now {
    uri: String,
    title: String,
    artist: String,
    playing: bool,
    liked: bool,
    duration_ms: u64,
    /// The position as the player last told it, and when that was.
    position: Option<(u64, Instant)>,
    offset: i64,
    cover: Option<Retained<NSImage>>,
    lyrics: Option<Arc<Page>>,
    /// The song whose lyrics were asked for, and whether the answer is still to come.
    asked: String,
    loading: bool,
    /// Shows without movement.
    still: bool,
    lyric_mode: LyricMode,
    lyric_scale: f64,
}

impl Now {
    fn ms(&self) -> u64 {
        let Some((ms, at)) = self.position else { return 0 };
        let gone = if self.playing { at.elapsed().as_millis() as u64 } else { 0 };
        (ms + gone).min(self.duration_ms.max(ms))
    }
}

/// The tall card of the menu bar, the wide one of the island, or the one beside the lyrics on the
/// lock screen with a cover of this size.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Tall,
    Wide,
    /// The one on the desktop.
    Widget,
    Lock(f64),
}

struct Card {
    view: Retained<NSView>,
    cover: Retained<NSImageView>,
    title: Retained<NSTextField>,
    artist: Retained<NSTextField>,
    toggle: Retained<NSButton>,
    like: Retained<NSButton>,
    seek: Retained<NSSlider>,
    elapsed: Retained<NSTextField>,
    total: Retained<NSTextField>,
    lines: Vec<Retained<NSTextField>>,
    /// Swaps the lyrics for the shelves and back.
    more: Option<Retained<NSButton>>,
    shelves: Option<Shelves>,
}

/// What comes next and the playlists to start instead.
struct Shelves {
    view: Retained<Ground>,
    queue: Shelf,
    playlists: Shelf,
}

/// Covers side by side, which scroll to the right.
struct Shelf {
    scroll: Retained<Sideways>,
    row: Retained<Ground>,
    action: Sel,
    shown: RefCell<Option<Vec<Item>>>,
    /// Covers with the address of their picture, which may still be loading.
    covers: RefCell<Vec<(String, Retained<NSImageView>)>>,
}

#[derive(Clone, PartialEq)]
struct Item {
    title: String,
    by: String,
    art: Option<String>,
    /// Stands in for the cover.
    symbol: &'static str,
}

struct Island {
    panel: Retained<NSPanel>,
    notch: NSRect,
    /// The black shape, which grows inside the window.
    body: Retained<NSView>,
    small: Retained<NSView>,
    small_cover: Retained<NSImageView>,
    card: Card,
    open: bool,
}

thread_local! {
    static NOW: RefCell<Now> = RefCell::default();
    static POPOVER: RefCell<Option<(Retained<NSPopover>, Card)>> = const { RefCell::new(None) };
    static NOTCH: RefCell<Option<Island>> = const { RefCell::new(None) };
    static WIDGET_CARD: RefCell<Option<(Retained<NSPanel>, Card)>> = const { RefCell::new(None) };
    static LISTS: RefCell<Lists> = RefCell::default();
    /// Whether the shelves are open in the menu bar and in the notch.
    static OPENED: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
    /// Pictures of the shelves by address. `None` is still loading.
    static COVERS: RefCell<HashMap<String, Option<Retained<NSImage>>>> = RefCell::default();
    /// Pictures to load with the next look at the page.
    static WANTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static TIMER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
    /// The coming look at where the pointer is.
    static HOVER: RefCell<Option<Retained<NSTimer>>> = const { RefCell::new(None) };
    static LOOKED: Cell<Option<Instant>> = const { Cell::new(None) };
}
type Answer<T> = Mutex<Option<(String, Option<T>)>>;
static COVER: Answer<Vec<u8>> = Mutex::new(None);
static LYRICS: Answer<Arc<Page>> = Mutex::new(None);
/// The tracks of a playlist that was not known yet.
static LOADED: Answer<Page> = Mutex::new(None);
/// Pictures of the shelves that arrived.
static PICTURES: Mutex<Vec<(String, Option<Vec<u8>>)>> = Mutex::new(Vec::new());
static ASKED: Mutex<Option<Ask>> = Mutex::new(None);

/// What was chosen in a card and waits for the page.
enum Ask {
    Seek(u64),
    /// A song of the queue, by its place and address, because the queue may have moved on.
    Next(usize, String),
    Playlist(String),
}

fn ask(what: Ask) {
    if let Ok(mut asked) = ASKED.lock() {
        *asked = Some(what)
    }
    tray::wake()
}

/// What the cards offer besides the song.
#[derive(Default)]
struct Lists {
    signed_in: bool,
    upcoming: Arc<Vec<mystify_player::UpcomingItem>>,
    library: Option<Arc<Page>>,
}

impl Lists {
    /// The playlists in the order of the library.
    fn playlists(&self) -> impl Iterator<Item = &LibraryItem> {
        let items = if let Some(Page::Library(l)) = self.library.as_deref() { &l.items[..] } else { &[] };
        // shortcut: the first hundred, a library with more needs tiles that are made while it scrolls.
        items.iter().filter(|i| matches!(i.kind, LibraryKind::LikedSongs | LibraryKind::Playlist)).take(100)
    }
}

/// The size of the card in the menu bar (0) or below the notch (1).
fn card_size(n: usize) -> NSSize {
    let closed = [CARD, ISLAND][n];
    if OPENED.get()[n] { NSSize::new(closed.width, LOWER[n] + SHELVES) } else { closed }
}

/// The place in the queue of the song that was clicked at `n`.
fn queue_place(upcoming: &[mystify_player::UpcomingItem], n: usize, uri: &str) -> Option<usize> {
    let same = |i: &mystify_player::UpcomingItem| i.track.uri == uri;
    if upcoming.get(n).is_some_and(same) { Some(n) } else { upcoming.iter().position(same) }
}

define_class!(
    /// Scrolls sideways, also with the wheel of a mouse.
    #[unsafe(super(NSScrollView))]
    #[thread_kind = MainThreadOnly]
    struct Sideways;

    impl Sideways {
        #[unsafe(method(scrollWheel:))]
        fn wheel(&self, event: &NSEvent) {
            if event.hasPreciseScrollingDeltas() || event.scrollingDeltaX() != 0. {
                return unsafe { msg_send![super(self), scrollWheel: event] };
            }
            let clip = self.contentView();
            let mut to = clip.bounds();
            to.origin.x -= event.scrollingDeltaY() * 24.;
            clip.scrollToPoint(clip.constrainBoundsRect(to).origin);
            self.reflectScrolledClipView(&clip)
        }
    }
);

define_class!(
    /// The ground of a card. The one of the island opens under the pointer.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    struct Ground;

    unsafe impl NSObjectProtocol for Ground {}

    impl Ground {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, _event: &NSEvent) {
            hover(0.06)
        }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, _event: &NSEvent) {
            hover(0.18)
        }
        #[unsafe(method(mystifySeek:))]
        fn seek(&self, slider: &NSSlider) {
            let ms = NOW.with_borrow_mut(|now| {
                let ms = (slider.doubleValue().clamp(0., 1.) * now.duration_ms as f64) as u64;
                now.position = Some((ms, Instant::now()));
                ms
            });
            ask(Ask::Seek(ms))
        }
        #[unsafe(method(mystifyNext:))]
        fn next(&self, row: &NSButton) {
            let n = row.tag() as usize;
            if let Some(uri) = LISTS.with_borrow(|l| l.upcoming.get(n).map(|i| i.track.uri.clone())) {
                ask(Ask::Next(n, uri))
            }
        }
        #[unsafe(method(mystifyPlaylist:))]
        fn playlist(&self, tile: &NSButton) {
            let n = tile.tag() as usize;
            if let Some(uri) = LISTS.with_borrow(|l| l.playlists().nth(n).map(|i| i.uri.clone())) {
                ask(Ask::Playlist(uri))
            }
        }
        #[unsafe(method(mystifyMore:))]
        fn more(&self, button: &NSButton) {
            open_shelves(button.tag() as usize)
        }
        #[unsafe(method(mystifyShow:))]
        fn show(&self, _sender: Option<&AnyObject>) {
            close_popover();
            tray::show();
            #[allow(deprecated)]
            NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
        }
    }
);

fn ground(mtm: MainThreadMarker, frame: NSRect) -> Retained<Ground> {
    let this = Ground::alloc(mtm).set_ivars(());
    unsafe { msg_send![super(this), initWithFrame: frame] }
}

fn at(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn label(mtm: MainThreadMarker, to: &NSView, frame: NSRect, size: f64, bold: bool, middle: bool) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&NSString::new(), mtm);
    l.setFrame(frame);
    let font = if bold { NSFont::boldSystemFontOfSize(size) } else { NSFont::systemFontOfSize(size) };
    l.setFont(Some(&font));
    l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    if middle {
        l.setAlignment(NSTextAlignment::Center)
    }
    to.addSubview(&l);
    l
}

/// Cuts what `v` shows to round corners.
fn rounded(v: &NSView, radius: f64) {
    v.setWantsLayer(true);
    unsafe {
        let layer: *mut AnyObject = msg_send![v, layer];
        let _: () = msg_send![layer, setCornerRadius: radius];
        let _: () = msg_send![layer, setMasksToBounds: true];
    }
}

fn picture(mtm: MainThreadMarker, to: &NSView, frame: NSRect, radius: f64) -> Retained<NSImageView> {
    let v = NSImageView::initWithFrame(NSImageView::alloc(mtm), frame);
    v.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    rounded(&v, radius);
    to.addSubview(&v);
    v
}

fn symbol(name: &str, label: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), Some(&NSString::from_str(label)))
}

fn face(button: &NSButton, name: &str, label: &str) {
    button.setImage(symbol(name, label).as_deref());
    button.setToolTip(Some(&NSString::from_str(label)));
}

fn button(mtm: MainThreadMarker, to: &NSView, frame: NSRect, name: &str, label: &str) -> Retained<NSButton> {
    let b = NSButton::initWithFrame(NSButton::alloc(mtm), frame);
    b.setBordered(false);
    b.setTitle(&NSString::new());
    face(&b, name, label);
    to.addSubview(&b);
    b
}

impl Card {
    fn new(mtm: MainThreadMarker, shape: Shape) -> Self {
        let wide = matches!(shape, Shape::Wide | Shape::Widget);
        let (size, picture_at, x, y, w) = match shape {
            Shape::Tall => (card_size(0), at(50., 16., 200., 200.), 16., 226., 268.),
            Shape::Widget => (WIDGET, at(16., 16., 92., 92.), 122., 14., WIDGET.width - 138.),
            // Always as tall as it can be. The island shows a part of it.
            Shape::Wide => (NSSize::new(ISLAND.width, LOWER[1] + SHELVES), at(20., 8., 92., 92.), 128., 8., ISLAND.width - 148.),
            Shape::Lock(side) => (NSSize::new(side, side + 136.), at(0., 0., side, side), 0., side + 16., side),
        };
        let view = ground(mtm, NSRect::new(NSPoint::new(0., 0.), size));
        let cover = picture(mtm, &view, picture_at, 10.);
        let title = label(mtm, &view, at(x, y, w, 20.), 14., true, false);
        let artist = label(mtm, &view, at(x, y + 20., w, 17.), 12., false, false);
        artist.setTextColor(Some(&NSColor::secondaryLabelColor()));
        if matches!(shape, Shape::Lock(_)) {
            // Read from further away.
            title.setFrame(at(x, y - 9., w, 28.));
            title.setFont(Some(&NSFont::boldSystemFontOfSize(22.)));
            artist.setFrame(at(x, y + 18., w, 20.));
            artist.setFont(Some(&NSFont::systemFontOfSize(15.)))
        }
        let seek = NSSlider::initWithFrame(NSSlider::alloc(mtm), at(x, y + 39., w, 18.));
        seek.setMaxValue(1.);
        seek.setContinuous(false);
        unsafe {
            let _: () = msg_send![&*seek, setAccessibilityLabel: &*NSString::from_str(tr("Seek"))];
            seek.setTarget(Some(&view));
            seek.setAction(Some(sel!(mystifySeek:)));
        }
        view.addSubview(&seek);
        let elapsed = label(mtm, &view, at(x, y + 57., 50., 14.), 10., false, false);
        let total = label(mtm, &view, at(x + w - 50., y + 57., 50., 14.), 10., false, false);
        total.setAlignment(NSTextAlignment::Right);
        for l in [&elapsed, &total] {
            l.setTextColor(Some(&NSColor::secondaryLabelColor()))
        }
        let row = if wide { y + 66. } else { y + 76. };
        // Four buttons on the lock screen, five elsewhere.
        let (step, first) = match shape {
            Shape::Tall => (52., -2.),
            Shape::Wide | Shape::Widget => (40., -2.),
            Shape::Lock(_) => (60., -1.5),
        };
        let place = |n: f64| at(x + w * 0.5 + (first + n) * step - 16., row, 32., 32.);
        let like = button(mtm, &view, place(0.), "heart", tr("Like"));
        let previous = button(mtm, &view, place(1.), "backward.fill", tr("Previous track"));
        let toggle = button(mtm, &view, place(2.), "play.fill", tr("Play"));
        let next = button(mtm, &view, place(3.), "forward.fill", tr("Next track"));
        for (b, c) in [(&like, C::Like), (&previous, C::Previous), (&toggle, C::Toggle), (&next, C::Next)] {
            menubar::connect(mtm, b, c);
            if matches!(shape, Shape::Lock(_)) {
                b.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown)
            }
        }
        // The window cannot be reached while the screen is locked.
        if !matches!(shape, Shape::Lock(_)) {
            let show = button(mtm, &view, place(4.), "macwindow", tr("Show Mystify"));
            unsafe {
                show.setTarget(Some(&view));
                show.setAction(Some(sel!(mystifyShow:)));
            }
        }
        let (top, count, height) = match shape {
            Shape::Tall => (LOWER[0], 5, 26.),
            Shape::Wide => (LOWER[1], 3, 21.),
            Shape::Widget => (118., 3, 24.),
            Shape::Lock(_) => (0., 0, 0.),
        };
        let lines = (0..count)
            .map(|n| label(mtm, &view, at(16., top + n as f64 * height, size.width - 32., height), if n == count / 2 { 14. } else { 12. }, n == count / 2, true))
            .collect();
        let place = match shape {
            Shape::Tall => Some(0),
            Shape::Wide => Some(1),
            _ => None,
        };
        let more = place.map(|n| {
            let b = button(mtm, &view, at(16., top - 26., size.width - 32., 22.), "chevron.down", "");
            b.setTitle(&NSString::from_str(&format!("{} · {} ", tr("Queue"), tr("Playlists"))));
            b.setFont(Some(&NSFont::systemFontOfSize(12.)));
            b.setImagePosition(NSCellImagePosition::ImageTrailing);
            b.setTag(n as isize);
            unsafe {
                b.setTarget(Some(&view));
                b.setAction(Some(sel!(mystifyMore:)));
            }
            b
        });
        let shelves = (count > 0).then(|| {
            let y = if place.is_some() { top } else { top + count as f64 * height + 8. };
            let ground = ground(mtm, at(0., y, size.width, SHELVES));
            view.addSubview(&ground);
            let queue = Shelf::new(mtm, &ground, 0., tr("Next in queue"), sel!(mystifyNext:));
            let playlists = Shelf::new(mtm, &ground, SHELF, tr("Playlists"), sel!(mystifyPlaylist:));
            Shelves { view: ground, queue, playlists }
        });
        let card = Self { view: Retained::into_super(view), cover, title, artist, toggle, like, seek, elapsed, total, lines, more, shelves };
        if let Some(n) = place {
            card.open(OPENED.get()[n])
        }
        card
    }

    /// Shows the shelves in place of the lyrics.
    fn open(&self, open: bool) {
        for l in &self.lines {
            l.setHidden(open)
        }
        if let Some(s) = &self.shelves {
            s.view.setHidden(!open)
        }
        if let Some(b) = &self.more {
            b.setImage(symbol(if open { "chevron.up" } else { "chevron.down" }, "").as_deref())
        }
    }

    fn lists(&self, lists: &Lists) {
        // Nothing is loaded for shelves that nobody sees.
        let Some(s) = self.shelves.as_ref().filter(|s| !s.view.isHidden()) else { return };
        let songs = lists.upcoming.iter().take(30).map(|i| Item {
            title: item_title(&i.track.uri, &i.track.title).into(),
            by: i.track.artist_names.clone(),
            art: i.track.art.pick(140),
            symbol: "music.note",
        });
        s.queue.fill(songs.collect(), tr("Nothing up next"));
        let playlists = lists.playlists().map(|i| Item {
            title: item_title(&i.uri, &i.name).into(),
            by: String::new(),
            art: i.art.pick(140),
            symbol: if i.kind == LibraryKind::LikedSongs { "heart.fill" } else { "music.note.list" },
        });
        s.playlists.fill(playlists.collect(), tr("No playlists yet"))
    }

    fn song(&self, now: &Now) {
        self.cover.setImage(now.cover.as_deref().or(symbol("music.note", "").as_deref()));
        self.title.setStringValue(&NSString::from_str(if now.uri.is_empty() { tr("Nothing playing") } else { &now.title }));
        self.artist.setStringValue(&NSString::from_str(&now.artist));
        let (name, text) = if now.playing { ("pause.fill", tr("Pause")) } else { ("play.fill", tr("Play")) };
        face(&self.toggle, name, text);
        face(&self.like, if now.liked { "heart.fill" } else { "heart" }, tr("Like"));
        LISTS.with_borrow(|l| self.lists(l));
        self.time(now)
    }

    fn time(&self, now: &Now) {
        let ms = now.ms();
        self.seek.setEnabled(now.duration_ms > 0);
        self.seek.setDoubleValue(ms as f64 / now.duration_ms.max(1) as f64);
        write(&self.elapsed, &clock(ms));
        write(&self.total, &clock(now.duration_ms));
        if self.lines.is_empty() {
            return;
        }
        let found = match now.lyrics.as_deref() {
            Some(Page::Lyrics(l)) => around(l, ms.saturating_add_signed(now.offset), now.duration_ms, self.lines.len()),
            _ => None,
        };
        let middle = self.lines.len() / 2;
        let (words, sung) = found.unwrap_or_else(|| {
            let mut words = vec![String::new(); self.lines.len()];
            if !now.uri.is_empty() {
                words[middle] = if now.loading { tr("Loading lyrics…") } else { tr("No lyrics found for this track.") }.into()
            }
            (words, false)
        });
        for (n, (l, words)) in self.lines.iter().zip(&words).enumerate() {
            write(l, words);
            let color = if n == middle && sung { NSColor::labelColor() } else { NSColor::secondaryLabelColor() };
            l.setTextColor(Some(&color))
        }
    }
}

impl Shelf {
    fn new(mtm: MainThreadMarker, to: &Ground, y: f64, title: &str, action: Sel) -> Self {
        let width = to.frame().size.width;
        label(mtm, to, at(16., y, width - 32., 17.), 12., true, false).setStringValue(&NSString::from_str(title));
        let scroll: Retained<Sideways> = {
            let this = Sideways::alloc(mtm).set_ivars(());
            unsafe { msg_send![super(this), initWithFrame: at(0., y + 21., width, SHELF - 25.)] }
        };
        scroll.setDrawsBackground(false);
        scroll.setVerticalScrollElasticity(NSScrollElasticity::None);
        let row = ground(mtm, scroll.bounds());
        scroll.setDocumentView(Some(&row));
        to.addSubview(&scroll);
        Self { scroll, row, action, shown: RefCell::default(), covers: RefCell::default() }
    }

    /// Lays out `items` if they changed, and puts in the pictures that are there by now.
    fn fill(&self, items: Vec<Item>, empty: &str) {
        if self.shown.borrow().as_ref() != Some(&items) {
            self.lay(&items, empty);
            self.shown.replace(Some(items));
        }
        COVERS.with_borrow(|all| {
            for (url, v) in &*self.covers.borrow() {
                if let Some(Some(image)) = all.get(url) {
                    v.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
                    v.setImage(Some(image))
                }
            }
        })
    }

    fn lay(&self, items: &[Item], empty: &str) {
        let mtm = self.row.mtm();
        for v in self.row.subviews().iter() {
            v.removeFromSuperview()
        }
        let view = self.scroll.frame().size;
        let width = (32. + items.len() as f64 * (TILE + 10.) - 10.).max(view.width);
        self.row.setFrameSize(NSSize::new(width, view.height));
        // The place is kept while only the playlists' order or pictures change.
        if self.action == sel!(mystifyNext:) {
            self.scroll.contentView().scrollToPoint(NSPoint::new(0., 0.))
        }
        if items.is_empty() {
            let l = label(mtm, &self.row, at(16., 28., view.width - 32., 17.), 12., false, true);
            l.setStringValue(&NSString::from_str(empty));
            l.setTextColor(Some(&NSColor::secondaryLabelColor()))
        }
        let covers = items.iter().enumerate().filter_map(|(n, item)| {
            let x = 16. + n as f64 * (TILE + 10.);
            let cover = picture(mtm, &self.row, at(x, 0., TILE, TILE), 6.);
            paint(&cover, &NSColor::colorWithWhite_alpha(1., 0.1));
            cover.setImageScaling(NSImageScaling::ScaleProportionallyDown);
            cover.setImage(symbol(item.symbol, "").as_deref());
            label(mtm, &self.row, at(x - 2., TILE + 4., TILE + 4., 15.), 11., false, false).setStringValue(&NSString::from_str(&item.title));
            let by = label(mtm, &self.row, at(x - 2., TILE + 18., TILE + 4., 14.), 10., false, false);
            by.setStringValue(&NSString::from_str(&item.by));
            by.setTextColor(Some(&NSColor::secondaryLabelColor()));
            // Over all of it, and unseen: the title is what a screen reader tells.
            let press = NSButton::initWithFrame(NSButton::alloc(mtm), at(x, 0., TILE, view.height));
            let name = if item.by.is_empty() { item.title.clone() } else { format!("{} · {}", item.title, item.by) };
            press.setTitle(&NSString::from_str(&name));
            press.setToolTip(Some(&NSString::from_str(&name)));
            press.setTransparent(true);
            press.setTag(n as isize);
            unsafe {
                press.setTarget(Some(&self.row));
                press.setAction(Some(self.action));
            }
            self.row.addSubview(&press);
            let url = item.art.clone()?;
            COVERS.with_borrow_mut(|all| {
                if !all.contains_key(&url) {
                    all.insert(url.clone(), None);
                    WANTED.with_borrow_mut(|w| w.push(url.clone()))
                }
            });
            Some((url, cover))
        });
        let covers = covers.collect();
        self.covers.replace(covers);
        if WANTED.with_borrow(|w| !w.is_empty()) {
            tray::wake()
        }
    }
}

/// Opens or closes the shelves in the menu bar (0) or below the notch (1).
fn open_shelves(n: usize) {
    let mut opened = OPENED.get();
    opened[n] ^= true;
    OPENED.set(opened);
    if n == 0 {
        let popover = POPOVER.with_borrow(|p| p.as_ref().map(|(p, card)| {
            card.open(opened[0]);
            p.clone()
        }));
        if let Some(p) = popover {
            p.setContentSize(card_size(0))
        }
    } else {
        NOTCH.with_borrow(|i| if let Some(i) = i {
            i.card.open(opened[1]);
            i.panel.setFrame_display(island_frame(i.notch, i.open), true);
            i.lay(i.open)
        })
    }
    show_song()
}

/// Takes in the pictures that arrived and asks for the ones that are missing. Whether any came.
fn pictures(d: &Desk) -> bool {
    let came = PICTURES.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default();
    let any = !came.is_empty();
    COVERS.with_borrow_mut(|all| {
        // Those on a shelf stay there. The others are read from the disk again.
        if all.len() > 400 {
            all.retain(|_, image| image.is_none())
        }
        for (url, bytes) in came {
            match bytes.and_then(|b| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&b))) {
                Some(image) => { all.insert(url, Some(image)); }
                // Tried again when the shelf is laid out anew.
                None => { all.remove(&url); }
            }
        }
    });
    for url in WANTED.take() {
        let jobs = d.jobs.clone();
        tokio::spawn(async move {
            let bytes = jobs.cover_file(url.clone()).await;
            if let Ok(mut p) = PICTURES.lock() {
                p.push((url, bytes))
            }
            tray::wake()
        });
    }
    any
}

/// Only what changed, as this runs five times a second.
fn write(l: &NSTextField, text: &str) {
    let text = NSString::from_str(text);
    if l.stringValue() != text {
        l.setStringValue(&text)
    }
}

fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

/// The line at `ms`, or -1 before the first, and whether the lyrics have times. There must be one.
fn line_at(l: &lyrics::Lyrics, ms: u64, duration_ms: u64) -> (isize, bool) {
    if l.sync_type != "UNSYNCED" {
        return (playback::active_line(l, ms).map_or(-1, |n| n as isize), true);
    }
    ((l.lines.len() as u64 * ms / duration_ms.max(1)).min(l.lines.len() as u64 - 1) as isize, false)
}

/// `count` lines with the one sung at `ms` in the middle, and whether that one is known. Lyrics
/// without times go along with the song.
fn around(l: &lyrics::Lyrics, ms: u64, duration_ms: u64, count: usize) -> Option<(Vec<String>, bool)> {
    if l.lines.is_empty() {
        return None;
    }
    let (now, timed) = line_at(l, ms, duration_ms);
    let first = now - (count / 2) as isize;
    let line = |n: isize| usize::try_from(n).ok().and_then(|n| l.lines.get(n)).map_or(String::new(), |l| l.words.trim().to_owned());
    Some(((first..first + count as isize).map(line).collect(), timed && now >= 0))
}

/// The name of the song for the menu bar.
fn short(title: &str) -> String {
    if title.chars().count() <= TITLE_CHARS {
        return title.into();
    }
    let cut: String = title.chars().take(TITLE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

/// The notch, from the free areas of the menu bar at its sides.
fn notch_of(screen: NSRect, top: f64, left: NSRect, right: NSRect) -> Option<NSRect> {
    let (from, to) = (left.origin.x + left.size.width, right.origin.x);
    (top > 0. && to > from).then(|| at(from, screen.origin.y + screen.size.height - top, to - from, top))
}

fn find_notch(mtm: MainThreadMarker) -> Option<NSRect> {
    NSScreen::screens(mtm).iter().find_map(|s| {
        // These came with macOS 12.
        if !s.respondsToSelector(sel!(auxiliaryTopLeftArea)) {
            return None;
        }
        notch_of(s.frame(), s.safeAreaInsets().top, s.auxiliaryTopLeftArea(), s.auxiliaryTopRightArea())
    })
}

/// Whether a display with a notch is there now.
pub fn has_notch() -> bool {
    MainThreadMarker::new().is_some_and(|mtm| find_notch(mtm).is_some())
}

/// Where the island lies around `notch`.
fn island_frame(notch: NSRect, open: bool) -> NSRect {
    if !open {
        return at(notch.origin.x - WING, notch.origin.y, notch.size.width + WING, notch.size.height);
    }
    let size = card_size(1);
    at(notch.origin.x + (notch.size.width - size.width) * 0.5, notch.origin.y - size.height, size.width, notch.size.height + size.height)
}

/// A clear window that floats over the others and takes clicks without coming to the front.
fn overlay(mtm: MainThreadMarker, frame: NSRect) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        frame,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setHidesOnDeactivate(false);
    panel.setBecomesKeyOnlyIfNeeded(true);
    // Else macOS pushes it down when an app goes full screen, and leaves it there.
    panel.setMovable(false);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
    panel
}

fn paint(v: &NSView, color: &NSColor) {
    unsafe {
        let layer: *mut AnyObject = msg_send![v, layer];
        // Held until the layer has it.
        let color = color.CGColor();
        let color: *const AnyObject = std::ptr::from_ref(&*color).cast();
        let _: *mut AnyObject = msg_send![layer, performSelector: sel!(setBackgroundColor:), withObject: color];
    }
}

impl Island {
    fn new(mtm: MainThreadMarker, notch: NSRect) -> Self {
        let frame = island_frame(notch, false);
        let panel = overlay(mtm, frame);
        panel.setLevel(LEVEL);
        let root = ground(mtm, NSRect::new(NSPoint::new(0., 0.), frame.size));
        root.setWantsLayer(true);
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                root.bounds(),
                NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect,
                Some(&root),
                None,
            )
        };
        root.addTrackingArea(&area);
        let body = Retained::into_super(ground(mtm, root.bounds()));
        rounded(&body, 10.);
        paint(&body, &NSColor::blackColor());
        root.addSubview(&body);
        let small = Retained::into_super(ground(mtm, root.bounds()));
        let small_cover = picture(mtm, &small, at((WING - 20.) * 0.5 + 3., (frame.size.height - 20.) * 0.5, 20., 20.), 5.);
        body.addSubview(&small);
        let card = Card::new(mtm, Shape::Wide);
        card.view.setHidden(true);
        card.view.setAlphaValue(0.);
        body.addSubview(&card.view);
        panel.setContentView(Some(&root));
        let island = Self { panel, notch, body, small, small_cover, card, open: false };
        island.lay(false);
        island
    }

    /// Gives the shape its closed or open size, wherever the window ends. What it holds stays in
    /// place on the screen and is only uncovered.
    fn lay(&self, open: bool) {
        let (to, window) = (island_frame(self.notch, open), self.panel.frame());
        let from_left = |f: NSRect| f.origin.x - to.origin.x;
        // The round corners at the top lie outside.
        self.body.setFrame(at(to.origin.x - window.origin.x, -ROUND, to.size.width, to.size.height + ROUND));
        rounded(&self.body, if open { ROUND } else { 10. });
        self.small.setFrameOrigin(NSPoint::new(from_left(island_frame(self.notch, false)), ROUND));
        self.small.setAlphaValue(if open { 0. } else { 1. });
        self.card.view.setFrameOrigin(NSPoint::new(from_left(island_frame(self.notch, true)), ROUND + self.notch.size.height));
        self.card.view.setAlphaValue(if open { 1. } else { 0. });
    }

    /// Fits the window to the shape, so that it takes no clicks beside it.
    fn fit(&self, open: bool) {
        self.panel.setFrame_display(island_frame(self.notch, open), false);
        self.lay(false);
        // Else the movement would start where the shape was in the old window.
        let _: () = unsafe { msg_send![objc2::class!(CATransaction), flush] };
    }

    fn song(&self, now: &Now) {
        self.small_cover.setImage(now.cover.as_deref().or(symbol("music.note", "").as_deref()));
        if self.open {
            self.card.song(now)
        }
    }
}

/// Whether the pointer is on the island. The very top of the screen counts, unlike for AppKit.
fn pointed(frame: NSRect) -> bool {
    let p = NSEvent::mouseLocation();
    let (x, y) = (p.x - frame.origin.x, p.y - frame.origin.y);
    x >= 0. && x <= frame.size.width && y >= 0. && y <= frame.size.height
}

/// Opens or closes the island once the pointer has stayed in or out for a moment, so that one
/// that only passes by does nothing.
fn hover(wait: f64) {
    let look = block2::RcBlock::new(|_: std::ptr::NonNull<NSTimer>| {
        HOVER.set(None);
        let Some(frame) = NOTCH.with_borrow(|i| i.as_ref().map(|i| island_frame(i.notch, i.open))) else { return };
        let on = pointed(frame);
        // A held button is dragging the time.
        if on || NSEvent::pressedMouseButtons() == 0 {
            open_island(on)
        }
    });
    let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(wait, false, &look) };
    if let Some(old) = HOVER.replace(Some(timer)) {
        old.invalidate()
    }
}

fn open_island(open: bool) {
    let changed = NOTCH.with_borrow_mut(|i| i.as_mut().is_some_and(|i| std::mem::replace(&mut i.open, open) != open));
    if !changed {
        return;
    }
    // Everything is in place before the movement, which then runs without this thread.
    show_song();
    NOTCH.with_borrow(|i| {
        let Some(i) = i else { return };
        if open && i.card.view.isHidden() {
            i.card.view.setHidden(false);
            i.fit(true)
        }
    });
    let seconds = match (NOW.with_borrow(|n| n.still), open) {
        (true, _) => 0.,
        (_, true) => 0.34,
        (_, false) => 0.24,
    };
    let change = block2::RcBlock::new(move |ctx: std::ptr::NonNull<NSAnimationContext>| {
        let ctx = unsafe { ctx.as_ref() };
        ctx.setDuration(seconds);
        ctx.setAllowsImplicitAnimation(true);
        unsafe {
            let curve: *mut AnyObject = msg_send![objc2::class!(CAMediaTimingFunction), functionWithName: &*NSString::from_str("easeOut")];
            let _: () = msg_send![ctx, setTimingFunction: curve];
        }
        NOTCH.with_borrow(|i| if let Some(i) = i { i.lay(open) })
    });
    let done = block2::RcBlock::new(|| {
        NOTCH.with_borrow(|i| {
            if let Some(i) = i.as_ref().filter(|i| !i.open) {
                i.card.view.setHidden(true);
                i.fit(false)
            }
        })
    });
    NSAnimationContext::runAnimationGroup_completionHandler(&change, Some(&done));
    watch();
    // The lyrics are only asked for when they can be seen.
    tray::wake()
}

/// Opens or closes the card below the icon in the menu bar. False until someone is signed in.
pub fn toggle_popover(button: &NSStatusBarButton) -> bool {
    if !LISTS.with_borrow(|l| l.signed_in) {
        return false;
    }
    let Some(mtm) = MainThreadMarker::new() else { return false };
    if popover_open() {
        close_popover();
        return true;
    }
    // Made anew, so that it speaks the language of today.
    let card = Card::new(mtm, Shape::Tall);
    let popover = NSPopover::new(mtm);
    let holder = NSViewController::new(mtm);
    holder.setView(&card.view);
    popover.setContentViewController(Some(&holder));
    popover.setContentSize(card_size(0));
    popover.setBehavior(NSPopoverBehavior::Transient);
    POPOVER.set(Some((popover.clone(), card)));
    show_song();
    // The card hangs from the middle of the icon, which would move with the length of each name.
    tray::hold_width(true);
    popover.showRelativeToRect_ofView_preferredEdge(button.bounds(), button, NSRectEdge::MinY);
    // Transient popovers of an app in the background miss clicks into other apps.
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let handler = block2::RcBlock::new(|_: std::ptr::NonNull<NSEvent>| close_popover());
        // Stays for the life of the app.
        std::mem::forget(NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown, &handler));
    });
    watch();
    tray::wake();
    true
}

fn popover_open() -> bool {
    POPOVER.with_borrow(|p| p.as_ref().is_some_and(|(p, _)| p.isShown()))
}

fn close_popover() {
    if let Some(p) = POPOVER.with_borrow(|p| p.as_ref().map(|(p, _)| p.clone())) {
        unsafe { p.performClose(None) }
    }
}

fn seen() -> bool {
    popover_open() || NOTCH.with_borrow(|i| i.as_ref().is_some_and(|i| i.open)) || WIDGET_CARD.with_borrow(|w| w.is_some())
}

/// Moves the time and the lyrics while a card can be seen.
fn watch() {
    TIMER.with_borrow_mut(|timer| {
        if timer.is_some() {
            return;
        }
        let tick = block2::RcBlock::new(|t: std::ptr::NonNull<NSTimer>| {
            if !popover_open() {
                tray::hold_width(false)
            }
            if !seen() {
                unsafe { t.as_ref() }.invalidate();
                TIMER.set(None);
                return;
            }
            NOW.with_borrow(|now| {
                POPOVER.with_borrow(|p| if let Some((_, c)) = p { c.time(now) });
                NOTCH.with_borrow(|i| if let Some(i) = i.as_ref().filter(|i| i.open) { i.card.time(now) });
                WIDGET_CARD.with_borrow(|w| {
                    // Windows cover the desktop most of the time.
                    if let Some((_, c)) = w.as_ref().filter(|(p, _)| p.occlusionState().contains(NSWindowOcclusionState::Visible)) {
                        c.time(now)
                    }
                });
            });
            // AppKit does not always tell that the pointer left.
            let left = NOTCH.with_borrow(|i| i.as_ref().is_some_and(|i| i.open && !pointed(island_frame(i.notch, true))));
            if left && HOVER.with_borrow(|h| h.is_none()) {
                hover(0.18)
            }
        });
        *timer = Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.2, true, &tick) });
    })
}

fn show_song() {
    NOW.with_borrow(|now| {
        POPOVER.with_borrow(|p| if let Some((_, c)) = p { c.song(now) });
        NOTCH.with_borrow(|i| if let Some(i) = i { i.song(now) });
        WIDGET_CARD.with_borrow(|w| if let Some((_, c)) = w { c.song(now) });
        lock::show_song(now)
    })
}

/// Puts the card on the desktop or takes it away. It can be dragged, and stays where it was left.
fn place_widget(wanted: bool) {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowLevelForKey(key: i32) -> i32;
    }
    if WIDGET_CARD.with_borrow(|w| w.is_some()) == wanted {
        return;
    }
    if let Some((old, _)) = WIDGET_CARD.take() {
        // The next one saves its place under the same name.
        old.setFrameAutosaveName(&NSString::new());
        return old.orderOut(None);
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    let area = NSScreen::mainScreen(mtm).map_or(NSRect::ZERO, |s| s.visibleFrame());
    let corner = NSPoint::new(area.origin.x + 24., area.origin.y + area.size.height - WIDGET.height - 24.);
    let panel = overlay(mtm, NSRect::new(corner, WIDGET));
    panel.setLevel(unsafe { CGWindowLevelForKey(DESKTOP_ICONS) } as isize + 1);
    panel.setMovable(true);
    panel.setMovableByWindowBackground(true);
    let back = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), NSRect::new(NSPoint::new(0., 0.), WIDGET));
    back.setMaterial(NSVisualEffectMaterial::HUDWindow);
    back.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    // Else it turns grey whenever another app is in front.
    back.setState(NSVisualEffectState::Active);
    rounded(&back, ROUND);
    let card = Card::new(mtm, Shape::Widget);
    back.addSubview(&card.view);
    panel.setContentView(Some(&back));
    let name = NSString::from_str("MystifyWidget");
    panel.setFrameUsingName(&name);
    // Only the place is kept, as the size may be of an older version.
    let old = panel.frame();
    panel.setFrame_display(at(old.origin.x, old.origin.y + old.size.height - WIDGET.height, WIDGET.width, WIDGET.height), false);
    panel.setFrameAutosaveName(&name);
    panel.orderFrontRegardless();
    WIDGET_CARD.set(Some((panel, card)));
    show_song();
    watch()
}

/// Builds the island and the widget again, in the language of today.
pub fn refresh_language() {
    place_widget(false);
    if let Some(i) = NOTCH.take() {
        i.panel.orderOut(None)
    }
    LOOKED.set(None)
}

fn place_island(wanted: bool) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let there = NOTCH.with_borrow(|i| i.is_some());
    // Displays come and go, but not every frame.
    if there == wanted && LOOKED.get().is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
        return;
    }
    LOOKED.set(Some(Instant::now()));
    let notch = if wanted { find_notch(mtm) } else { None };
    if NOTCH.with_borrow(|i| i.as_ref().map(|i| i.notch)) == notch {
        return;
    }
    if let Some(old) = NOTCH.take() {
        old.panel.orderOut(None)
    }
    if let Some(notch) = notch {
        let island = Island::new(mtm, notch);
        NOW.with_borrow(|now| island.song(now));
        let panel = island.panel.clone();
        NOTCH.set(Some(island));
        panel.orderFrontRegardless()
    }
}

/// Takes over what plays. Runs with every frame, and without one when the player reports something.
pub fn sync(desk: Option<&mut Desk>, ctx: Option<&mut Context>) {
    let Some(d) = desk else {
        LISTS.set(Lists::default());
        place_widget(false);
        if NOW.with_borrow(|n| !n.uri.is_empty()) {
            NOW.set(Now::default());
            tray::song(None);
            close_popover()
        }
        lock::sync(false);
        return place_island(false);
    };
    // Without frames `audio` is old, but the player here knows better.
    let a = if d.v.connect_remote.is_empty() { d.apply_upnp_display(&d.player.snapshot()) } else { d.audio.clone() };
    // Waits for the next wake while there is no context, which comes right after a click.
    if let Some(ctx) = ctx {
        answer(d, ctx, &a.upcoming)
    }
    let song = a.now_playing.as_ref().filter(|_| a.playing || a.paused || a.audio_loading);
    let uri = song.map_or("", |t| t.uri.as_str());
    let playing = a.is_playing();
    let liked = song.is_some_and(|t| d.saved(&t.uri));
    let new = NOW.with_borrow(|n| n.uri != uri);
    // Pages are dropped while the window is minimized, but the playlists stay on offer.
    let library = d.pages.get(&Route::library());
    let mut changed = LISTS.with_borrow_mut(|l| {
        let known = library.is_none_or(|new| l.library.as_ref().is_some_and(|old| Arc::ptr_eq(old, new)));
        let same = l.signed_in && known && Arc::ptr_eq(&l.upcoming, &a.upcoming);
        if !same {
            *l = Lists { signed_in: true, upcoming: a.upcoming.clone(), library: library.cloned().or(l.library.take()) }
        }
        !same
    });
    changed |= new;
    changed |= pictures(d);
    NOW.with_borrow_mut(|now| {
        if new {
            *now = Now { uri: uri.into(), ..Default::default() };
            if let Some(t) = song {
                now.title = t.title.clone();
                now.artist = t.artist_names.clone();
                load_cover(t, if d.extra.lock_screen { 640 } else { 300 })
            }
        }
        changed |= now.playing != playing || now.liked != liked;
        if now.playing != playing || now.position.is_none_or(|(ms, _)| ms != a.position_ms) {
            now.position = Some((a.position_ms, Instant::now()))
        }
        now.playing = playing;
        now.liked = liked;
        now.duration_ms = a.duration_ms.max(song.map_or(0, |t| t.duration_ms));
        now.offset = d.extra.effective_lyric_offset(uri);
        now.still = d.extra.reduce;
        now.lyric_mode = if d.extra.reduce { LyricMode::Line } else { d.extra.lyric_mode };
        now.lyric_scale = verse::lyric_scale(d.extra.lyric_size).into();
        if let Some((_, bytes)) = COVER.lock().ok().and_then(|mut c| c.take()).filter(|(of, _)| of == uri) {
            now.cover = bytes.and_then(|b| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&b)));
            changed = true
        }
        if let Some((_, page)) = LYRICS.lock().ok().and_then(|mut l| l.take()).filter(|(of, _)| of == uri) {
            now.lyrics = page;
            now.loading = false;
            changed = true
        }
    });
    // Ahead of the pointer at the notch, which opens the lyrics at once.
    if let Some(t) = song.filter(|_| d.extra.notch || seen() || lock::shown()) {
        ask_lyrics(d, t)
    }
    let name = song.filter(|_| !d.extra.hide_menu_song).map(|t| short(&t.title));
    if changed || SHOWN.with_borrow(|s| *s != name) {
        let cover = NOW.with_borrow(|n| n.cover.clone());
        // shortcut: a name without room is tried again with the next song, not when room comes free.
        if new || SHOWN.with_borrow(|s| *s != name) {
            ROOM.set((true, Instant::now()))
        }
        tray::song(name.as_deref().map(|n| (if ROOM.get().0 { n } else { "" }, cover)));
        SHOWN.set(name);
        show_song()
    } else if name.is_some() && ROOM.get().0 && ROOM.get().1.elapsed() > Duration::from_secs(1) && tray::crowded_out() {
        // macOS hides an icon that is too wide for the menu bar, so only the cover stays.
        ROOM.set((false, Instant::now()));
        tray::song(Some(("", NOW.with_borrow(|n| n.cover.clone()))))
    }
    place_widget(d.extra.desktop_widget);
    place_island(d.extra.notch && !uri.is_empty());
    lock::sync(d.extra.lock_screen)
}
thread_local! {
    static SHOWN: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Whether the name fits into the menu bar, and since when that is tried.
    static ROOM: Cell<(bool, Instant)> = Cell::new((true, Instant::now()));
}

fn load_cover(t: &Track, size: u32) {
    let (uri, art) = (t.uri.clone(), t.art.pick(size));
    std::thread::spawn(move || {
        let bytes = match local_files::path_for_uri(&uri).filter(|_| local_files::is_local_uri(&uri)) {
            Some(path) => local_files::cover_art_for_path(&path),
            None => art.and_then(|a| media::cover_bytes(&a)),
        };
        if let Ok(mut cover) = COVER.lock() {
            *cover = Some((uri, bytes))
        }
        tray::wake()
    });
}

/// Carries out what was chosen in a card.
fn answer(d: &mut Desk, ctx: &mut Context, upcoming: &[mystify_player::UpcomingItem]) {
    match ASKED.lock().ok().and_then(|mut a| a.take()) {
        Some(Ask::Seek(ms)) => d.seek_active(ms),
        Some(Ask::Next(n, uri)) => {
            if let Some(n) = queue_place(upcoming, n, &uri) {
                d.play_next_up(ctx, n)
            }
        }
        Some(Ask::Playlist(uri)) => start_playlist(d, uri),
        None => {}
    }
    match LOADED.lock().ok().and_then(|mut l| l.take()) {
        Some((_, Some(Page::List(l)))) => play_list(d, &l),
        Some(_) => ctx.toast(Some(Icon::Warning), tr("Couldn’t load this item. Check your connection and try again.")),
        None => {}
    }
}

fn play_list(d: &mut Desk, l: &PlaylistPage) {
    let tracks = d.playlist_tracks_ordered(l);
    d.start_collection(item_title(&l.uri, &l.title), &l.uri, &tracks, None)
}

/// Starts a playlist, loading it apart from the pages like the lyrics.
fn start_playlist(d: &mut Desk, uri: String) {
    let route = Route::item(&uri);
    if let Some(Page::List(l)) = d.pages.get(&route).cloned().as_deref() {
        return play_list(d, l);
    }
    let jobs = d.jobs.clone();
    tokio::spawn(async move {
        let page = jobs.fetch(&route).await.ok();
        if let Ok(mut loaded) = LOADED.lock() {
            *loaded = Some((uri, page))
        }
        tray::wake()
    });
}

/// Loads the lyrics apart from the pages, whose answers wait for a frame.
fn ask_lyrics(d: &Desk, t: &Track) {
    if NOW.with_borrow(|n| n.asked == t.uri) {
        return;
    }
    let route = Route::Lyrics(t.uri.clone());
    let known = d.pages.get(&route).cloned();
    let load = known.is_none() && (t.uri.starts_with("spotify:track:") || local_files::is_local_uri(&t.uri));
    NOW.with_borrow_mut(|n| {
        n.asked = t.uri.clone();
        n.lyrics = known;
        n.loading = load
    });
    if load {
        if let Ok(mut tracks) = d.jobs.tracks.lock() {
            tracks.entry(t.uri.clone()).or_insert_with(|| t.clone());
        }
        let (jobs, uri) = (d.jobs.clone(), t.uri.clone());
        tokio::spawn(async move {
            let page = jobs.fetch(&route).await.ok().map(Arc::new);
            if let Ok(mut lyrics) = LYRICS.lock() {
                *lyrics = Some((uri, page))
            }
            tray::wake()
        });
    }
    show_song()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lyrics(sync: &str) -> lyrics::Lyrics {
        let lines = ["one", "two", "three", "four"].iter().enumerate();
        let lines = lines.map(|(n, w)| lyrics::LyricLine { start_ms: 1000 * (n as u64 + 1), words: (*w).into(), ..Default::default() }).collect();
        lyrics::Lyrics { sync_type: sync.into(), lines, ..Default::default() }
    }

    #[test]
    fn the_sung_line_is_in_the_middle() {
        let l = lyrics("LINE_SYNCED");
        let of = |ms| around(&l, ms, 8000, 3).unwrap();
        assert_eq!(of(0), (vec!["".into(), "".into(), "one".into()], false));
        assert_eq!(of(1500), (vec!["".into(), "one".into(), "two".into()], true));
        assert_eq!(of(9000), (vec!["three".into(), "four".into(), "".into()], true));
        // Without times the middle follows the song, but is not marked as sung.
        let l = lyrics("UNSYNCED");
        assert_eq!(around(&l, 4000, 8000, 3).unwrap(), (vec!["two".into(), "three".into(), "four".into()], false));
        assert_eq!(around(&l, 9000, 0, 1).unwrap().0, ["four"]);
        assert!(around(&lyrics::Lyrics::default(), 0, 0, 3).is_none());
    }

    #[test]
    fn a_clicked_song_is_found_after_the_queue_moved_on() {
        let song = |uri: &str| mystify_player::UpcomingItem {
            source: mystify_player::UpcomingSource::UserQueue(0),
            track: Track { uri: uri.into(), ..Default::default() },
        };
        let queue = [song("b"), song("c"), song("b")];
        assert_eq!(queue_place(&queue, 2, "b"), Some(2));
        assert_eq!(queue_place(&queue, 2, "c"), Some(1));
        assert_eq!(queue_place(&queue, 0, "a"), None);
    }

    #[test]
    fn long_names_are_cut_by_letters() {
        assert_eq!(short("Titanium"), "Titanium");
        let long = short(&"è".repeat(40));
        assert_eq!(long.chars().count(), TITLE_CHARS);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn the_island_hangs_from_the_top_around_the_notch() {
        let screen = at(0., 0., 1512., 982.);
        let notch = notch_of(screen, 38., at(0., 944., 663., 38.), at(849., 944., 663., 38.)).unwrap();
        assert_eq!(notch, at(663., 944., 186., 38.));
        for open in [false, true] {
            let f = island_frame(notch, open);
            assert_eq!(f.origin.y + f.size.height, 982.);
        }
        let open = island_frame(notch, true);
        assert_eq!(open.origin.x + open.size.width * 0.5, 756.);
        // The icons at the right of the notch stay free.
        let closed = island_frame(notch, false);
        assert_eq!(closed.origin.x + closed.size.width, 849.);
        assert!(notch_of(screen, 0., NSRect::ZERO, NSRect::ZERO).is_none());
    }
}
