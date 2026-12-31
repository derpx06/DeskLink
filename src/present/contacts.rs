//! A phone's contacts as a list to look through: what is searched, how it is cut into letters, and its words.

use crate::device_links::contacts::Contact;

/// What a search term is matched against: name, numbers (digits too),
/// emails and company, lowercased.
pub(crate) fn haystack(contact: &Contact) -> String {
    let mut words = vec![contact.name.clone()];
    for phone in &contact.phones {
        words.push(phone.number.clone());
        words.push(phone.number.chars().filter(char::is_ascii_digit).collect());
    }
    words.extend(contact.emails.iter().cloned());
    words.extend(contact.org.iter().cloned());
    words.join(" ").to_lowercase()
}

/// Rows built at once. A phone may share twenty thousand contacts, and a row
/// is a dozen widgets: only this many are drawn, and a search draws the
/// first of what matches.
pub(crate) const MAX_ROWS: usize = 300;

/// The count line while a refresh is out; cleared after 10 s without an answer.
pub(crate) const ASKING: &str = "Asking the device…";

/// The contacts to draw for `terms` (lowercased, space-separated: every one
/// must match), at most [`MAX_ROWS`], and how many matched in all.
#[cfg(test)]
pub(crate) fn select<'a>(all: &'a [Contact], terms: &str) -> (Vec<&'a Contact>, usize) {
    let haystacks: Vec<String> = all.iter().map(haystack).collect();
    select_in(all, &haystacks, terms)
}

/// [`select`] with each contact's search text already built (once per list,
/// not once per keystroke).
pub(crate) fn select_in<'a>(
    all: &'a [Contact],
    haystacks: &[String],
    terms: &str,
) -> (Vec<&'a Contact>, usize) {
    let words: Vec<&str> = terms.split_whitespace().collect();
    let mut matched = 0;
    let mut shown = Vec::new();
    for (contact, haystack) in all.iter().zip(haystacks) {
        if !words.is_empty() && !words.iter().all(|word| haystack.contains(word)) {
            continue;
        }
        matched += 1;
        if shown.len() < MAX_ROWS {
            shown.push(contact);
        }
    }
    (shown, matched)
}

/// "300 of 1,204 contacts from Pixel 9. Search to find the rest." and its
/// shorter forms.
pub(crate) fn count_words(
    shown: usize,
    matched: usize,
    total: usize,
    searching: bool,
    phone: &str,
) -> String {
    if searching {
        return match (matched, shown < matched) {
            (0, _) => String::new(),
            (1, _) => "1 match".to_string(),
            (_, false) => format!("{matched} matches"),
            (_, true) => format!("{shown} of {matched} matches. Type more to narrow it down."),
        };
    }
    match (total, shown < total) {
        (1, _) => format!("1 contact from {phone}"),
        (_, false) => format!("{total} contacts from {phone}"),
        (_, true) => format!("{shown} of {total} contacts from {phone}. Search to find the rest."),
    }
}

/// The section a name sorts under: its first letter, or "#".
pub(crate) fn section(name: &str) -> String {
    name.chars()
        .next()
        .filter(|c| c.is_alphabetic())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "#".to_string())
}

/// A contact's initials for its avatar: the first letters of its first and
/// last words, or "#" for a name that starts with a digit or a symbol.
pub(crate) fn initials(name: &str) -> String {
    let letter = |word: &str| word.chars().next().filter(|c| c.is_alphabetic());
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = words.first().and_then(|word| letter(word));
    let last = words
        .last()
        .filter(|_| words.len() > 1)
        .and_then(|word| letter(word));
    match (first, last) {
        (Some(a), Some(b)) => format!("{}{}", a.to_uppercase(), b.to_uppercase()),
        (Some(a), None) => a.to_uppercase().to_string(),
        _ => "#".to_string(),
    }
}

/// Whether an avatar can show an initial: only a name that starts with a
/// letter. A number or symbol gets the neutral person glyph instead.
pub(crate) fn has_initial(name: &str) -> bool {
    initials(name) != "#"
}

/// The subtitle to show under `name`: none when it only repeats it (a contact
/// saved as its own number), ignoring spaces, dashes and brackets.
pub(crate) fn subtitle_for(name: &str, subtitle: Option<String>) -> Option<String> {
    let bare = |text: &str| -> String {
        text.chars()
            .filter(|c| !c.is_whitespace() && !"-().\u{a0}".contains(*c))
            .collect()
    };
    subtitle.filter(|subtitle| bare(subtitle) != bare(name))
}

/// The palette slot (0..6) of a name: FNV-1a of the case-folded name, as the
/// Home notification tiles do, so a contact keeps its colour.
pub(crate) fn avatar_slot(name: &str) -> usize {
    let hash = name
        .trim()
        .to_lowercase()
        .bytes()
        .fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
    hash as usize % 6
}

/// The empty page's words. With a step its words and button come from it;
/// without one the phone shares them, or cannot be asked (an older build).
pub(crate) fn empty_words(phone: &str, kind: &str, step: bool, reachable: bool) -> String {
    if crate::peer_words::is_computer(kind) {
        format!("Contacts come from a phone, and {phone} is a computer. Choose or pair your phone to see them.")
    } else if step {
        String::new()
    } else if !reachable {
        format!("{phone} is away. Its contacts show here once it is back and shares them.")
    } else {
        // Allowed, or a build that cannot be asked: both read right.
        format!("{phone} has no contacts, or does not share them.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::contacts::parse_vcard;

    fn many(count: usize) -> Vec<Contact> {
        (0..count)
            .map(|index| {
                parse_vcard(
                    &format!("u{index}"),
                    &format!("FN:Person {index:05}\nTEL:555{index:05}"),
                )
                .unwrap()
            })
            .collect()
    }

    /// Twenty thousand contacts draw 300 rows, and a search draws the first
    /// 300 of what matches, counting all of it.
    #[test]
    fn a_huge_address_book_draws_a_bounded_list() {
        let all = many(20_000);
        let (shown, matched) = select(&all, "");
        assert_eq!((shown.len(), matched), (MAX_ROWS, 20_000));
        // Names Person 01230..01239, and the numbers that hold 0123 too.
        let (shown, matched) = select(&all, "person 0123");
        assert_eq!(shown.len(), matched);
        assert!((10..30).contains(&matched), "{matched}");
        let (shown, matched) = select(&all, "person");
        assert_eq!((shown.len(), matched), (MAX_ROWS, 20_000));
        let (shown, matched) = select(&all, "nobody");
        assert_eq!((shown.len(), matched), (0, 0));
    }

    #[test]
    fn the_count_says_what_is_hidden() {
        assert_eq!(
            count_words(3, 3, 3, false, "Pixel"),
            "3 contacts from Pixel"
        );
        assert_eq!(count_words(1, 1, 1, false, "Pixel"), "1 contact from Pixel");
        assert!(count_words(300, 300, 1204, false, "Pixel").contains("300 of 1204"));
        assert_eq!(count_words(2, 2, 50, true, "Pixel"), "2 matches");
        assert_eq!(count_words(1, 1, 50, true, "Pixel"), "1 match");
        assert_eq!(count_words(0, 0, 50, true, "Pixel"), "");
        assert!(count_words(300, 900, 5000, true, "Pixel").contains("narrow"));
    }

    #[test]
    fn contacts_sort_into_letter_sections_and_match_any_field() {
        assert_eq!(section("mara"), "M");
        assert_eq!(section("Åsa"), "Å");
        assert_eq!(section("+46 70"), "#");
        assert_eq!(section(""), "#");
        let contact = parse_vcard(
            "u",
            "FN:Mara Lindqvist\nTEL:+46 70-123\nEMAIL:mara@example.org\nORG:Acme",
        )
        .unwrap();
        let found = haystack(&contact);
        for term in ["mara", "lindq", "4670123", "70-123", "example.org", "acme"] {
            assert!(found.contains(term), "{term}");
        }
    }

    #[test]
    fn an_avatar_is_the_first_and_last_initials_or_a_hash() {
        assert_eq!(initials("Aashlesh Wawge"), "AW");
        assert_eq!(initials("mara"), "M");
        assert_eq!(initials("Åsa Berg Lindqvist"), "ÅL");
        assert_eq!(initials("+46 70 123"), "#");
        assert_eq!(initials(""), "#");
        assert_eq!(initials("  Dad "), "D");
        assert!(!has_initial("+917669551884") && !has_initial("97#") && has_initial("Dad"));
    }

    #[test]
    fn a_number_that_is_its_own_name_is_shown_once() {
        let some = |text: &str| Some(text.to_string());
        assert_eq!(
            subtitle_for("+1-650-460-3230", some("+1 650 460 3230")),
            None
        );
        assert_eq!(subtitle_for("82082 67328", some("82082 67328")), None);
        assert_eq!(
            subtitle_for("A Didu", some("+919405889256")),
            some("+919405889256")
        );
        assert_eq!(subtitle_for("Dad", None), None);
    }
}
