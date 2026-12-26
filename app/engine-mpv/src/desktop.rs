//! What a Linux desktop wants to know about a player: its media panel and the media keys (MPRIS), and that the
//! screen stays on while a film plays. On Windows mpv does both itself, because the window is its own.

use std::cell::RefCell;

use gtk::prelude::*;
use gtk::{gio, glib};

use scoutvision_core::PlayState;

const PANEL: &str = "org.mpris.MediaPlayer2.Player";
const PATH: &str = "/org/mpris/MediaPlayer2";
const DESCRIPTION: &str = r#"<node>
  <interface name="org.mpris.MediaPlayer2">
    <method name="Raise"/><method name="Quit"/>
    <property name="CanQuit" type="b" access="read"/><property name="CanRaise" type="b" access="read"/><property name="HasTrackList" type="b" access="read"/>
    <property name="Identity" type="s" access="read"/><property name="DesktopEntry" type="s" access="read"/>
    <property name="SupportedUriSchemes" type="as" access="read"/><property name="SupportedMimeTypes" type="as" access="read"/>
  </interface>
  <interface name="org.mpris.MediaPlayer2.Player">
    <method name="Next"/><method name="Previous"/><method name="Pause"/><method name="PlayPause"/><method name="Stop"/><method name="Play"/>
    <method name="Seek"><arg type="x" direction="in"/></method>
    <method name="SetPosition"><arg type="o" direction="in"/><arg type="x" direction="in"/></method>
    <method name="OpenUri"><arg type="s" direction="in"/></method>
    <property name="PlaybackStatus" type="s" access="read"/><property name="Metadata" type="a{sv}" access="read"/>
    <property name="Rate" type="d" access="read"/><property name="MinimumRate" type="d" access="read"/><property name="MaximumRate" type="d" access="read"/>
    <property name="Volume" type="d" access="read"/><property name="Position" type="x" access="read"/>
    <property name="CanGoNext" type="b" access="read"/><property name="CanGoPrevious" type="b" access="read"/>
    <property name="CanPlay" type="b" access="read"/><property name="CanPause" type="b" access="read"/>
    <property name="CanSeek" type="b" access="read"/><property name="CanControl" type="b" access="read"/>
  </interface>
</node>"#;

/// What the panel shows. Without a film it shows nothing.
#[derive(Clone, PartialEq, Default)]
pub struct Showing {
    pub title: Option<String>,
    pub state: Option<PlayState>,
    pub duration: f64,
    pub previous: bool,
    pub next: bool,
}

impl Showing {
    fn runs(&self) -> bool {
        self.title.is_some() && matches!(self.state, Some(PlayState::Playing | PlayState::Seeking | PlayState::Waiting))
    }

    fn property(&self, name: &str) -> glib::Variant {
        let has_film = self.title.is_some();
        match name {
            "Identity" => "ScoutVision".to_variant(),
            "DesktopEntry" => "ScoutVision".to_variant(),
            "SupportedUriSchemes" | "SupportedMimeTypes" => Vec::<String>::new().to_variant(),
            "PlaybackStatus" => if self.runs() { "Playing" } else if has_film { "Paused" } else { "Stopped" }.to_variant(),
            "Metadata" => {
                let facts = glib::VariantDict::new(None);
                if let Some(title) = &self.title {
                    facts.insert_value("mpris:trackid", &glib::variant::ObjectPath::try_from(format!("{PATH}/film")).expect("a plain path").to_variant());
                    facts.insert("xesam:title", title);
                    facts.insert("mpris:length", (self.duration * 1e6) as i64);
                }
                facts.end()
            }
            "Rate" | "MinimumRate" | "MaximumRate" | "Volume" => 1.0f64.to_variant(),
            "Position" => crate::position().map_or(0, |position| (position * 1e6) as i64).to_variant(),
            "CanGoNext" => self.next.to_variant(),
            "CanGoPrevious" => self.previous.to_variant(),
            "CanPlay" | "CanPause" => has_film.to_variant(),
            "CanControl" => true.to_variant(),
            _ => false.to_variant(),
        }
    }
}

#[derive(Default)]
struct Desktop {
    /// Empty until the first film. A desktop may have none.
    bus: Option<Option<gio::DBusConnection>>,
    showing: Showing,
    /// What the desktop answered to the wish that the screen stays on.
    wish: Option<u32>,
    is_asking: bool,
}

thread_local! {
    static DESKTOP: RefCell<Desktop> = RefCell::default();
}

/// Tells the desktop what plays. Called on the main thread, whenever it changed.
pub fn show(showing: Showing) {
    if DESKTOP.with_borrow(|desktop| desktop.showing == showing) {
        return;
    }
    let is_first = DESKTOP.with_borrow_mut(|desktop| {
        desktop.showing = showing.clone();
        desktop.bus.is_none()
    });
    if is_first {
        // A desktop without a session bus has no panel, and the film plays all the same.
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).and_then(|bus| register(&bus).map(|()| bus));
        let bus = bus.inspect_err(|error| eprintln!("the desktop's media panel is not there: {error}")).ok();
        DESKTOP.with_borrow_mut(|desktop| desktop.bus = Some(bus));
    }
    let Some(bus) = DESKTOP.with_borrow(|desktop| desktop.bus.clone().flatten()) else { return };
    let changed = glib::VariantDict::new(None);
    for name in ["PlaybackStatus", "Metadata", "CanGoNext", "CanGoPrevious", "CanPlay", "CanPause"] {
        changed.insert_value(name, &showing.property(name));
    }
    let news = (PANEL, changed.end(), Vec::<String>::new()).to_variant();
    let _ = bus.emit_signal(None, PATH, "org.freedesktop.DBus.Properties", "PropertiesChanged", Some(&news));
    keep_screen_on(&bus);
}

fn register(bus: &gio::DBusConnection) -> Result<(), glib::Error> {
    let description = gio::DBusNodeInfo::for_xml(DESCRIPTION)?;
    for name in ["org.mpris.MediaPlayer2", PANEL] {
        bus.register_object(PATH, &description.lookup_interface(name).expect("described above"))
            .method_call(|_, _, _, _, method, _, answer| {
                let word = match method {
                    "PlayPause" => "toggle",
                    "Play" => "play",
                    "Pause" | "Stop" => "pause",
                    "Next" => "next",
                    "Previous" => "previous",
                    _ => "",
                };
                crate::media_key(word);
                answer.return_value(None);
            })
            .property(|_, _, _, _, name| DESKTOP.with_borrow(|desktop| desktop.showing.property(name)))
            .build()?;
    }
    // With its own number, as a check may run beside the app.
    let name = format!("org.mpris.MediaPlayer2.scoutvision.instance{}", std::process::id());
    gio::bus_own_name_on_connection(bus, &name, gio::BusNameOwnerFlags::NONE, |_, _| {}, |_, _| {});
    Ok(())
}

/// Asks for it when a film begins to run, and gives it back when it stops. One question at a time:
/// the answer may come after the film was paused again.
fn keep_screen_on(bus: &gio::DBusConnection) {
    let (runs, wish) = DESKTOP.with_borrow_mut(|desktop| {
        let runs = desktop.showing.runs();
        if desktop.is_asking || runs == desktop.wish.is_some() {
            return (runs, None);
        }
        desktop.is_asking = runs;
        (runs, Some(desktop.wish.take()))
    });
    let Some(wish) = wish else { return };
    let (method, words) = match wish {
        Some(number) => ("UnInhibit", (number,).to_variant()),
        None if runs => ("Inhibit", ("ScoutVision", "A film is playing").to_variant()),
        None => return,
    };
    let again = bus.clone();
    let (service, path) = ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver");
    bus.call(Some(service), path, service, method, Some(&words), None, gio::DBusCallFlags::NONE, 5000, gio::Cancellable::NONE, move |answer| {
        if !runs {
            return;
        }
        let number = answer.ok().and_then(|answer| answer.child_value(0).get::<u32>());
        DESKTOP.with_borrow_mut(|desktop| {
            desktop.is_asking = false;
            desktop.wish = number;
        });
        // A desktop that does not know the question is not asked again until something changes.
        if number.is_some() {
            keep_screen_on(&again);
        }
    });
}
