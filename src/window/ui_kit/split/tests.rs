use super::*;

fn spec() -> &'static Spec {
    &NOTES // default 320, min 220, other_min 360
}

#[test]
fn the_limits_keep_both_panes_usable() {
    // 1000 wide: half is 500; the editor would still have 500 (>= 360).
    assert_eq!(limits(spec(), 1000), (220, 500));
    // 700 wide: half is 350, the editor needs 360 -> 340.
    assert_eq!(limits(spec(), 700), (220, 340));
    // Too small for both: the column keeps its minimum.
    assert_eq!(limits(spec(), 500), (220, 220));
}

#[test]
fn a_width_is_clamped_and_unsized_splits_keep_it() {
    assert_eq!(shown(spec(), 100, 1000), 220);
    assert_eq!(shown(spec(), 900, 1000), 500);
    assert_eq!(shown(spec(), 320, 1000), 320);
    assert_eq!(shown(spec(), 320, 0), 320);
    assert_eq!(shown(spec(), 100, 0), 220);
}

#[test]
fn moves_step_jump_and_reset() {
    assert_eq!(moved(spec(), 320, 1000, Move::By(16)), 336);
    assert_eq!(moved(spec(), 320, 1000, Move::By(-64)), 256);
    assert_eq!(moved(spec(), 230, 1000, Move::By(-64)), 220);
    assert_eq!(moved(spec(), 490, 1000, Move::By(64)), 500);
    assert_eq!(moved(spec(), 320, 1000, Move::Min), 220);
    assert_eq!(moved(spec(), 320, 1000, Move::Max), 500);
    assert_eq!(moved(spec(), 450, 1000, Move::Reset), 320);
    assert_eq!(moved(spec(), 450, 600, Move::Reset), 240);
}

#[test]
fn stored_widths_are_sanitised() {
    let parsed =
        parse_store(r#"{"notes_split":340,"a":"wide","b":-5,"c":99999,"d":12.5,"e":99,"f":4000}"#);
    assert_eq!(
        parsed.into_iter().collect::<Vec<_>>(),
        vec![("f".to_string(), 4000), ("notes_split".to_string(), 340)]
    );
    assert!(parse_store("not json").is_empty());
    assert!(parse_store("[1,2]").is_empty());
}

#[test]
fn a_width_is_kept_per_page() {
    save("test_one_split", 301);
    save("test_two_split", 402);
    assert_eq!(load("test_one_split"), Some(301));
    assert_eq!(load("test_two_split"), Some(402));
    assert_eq!(load("test_missing_split"), None);
}

fn key(handle: &gtk::Box, key: gtk::gdk::Key, shift: bool) {
    let controller = handle
        .observe_controllers()
        .into_iter()
        .flatten()
        .find_map(|c| c.downcast::<gtk::EventControllerKey>().ok())
        .expect("the handle has a key controller");
    let state = if shift {
        gtk::gdk::ModifierType::SHIFT_MASK
    } else {
        gtk::gdk::ModifierType::empty()
    };
    let _ = controller.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &state]);
}

#[test]
fn the_keys_resize_and_reset_the_divider() {
    crate::test_display::run(|| {
        static TEST: Spec = Spec {
            key: "test_keys_split",
            label: "Resize the test list",
            default: 300,
            min: 200,
            other_min: 300,
        };
        let width = Rc::new(Cell::new(0));
        let seen = width.clone();
        let (_divider, handle) = Divider::new(&TEST, false, || 1200, move |w| seen.set(w));
        assert_eq!(width.get(), 300);
        key(&handle, gtk::gdk::Key::Right, false);
        assert_eq!(width.get(), 316);
        key(&handle, gtk::gdk::Key::Right, true);
        assert_eq!(width.get(), 380);
        key(&handle, gtk::gdk::Key::Left, false);
        assert_eq!(width.get(), 364);
        key(&handle, gtk::gdk::Key::End, false);
        assert_eq!(width.get(), 600);
        key(&handle, gtk::gdk::Key::Home, false);
        assert_eq!(width.get(), 200);
        key(&handle, gtk::gdk::Key::Return, false);
        assert_eq!(width.get(), 300);
        assert_eq!(load("test_keys_split"), Some(300));
        assert_eq!(handle.accessible_role(), gtk::AccessibleRole::Separator);
    });
}

#[test]
fn the_nav_split_gets_exact_bounds_and_no_handle_when_collapsed() {
    crate::test_display::run(|| {
        let split = adw::NavigationSplitView::new();
        let overlay = attach(&split, &CONTACTS);
        assert!(overlay.child().is_some());
        assert_eq!(split.min_sidebar_width(), split.max_sidebar_width());
        let handle = overlay
            .first_child()
            .and_then(|c| c.next_sibling())
            .expect("the handle overlay");
        split.set_collapsed(true);
        assert!(!handle.is_visible());
        split.set_collapsed(false);
        assert!(handle.is_visible());
    });
}
