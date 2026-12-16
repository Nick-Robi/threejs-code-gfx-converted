use egui::{Context, Event, Key, Modifiers, RawInput};
use t2a_studio::{backend::StudioBackend, render_workbench_ui, LeftActivityTab, StudioState};

fn navigate(tab: LeftActivityTab, key: Key) -> StudioState {
    let ctx = Context::default();
    let backend = StudioBackend::new_offline();
    let mut state = StudioState::new(None);
    state.left_activity = tab;
    state.show_history = tab == LeftActivityTab::History;
    let mut input = RawInput::default();
    input.events.push(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL,
    });
    for frame in [input, RawInput::default()] {
        ctx.run_ui(frame, |ui| render_workbench_ui(ui, &mut state, &backend))
            .textures_delta
            .clear();
    }
    state
}

#[test]
fn ctrl_b_hides_history_without_losing_the_selected_tab() {
    let state = navigate(LeftActivityTab::History, Key::B);
    assert!(!state.show_left_panel);
    assert_eq!(state.left_activity, LeftActivityTab::History);
    assert!(!state.show_history);
}

#[test]
fn ctrl_f_leaves_history_for_code_search() {
    let state = navigate(LeftActivityTab::History, Key::F);
    assert_eq!(state.left_activity, LeftActivityTab::Code);
    assert!(state.show_left_panel && state.code_find_open);
    assert!(!state.show_history);
}

#[test]
fn code_still_supports_both_shortcuts() {
    let hidden = navigate(LeftActivityTab::Code, Key::B);
    assert!(!hidden.show_left_panel && !hidden.show_history);
    let search = navigate(LeftActivityTab::Code, Key::F);
    assert_eq!(search.left_activity, LeftActivityTab::Code);
    assert!(search.show_left_panel && search.code_find_open);
}
