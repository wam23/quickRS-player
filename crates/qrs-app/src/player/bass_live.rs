//! The live pocket: how far the last few right notes sat from the beat, while a bass part plays.

use eframe::egui::{Align2, Color32, Painter, Rect, Stroke, pos2, vec2};
use qrs_analysis::detect::{Judgement, NoteGroup};
use qrs_ui::paint;
use qrs_ui::theme::t;
use qrs_ui::units::px;

use crate::library::{caps, txt};

const WINDOW_SECONDS: f64 = 6.0;
const WINDOW_NOTES: usize = 8;
const MIN_NOTES: usize = 3;

pub(super) struct Timing {
    pub mean_ms: f64,
    pub spread_ms: f64,
    pub values_ms: Vec<f64>,
}

pub(super) fn timing(groups: &[NoteGroup], now: f64) -> Option<Timing> {
    let mut notes: Vec<(f64, f64)> = groups
        .iter()
        .filter(|g| matches!(g.state, Some(Judgement::Hit | Judgement::Early | Judgement::Late)))
        .filter(|g| g.dt.is_finite() && g.judged_wall.is_finite())
        .filter_map(|g| {
            (0.0..=WINDOW_SECONDS)
                .contains(&(now - g.judged_wall))
                .then_some((g.judged_wall, g.dt * 1000.0))
        })
        .collect();
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let notes = &notes[notes.len().saturating_sub(WINDOW_NOTES)..];
    if notes.len() < MIN_NOTES {
        return None;
    }
    let values_ms: Vec<f64> = notes.iter().map(|n| n.1).collect();
    let mean_ms = values_ms.iter().sum::<f64>() / values_ms.len() as f64;
    let spread_ms =
        (values_ms.iter().map(|v| (v - mean_ms).powi(2)).sum::<f64>() / values_ms.len() as f64).sqrt();
    Some(Timing {
        mean_ms,
        spread_ms,
        values_ms,
    })
}

/// The mean's colour: in pocket, within a perfect's reach, or off.
pub(super) fn mood(mean_ms: f64) -> Color32 {
    let th = t();
    if mean_ms.abs() <= qrs_analysis::take::ON_TIME_MS {
        th.hit
    } else if mean_ms.abs() <= qrs_analysis::detect::PERFECT * 1000.0 {
        th.late
    } else {
        th.miss
    }
}

fn graph_y(ms: f64, zero: f32, half_height: f32) -> f32 {
    zero - (ms.clamp(-100.0, 100.0) / 100.0) as f32 * half_height
}

/// A large recent-note timing chart over the top of the playing area.
pub(super) fn draw(p: &Painter, well: Rect, timing: &Timing) {
    let th = t();
    let width = well.width().min(px(820.0));
    let height = px(176.0);
    let plate = Rect::from_center_size(
        pos2(well.center().x, well.min.y + px(18.0) + height / 2.0),
        vec2(width, height),
    );
    paint::floating(p, plate, Some(16.0));
    let state = if timing.mean_ms.abs() <= qrs_analysis::take::ON_TIME_MS {
        "IN POCKET"
    } else if timing.mean_ms < 0.0 {
        "EARLY"
    } else {
        "LATE"
    };
    caps(
        p,
        "BASS POCKET",
        pos2(plate.min.x + px(20.0), plate.min.y + px(21.0)),
        10.0,
        Align2::LEFT_CENTER,
        None,
    );
    txt(
        p,
        &format!("{:+.0} ms", timing.mean_ms),
        pos2(plate.min.x + px(158.0), plate.min.y + px(21.0)),
        22.0,
        mood(timing.mean_ms),
        800,
        Align2::LEFT_CENTER,
        None,
    );
    txt(
        p,
        &format!(
            "{state}  ·  spread ±{:.0} ms  ·  {} notes",
            timing.spread_ms,
            timing.values_ms.len()
        ),
        pos2(plate.max.x - px(20.0), plate.min.y + px(21.0)),
        12.0,
        th.caption,
        600,
        Align2::RIGHT_CENTER,
        None,
    );

    let graph = Rect::from_min_max(
        pos2(plate.min.x + px(66.0), plate.min.y + px(49.0)),
        pos2(plate.max.x - px(20.0), plate.max.y - px(27.0)),
    );
    let zero = graph.center().y;
    let half_height = graph.height() / 2.0;
    for value in [100.0, 0.0, -100.0] {
        let y = graph_y(value, zero, half_height);
        p.line_segment(
            [pos2(graph.min.x, y), pos2(graph.max.x, y)],
            Stroke::new(
                px(if value == 0.0 { 1.5 } else { 0.8 }),
                if value == 0.0 { th.text_2 } else { th.line },
            ),
        );
        txt(
            p,
            &format!("{value:+.0}"),
            pos2(graph.min.x - px(10.0), y),
            9.0,
            th.caption,
            600,
            Align2::RIGHT_CENTER,
            None,
        );
    }
    let slot = graph.width() / timing.values_ms.len() as f32;
    let bar_width = (slot * 0.56).min(px(38.0)).max(px(4.0));
    for (i, value) in timing.values_ms.iter().enumerate() {
        let x = graph.min.x + (i as f32 + 0.5) * slot;
        let y = graph_y(*value, zero, half_height);
        let (top, bottom) = if *value > 0.0 {
            (y, zero)
        } else if *value < 0.0 {
            (zero, y)
        } else {
            (zero - px(1.0), zero + px(1.0))
        };
        let bar = Rect::from_min_max(pos2(x - bar_width / 2.0, top), pos2(x + bar_width / 2.0, bottom));
        p.rect_filled(bar, px(4.0), mood(*value));
    }
    txt(
        p,
        "OLDER",
        pos2(graph.min.x, plate.max.y - px(12.0)),
        9.0,
        th.caption,
        600,
        Align2::LEFT_CENTER,
        None,
    );
    txt(
        p,
        "NOW",
        pos2(graph.max.x, plate.max.y - px(12.0)),
        9.0,
        th.caption,
        600,
        Align2::RIGHT_CENTER,
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn group(state: Judgement, dt_ms: f64, judged_wall: f64) -> NoteGroup {
        NoteGroup {
            t: 0.0,
            midis: vec![],
            strings: vec![],
            muted: false,
            legato: false,
            state: Some(state),
            dt: dt_ms / 1000.0,
            judged_wall,
            last_check: 0.0,
            repeats: HashSet::new(),
            ringing: vec![],
        }
    }

    #[test]
    fn live_pocket_uses_recent_right_notes_and_needs_three() {
        let few = [
            group(Judgement::Hit, 10.0, 9.0),
            group(Judgement::Late, 20.0, 9.5),
        ];
        assert!(timing(&few, 10.0).is_none());

        let mut groups: Vec<_> = (0..10)
            .map(|i| group(Judgement::Hit, i as f64, 5.0 + i as f64 * 0.5))
            .collect();
        groups.push(group(Judgement::Miss, 1000.0, 9.9));
        groups.push(group(Judgement::Hit, -1000.0, 0.0));

        let result = timing(&groups, 10.0).unwrap();
        assert_eq!(result.mean_ms, 5.5); // the latest eight hits: 2..9 ms
        assert!((result.spread_ms - 2.291).abs() < 0.001);
        assert_eq!(result.values_ms, (2..10).map(f64::from).collect::<Vec<_>>());
    }

    #[test]
    fn graph_y_centres_zero_and_clamps_the_range() {
        assert_eq!(graph_y(0.0, 50.0, 40.0), 50.0);
        assert_eq!(graph_y(100.0, 50.0, 40.0), 10.0);
        assert_eq!(graph_y(-100.0, 50.0, 40.0), 90.0);
        assert_eq!(graph_y(200.0, 50.0, 40.0), 10.0);
    }
}
