//! The part of gtk4's surface the engine uses on Windows: GLib, GIO and gdk-pixbuf. No GTK is linked.
pub use {gdk_pixbuf, gio, glib};
pub mod gdk;
pub mod prelude {
    pub use gdk_pixbuf::prelude::*;
    pub use gio::prelude::*;
    pub use glib::prelude::*;
}
