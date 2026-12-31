//! What a device's camera can be asked for: a photo, a scanned document, the text in a picture, a QR code.

/// What each row asks for: kind, target, label, icon.
pub(crate) const CAPTURES: [(&str, &str, &str, &str); 5] = [
    (
        "photo",
        "clipboard",
        "Take a photo",
        "camera-photo-symbolic",
    ),
    (
        "photo",
        "file",
        "Take a photo as a file",
        "document-save-symbolic",
    ),
    ("scan", "file", "Scan a document (PDF)", "scanner-symbolic"),
    (
        "text",
        "clipboard",
        "Copy text from a picture",
        "format-text-plain-symbolic",
    ),
    ("qr", "clipboard", "Scan a QR code", "view-grid-symbolic"),
];

/// The rows to offer for a phone: its index in [`CAPTURES`] (the tray's verb)
/// and the row. "Copy Text" goes once the phone has said it cannot (its build
/// has the recogniser switched off, `-Pdesklink.ocr`).
pub(crate) fn offered(
    device_id: &str,
) -> impl Iterator<
    Item = (
        usize,
        &'static (&'static str, &'static str, &'static str, &'static str),
    ),
> {
    offered_for(crate::device_links::webrtc::capture::text_available(
        device_id,
    ))
}

fn offered_for(
    text: bool,
) -> impl Iterator<
    Item = (
        usize,
        &'static (&'static str, &'static str, &'static str, &'static str),
    ),
> {
    CAPTURES
        .iter()
        .enumerate()
        .filter(move |(_, (kind, ..))| text || *kind != "text")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_text_is_offered_only_while_the_phone_can_read_it() {
        let kinds = |text| {
            offered_for(text)
                .map(|(_, (kind, ..))| *kind)
                .collect::<Vec<_>>()
        };
        assert!(kinds(true).contains(&"text"));
        assert_eq!(kinds(false), ["photo", "photo", "scan", "qr"]);
        // The tray's verbs keep their place in CAPTURES.
        assert_eq!(offered_for(false).last().unwrap().0, 4);
    }

    /// Sentence case, like the rest of the app (QA4-19): the five rows, exactly.
    #[test]
    fn the_insert_rows_are_sentence_case() {
        let labels: Vec<&str> = CAPTURES.iter().map(|(_, _, label, _)| *label).collect();
        assert_eq!(
            labels,
            [
                "Take a photo",
                "Take a photo as a file",
                "Scan a document (PDF)",
                "Copy text from a picture",
                "Scan a QR code",
            ]
        );
    }
}
