//! `rtph264depay` that hands on whole pictures.
//!
//! `decodebin` links the depayloader before anything stands behind it, so it settles for its default, one NAL at a
//! time (`alignment=nal`). The parser after it must then put pictures together for every decoder that wants whole
//! ones (all but libav's), and it only knows a picture has ended when the next one begins: each frame was shown one
//! frame late, and the last one of a change waited for whatever moved next. The RTP marker says where a picture
//! ends; asked for whole pictures, the depayloader uses it.

use gst::glib;
use gst::prelude::*;
use gst::subclass::prelude::*;

const NAME: &str = "desklinkh264depay";

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct WholePictures;

    #[glib::object_subclass]
    impl ObjectSubclass for WholePictures {
        const NAME: &'static str = "DeskLinkWholePictures";
        type Type = super::WholePictures;
        type ParentType = gst::Bin;
    }

    impl ObjectImpl for WholePictures {
        fn constructed(&self) {
            self.parent_constructed();
            let build = || -> Result<(), glib::BoolError> {
                let depay = gst::ElementFactory::make("rtph264depay").build()?;
                let whole = gst::ElementFactory::make("capsfilter")
                    .property("caps", whole_pictures())
                    .build()?;
                let bin = self.obj();
                bin.add_many([&depay, &whole])?;
                depay.link(&whole)?;
                for (name, element) in [("sink", &depay), ("src", &whole)] {
                    let inner = element
                        .static_pad(name)
                        .ok_or_else(|| glib::bool_error!("no {name} pad"))?;
                    let template = bin
                        .pad_template(name)
                        .ok_or_else(|| glib::bool_error!("no {name} template"))?;
                    let pad = gst::GhostPad::builder_from_template_with_target(&template, &inner)?
                        .name(name)
                        .build();
                    bin.add_pad(&pad)?;
                }
                Ok(())
            };
            if let Err(error) = build() {
                eprintln!("[DeskLink] {NAME}: {error}");
            }
        }
    }

    impl GstObjectImpl for WholePictures {}

    impl ElementImpl for WholePictures {
        fn metadata() -> Option<&'static gst::subclass::ElementMetadata> {
            static ABOUT: std::sync::OnceLock<gst::subclass::ElementMetadata> =
                std::sync::OnceLock::new();
            Some(ABOUT.get_or_init(|| {
                gst::subclass::ElementMetadata::new(
                    "H.264 whole-picture depayloader",
                    "Codec/Depayloader/Network/RTP",
                    "Takes H.264 out of RTP a whole picture at a time",
                    "DeskLink",
                )
            }))
        }

        fn pad_templates() -> &'static [gst::PadTemplate] {
            static PADS: std::sync::OnceLock<Vec<gst::PadTemplate>> = std::sync::OnceLock::new();
            PADS.get_or_init(|| {
                let rtp = gst::Caps::builder("application/x-rtp")
                    .field("media", "video")
                    .field("clock-rate", 90_000i32)
                    .field("encoding-name", "H264")
                    .build();
                [
                    ("sink", gst::PadDirection::Sink, rtp),
                    ("src", gst::PadDirection::Src, whole_pictures()),
                ]
                .into_iter()
                .filter_map(|(name, way, caps)| {
                    gst::PadTemplate::new(name, way, gst::PadPresence::Always, &caps).ok()
                })
                .collect()
            })
        }
    }

    impl BinImpl for WholePictures {}
}

glib::wrapper! {
    pub struct WholePictures(ObjectSubclass<imp::WholePictures>)
        @extends gst::Bin, gst::Element, gst::Object;
}

fn whole_pictures() -> gst::Caps {
    gst::Caps::builder("video/x-h264")
        .field("stream-format", "byte-stream")
        .field("alignment", "au")
        .build()
}

/// `decodebin` takes this one instead of `rtph264depay` from now on. Without the GStreamer plugin it wraps, nothing.
pub(super) fn offer() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if gst::ElementFactory::find("rtph264depay").is_none() {
            return;
        }
        let rank = gst::Rank::PRIMARY + 1;
        if let Err(error) = gst::Element::register(None, NAME, rank, WholePictures::static_type()) {
            eprintln!("[DeskLink] {error}");
        }
    });
}
