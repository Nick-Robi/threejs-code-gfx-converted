use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::fonts::{font_medium, font_mono_medium};
use crate::icons::{draw_icon, IconKind};
use crate::state::{StudioState, WorkbenchTab};
use crate::theme::{palette_for, StudioPalette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StageStatus {
    Idle,
    Active,
    Pass,
    Fail,
}

fn draw_stage_node(
    ui: &mut Ui,
    p: &StudioPalette,
    label: &str,
    meta: &str,
    status: StageStatus,
    target_tab: Option<WorkbenchTab>,
    active_tab: &mut WorkbenchTab,
) {
    let (dot_col, text_col, meta_col) = match status {
        StageStatus::Idle => (p.border_strong, p.ink_muted, p.ink_dim),
        StageStatus::Active => (p.accent, p.accent, p.accent),
        StageStatus::Pass => (p.pass, p.ink_primary, p.ink_muted),
        StageStatus::Fail => (p.fail, p.fail, p.fail),
    };
    let lbl_galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_medium(12.0), text_col);
    let meta_galley = if meta.is_empty() {
        None
    } else {
        Some(
            ui.painter()
                .layout_no_wrap(meta.to_string(), font_mono_medium(11.5), meta_col),
        )
    };
    let meta_w = meta_galley.as_ref().map_or(0.0, |g| g.rect.width() + 6.0);
    let w = 6.0 + 7.0 + 6.0 + lbl_galley.rect.width() + meta_w + 6.0;
    let sense = if target_tab.is_some() { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), sense);

    let bg = if resp.hovered() && target_tab.is_some() {
        p.bg_hover
    } else if status == StageStatus::Active {
        p.accent_tint
    } else if status == StageStatus::Fail {
        p.fail_bg
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(4), bg);
    }
    let dot_center = Pos2::new(rect.left() + 9.5, rect.center().y);
    if status == StageStatus::Idle {
        painter.circle_stroke(dot_center, 3.0, Stroke::new(1.3, dot_col));
    } else {
        painter.circle_filled(dot_center, 3.0, dot_col);
    }
    let text_x = rect.left() + 18.0;
    painter.galley(
        Pos2::new(text_x, rect.center().y - lbl_galley.rect.height() * 0.5),
        lbl_galley,
        text_col,
    );
    if let Some(mg) = meta_galley {
        let mx = rect.right() - 6.0 - mg.rect.width();
        painter.galley(
            Pos2::new(mx, rect.center().y - mg.rect.height() * 0.5),
            mg,
            meta_col,
        );
    }
    if let Some(tab) = target_tab {
        if resp.clicked() {
            *active_tab = tab;
        }
    }
}

fn draw_stage_connector(ui: &mut Ui, p: &StudioPalette, lit: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 24.0), Sense::hover());
    let col = if lit { p.ink_muted } else { p.border_strong };
    let c = rect.center();
    let painter = ui.painter();
    painter.line_segment(
        [Pos2::new(c.x - 2.0, c.y - 3.5), Pos2::new(c.x + 2.0, c.y)],
        Stroke::new(1.3, col),
    );
    painter.line_segment(
        [Pos2::new(c.x + 2.0, c.y), Pos2::new(c.x - 2.0, c.y + 3.5)],
        Stroke::new(1.3, col),
    );
}

fn tab_icon(tab: WorkbenchTab) -> IconKind {
    match tab {
        WorkbenchTab::Turnaround => IconKind::Camera,
        WorkbenchTab::Viewport3D => IconKind::Cube,
        WorkbenchTab::SkeletonXRay => IconKind::Skeleton,
        WorkbenchTab::ParityDiff => IconKind::SplitDiff,
        WorkbenchTab::UvAtlasPbr => IconKind::UvGrid,
        WorkbenchTab::OutputsRecipe => IconKind::Outputs,
    }
}

fn tab_short_label(tab: WorkbenchTab) -> &'static str {
    match tab {
        WorkbenchTab::Turnaround => "Turnaround",
        WorkbenchTab::Viewport3D => "3D Viewport",
        WorkbenchTab::SkeletonXRay => "Skeleton X-Ray",
        WorkbenchTab::ParityDiff => "1:1 Parity Diff",
        WorkbenchTab::UvAtlasPbr => "UV Atlas & PBR",
        WorkbenchTab::OutputsRecipe => "Outputs & Recipe",
    }
}

pub fn show_pipeline_rail_and_tabs(ui: &mut Ui, state: &mut StudioState) {
    let p = palette_for(state.theme_grade);
    let code_status = if state.analysis.is_some() {
        StageStatus::Pass
    } else if state.analysis_error.is_some() {
        StageStatus::Fail
    } else {
        StageStatus::Idle
    };
    let updating = state.creator.preview.is_some() || state.creator.pending.is_some();
    let geom_status = if updating || state.is_running_job && state.job_progress_pct < 50.0 {
        StageStatus::Active
    } else if state.shared_scene.is_some() {
        StageStatus::Pass
    } else {
        StageStatus::Idle
    };
    let bake_status = if state.creator.export.is_some() || state.is_running_job && (50.0..85.0).contains(&state.job_progress_pct) {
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
    if panel_w >= 510.0 {
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(panel_w);
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            draw_stage_node(ui, p, "Code", code_meta, code_status, None, &mut state.active_tab);
            draw_stage_connector(ui, p, geom_status != StageStatus::Idle);
            draw_stage_node(
                ui,
                p,
                "Geometry",
                &geom_meta,
                geom_status,
                Some(WorkbenchTab::Viewport3D),
                &mut state.active_tab,
            );
            draw_stage_connector(ui, p, bake_status != StageStatus::Idle);
            draw_stage_node(
                ui,
                p,
                "PBR Bake",
                &bake_meta,
                bake_status,
                Some(WorkbenchTab::UvAtlasPbr),
                &mut state.active_tab,
            );
            draw_stage_connector(ui, p, qa_status != StageStatus::Idle);
            draw_stage_node(
                ui,
                p,
                "14-View QA",
                qa_meta,
                qa_status,
                Some(WorkbenchTab::ParityDiff),
                &mut state.active_tab,
            );
        });

        ui.add_space(4.0);
    }

    let mut active_underline: Option<(f32, f32, f32)> = None;
    let mut row_bottoms: Vec<f32> = Vec::new();
    let strip_left = ui.cursor().left();
    let strip_right = strip_left + panel_w;

    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(panel_w);
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
        for tab in WorkbenchTab::ALL {
            let selected = state.active_tab == tab;
            let label = if panel_w >= 760.0 { tab_short_label(tab) } else {
                match tab {
                    WorkbenchTab::Viewport3D => "Scene",
                    WorkbenchTab::Turnaround => "Views",
                    WorkbenchTab::SkeletonXRay => "Rig",
                    WorkbenchTab::ParityDiff => "Diff",
                    WorkbenchTab::UvAtlasPbr => "UV",
                    WorkbenchTab::OutputsRecipe => "Files",
                }
            };
            let galley = ui
                .painter()
                .layout_no_wrap(label.to_string(), font_medium(12.5), p.ink_primary);
            let size = Vec2::new(8.0 + 13.0 + 6.0 + galley.rect.width() + 10.0, 30.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            let fg = if selected || resp.hovered() {
                p.ink_primary
            } else {
                p.ink_muted
            };
            let icon_col = if selected {
                p.accent
            } else if resp.hovered() {
                p.ink_primary
            } else {
                p.ink_muted
            };
            let painter = ui.painter();
            if !selected && resp.hovered() {
                painter.rect_filled(
                    rect,
                    CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 },
                    p.bg_hover,
                );
            }
            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.left() + 14.5, rect.center().y),
                Vec2::splat(12.5),
            );
            draw_icon(painter, icon_rect, tab_icon(tab), icon_col);
            painter.galley(
                Pos2::new(rect.left() + 27.0, rect.center().y - galley.rect.height() * 0.5),
                galley,
                fg,
            );
            if row_bottoms.last().is_none_or(|&b| (b - rect.bottom()).abs() > 2.0) {
                row_bottoms.push(rect.bottom());
            }
            if selected {
                active_underline = Some((rect.left(), rect.right(), rect.bottom()));
            }
            if resp.on_hover_text(tab.label()).clicked() {
                state.active_tab = tab;
            }
        }
    });

    for row_bottom in row_bottoms {
        ui.painter().line_segment(
            [Pos2::new(strip_left, row_bottom), Pos2::new(strip_right, row_bottom)],
            Stroke::new(1.0, p.border),
        );
    }
    if let Some((x0, x1, y)) = active_underline {
        let underline_y = y - 0.5;
        ui.painter().line_segment(
            [Pos2::new(x0 + 2.0, underline_y), Pos2::new(x1 - 2.0, underline_y)],
            Stroke::new(2.0, p.accent),
        );
    }
    let _ = Align2::LEFT_CENTER;
}
