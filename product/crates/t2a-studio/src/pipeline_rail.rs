use egui::{Color32, CornerRadius, Frame, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::fonts::{font_medium, font_mono_medium};
use crate::icons::{draw_icon, IconKind};
use crate::state::{StudioState, WorkbenchTab};
use crate::theme::{
    BG_ELEVATED, BG_HOVER, BG_PANEL, BG_SURFACE, BORDER, BORDER_SUBTLE, BRONZE, BRONZE_TINT,
    CRIMSON, EMERALD, ICE, TEXT_DIM, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StageStatus {
    Idle,
    Active,
    Pass,
    Fail,
}

fn stage_colors(status: StageStatus) -> (Color32, Color32, Color32) {
    match status {
        StageStatus::Idle => (BG_SURFACE, BORDER, TEXT_DIM),
        StageStatus::Active => (BRONZE_TINT, BRONZE, BRONZE),
        StageStatus::Pass => (BG_ELEVATED, EMERALD, TEXT_PRIMARY),
        StageStatus::Fail => (BG_ELEVATED, CRIMSON, CRIMSON),
    }
}

fn draw_stage_node(
    ui: &mut Ui,
    label: &str,
    meta: &str,
    status: StageStatus,
    target_tab: Option<WorkbenchTab>,
    active_tab: &mut WorkbenchTab,
) {
    let (_, dot_col, text_col) = stage_colors(status);
    let lbl_galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_medium(12.0), text_col);
    let meta_galley = if meta.is_empty() {
        None
    } else {
        Some(
            ui.painter()
                .layout_no_wrap(meta.to_string(), font_mono_medium(11.5), TEXT_MUTED),
        )
    };
    let meta_w = meta_galley.as_ref().map_or(0.0, |g| g.rect.width() + 6.0);
    let w = 8.0 + 7.0 + 6.0 + lbl_galley.rect.width() + meta_w + 8.0;
    let sense = if target_tab.is_some() { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), sense);

    let bg = if resp.hovered() && target_tab.is_some() {
        BG_HOVER
    } else if status == StageStatus::Active {
        BRONZE_TINT
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(4), bg);
    }
    let dot_center = Pos2::new(rect.left() + 11.5, rect.center().y);
    if status == StageStatus::Idle {
        painter.circle_stroke(dot_center, 3.0, Stroke::new(1.3, dot_col));
    } else {
        painter.circle_filled(dot_center, 3.2, dot_col);
    }
    let text_x = rect.left() + 20.0;
    painter.galley(
        Pos2::new(text_x, rect.center().y - lbl_galley.rect.height() * 0.5),
        lbl_galley,
        text_col,
    );
    if let Some(mg) = meta_galley {
        let mx = rect.right() - 8.0 - mg.rect.width();
        painter.galley(
            Pos2::new(mx, rect.center().y - mg.rect.height() * 0.5),
            mg,
            TEXT_MUTED,
        );
    }
    if let Some(tab) = target_tab {
        if resp.clicked() {
            *active_tab = tab;
        }
    }
}

fn draw_stage_connector(ui: &mut Ui, lit: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 24.0), Sense::hover());
    let col = if lit { ICE } else { BORDER };
    let y = rect.center().y;
    let p = ui.painter();
    p.line_segment([Pos2::new(rect.left() + 1.0, y), Pos2::new(rect.right() - 2.0, y)], Stroke::new(1.2, col));
    p.line_segment(
        [Pos2::new(rect.right() - 5.0, y - 3.0), Pos2::new(rect.right() - 1.5, y)],
        Stroke::new(1.2, col),
    );
    p.line_segment(
        [Pos2::new(rect.right() - 5.0, y + 3.0), Pos2::new(rect.right() - 1.5, y)],
        Stroke::new(1.2, col),
    );
}

fn tab_icon(tab: WorkbenchTab) -> IconKind {
    match tab {
        WorkbenchTab::Viewport3D => IconKind::Cube,
        WorkbenchTab::SkeletonXRay => IconKind::Skeleton,
        WorkbenchTab::ParityDiff => IconKind::SplitDiff,
        WorkbenchTab::UvAtlasPbr => IconKind::UvGrid,
        WorkbenchTab::OutputsRecipe => IconKind::Outputs,
    }
}

fn tab_short_label(tab: WorkbenchTab) -> &'static str {
    match tab {
        WorkbenchTab::Viewport3D => "3D Viewport",
        WorkbenchTab::SkeletonXRay => "Skeleton X-Ray",
        WorkbenchTab::ParityDiff => "1:1 Parity Diff",
        WorkbenchTab::UvAtlasPbr => "UV Atlas & PBR",
        WorkbenchTab::OutputsRecipe => "Outputs & Recipe",
    }
}

pub fn show_pipeline_rail_and_tabs(ui: &mut Ui, state: &mut StudioState) {
    let code_status = if state.analysis.is_some() {
        StageStatus::Pass
    } else if state.analysis_error.is_some() {
        StageStatus::Fail
    } else {
        StageStatus::Idle
    };
    let geom_status = if state.is_running_job && state.job_progress_pct < 50.0 {
        StageStatus::Active
    } else if state.loaded_job.as_ref().is_some_and(|j| j.glb_scene.is_some()) {
        StageStatus::Pass
    } else {
        StageStatus::Idle
    };
    let bake_status = if state.is_running_job && (50.0..85.0).contains(&state.job_progress_pct) {
        StageStatus::Active
    } else if state.loaded_job.as_ref().is_some_and(|j| !j.materials.is_empty()) {
        StageStatus::Pass
    } else {
        StageStatus::Idle
    };
    let qa_status = if state.is_running_job && state.job_progress_pct >= 85.0 {
        StageStatus::Active
    } else {
        match state.loaded_job.as_ref().and_then(|j| j.parity_report.as_ref()) {
            Some(r) if r.passed => StageStatus::Pass,
            Some(_) => StageStatus::Fail,
            None => StageStatus::Idle,
        }
    };

    let code_meta = state
        .analysis
        .as_ref()
        .map(|a| match a.renderer_mode {
            t2a_types::RendererMode::WebgpuTsl => "TSL",
            t2a_types::RendererMode::R3f => "R3F",
            t2a_types::RendererMode::Webgl2 => "GL2",
        })
        .unwrap_or("");
    let geom_meta = state
        .loaded_job
        .as_ref()
        .map(|j| {
            if j.total_triangles >= 1000 {
                format!("{:.1}k", j.total_triangles as f32 / 1000.0)
            } else {
                format!("{}", j.total_triangles)
            }
        })
        .unwrap_or_default();
    let bake_meta = state
        .loaded_job
        .as_ref()
        .map(|j| format!("{}m", j.materials.len()))
        .unwrap_or_default();
    let qa_meta = state
        .loaded_job
        .as_ref()
        .and_then(|j| j.parity_report.as_ref())
        .map(|r| if r.passed { "14/14" } else { "FAIL" })
        .unwrap_or("");

    let panel_w = ui.available_width().max(120.0);
    Frame::NONE
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.set_max_width((panel_w - 12.0).max(100.0));
            ui.set_min_width((panel_w - 12.0).max(100.0));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                draw_stage_node(ui, "Code", code_meta, code_status, None, &mut state.active_tab);
                draw_stage_connector(ui, geom_status != StageStatus::Idle);
                draw_stage_node(
                    ui,
                    "Geometry",
                    &geom_meta,
                    geom_status,
                    Some(WorkbenchTab::Viewport3D),
                    &mut state.active_tab,
                );
                draw_stage_connector(ui, bake_status != StageStatus::Idle);
                draw_stage_node(
                    ui,
                    "PBR Bake",
                    &bake_meta,
                    bake_status,
                    Some(WorkbenchTab::UvAtlasPbr),
                    &mut state.active_tab,
                );
                draw_stage_connector(ui, qa_status != StageStatus::Idle);
                draw_stage_node(
                    ui,
                    "14-View QA",
                    qa_meta,
                    qa_status,
                    Some(WorkbenchTab::ParityDiff),
                    &mut state.active_tab,
                );
            });
        });

    ui.add_space(6.0);

    // WHY(invariant): Concentric `CornerRadius` (outer 6px = inner 4px + 2px padding) keeps segmented controls crisp.
    Frame::NONE
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.set_max_width((panel_w - 4.0).max(100.0));
            ui.set_min_width((panel_w - 4.0).max(100.0));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                for tab in WorkbenchTab::ALL {
                    let selected = state.active_tab == tab;
                    let label = tab_short_label(tab);
                    let galley = ui
                        .painter()
                        .layout_no_wrap(label.to_string(), font_medium(12.0), TEXT_PRIMARY);
                    let size = Vec2::new(8.0 + 12.0 + 5.0 + galley.rect.width() + 9.0, 26.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    let fill = if selected {
                        BG_ELEVATED
                    } else if resp.hovered() {
                        BG_SURFACE
                    } else {
                        Color32::TRANSPARENT
                    };
                    let fg = if selected {
                        TEXT_PRIMARY
                    } else if resp.hovered() {
                        TEXT_SECONDARY
                    } else {
                        TEXT_MUTED
                    };
                    let icon_col = if selected { BRONZE } else { fg };
                    let painter = ui.painter();
                    if fill != Color32::TRANSPARENT {
                        painter.rect_filled(rect, CornerRadius::same(4), fill);
                    }
                    if selected {
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(4),
                            Stroke::new(1.0, BORDER),
                            StrokeKind::Inside,
                        );
                        painter.line_segment(
                            [
                                Pos2::new(rect.left() + 8.0, rect.bottom() - 1.0),
                                Pos2::new(rect.right() - 8.0, rect.bottom() - 1.0),
                            ],
                            Stroke::new(2.0, BRONZE),
                        );
                    }
                    let icon_rect = Rect::from_center_size(
                        Pos2::new(rect.left() + 14.0, rect.center().y),
                        Vec2::splat(12.0),
                    );
                    draw_icon(painter, icon_rect, tab_icon(tab), icon_col);
                    painter.galley(
                        Pos2::new(rect.left() + 25.0, rect.center().y - galley.rect.height() * 0.5),
                        galley,
                        fg,
                    );
                    if resp.clicked() {
                        state.active_tab = tab;
                    }
                }
            });
        });
}
