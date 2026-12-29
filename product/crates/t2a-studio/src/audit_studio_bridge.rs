use super::*;

#[test]
fn audit_studio_undo_restores_generated_prompt() {
    let backend = StudioBackend::new_offline();
    let mut state = StudioState::new(Some("audit-studio-missing"));
    assert!(crate::apply_flagship_to_workspace(&mut state));
    state.creator.bridge.session = Some("test".into());
    state.creator.mcp_control_allowed = true;
    let command = |action| {
        json!({"tool": "t2a_studio_command", "arguments": {
            "action":action,"sessionId":"test","payload":{"prompt":"GT Hypercar"}
        }})
    };
    let original = (state.creator.prompt.clone(), state.creator.spec.clone());
    dispatch(&mut state, &backend, &command("generate")).unwrap();
    assert_eq!(state.creator.prompt, "GT Hypercar");
    state.creator.prompt = "local draft".into();
    assert_eq!(
        dispatch(&mut state, &backend, &command("undo")),
        Err("Design changed locally")
    );
    state.creator.prompt = "GT Hypercar".into();
    dispatch(&mut state, &backend, &command("undo")).unwrap();
    assert_eq!((state.creator.prompt.clone(), state.creator.spec.clone()), original);
    dispatch(&mut state, &backend, &command("generate")).unwrap();
    state.creator.mcp_open = true;
    let ctx = crate::state_actions::audit_studio::ui::context();
    crate::state_actions::audit_studio::ui::click("Undo last edit", |events| {
        crate::state_actions::audit_studio::ui_frame(&ctx, events, |ui| show_bridge(ui.ctx(), &mut state, &backend))
    });
    assert_eq!((state.creator.prompt, state.creator.spec), original);
}
