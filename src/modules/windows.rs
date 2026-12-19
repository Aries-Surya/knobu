//! FancyZones layout math and Unified Desktop Window Bridge (Milestone 5 & 13).

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ZoneRect {
    pub index: usize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub const ZONE_PRESETS: &[(&str, &str)] = &[
    ("2col", "2 Columns (50 / 50)"),
    ("3col", "3 Columns (33 / 33 / 33)"),
    ("2x2", "2x2 Grid (4 Quadrants)"),
    ("priority", "Priority Grid (25 / 50 / 25)"),
    ("left_main", "Focus + Stack (65 / 35 split)"),
];

pub fn compute_zones(
    preset: &str,
    screen_w: i32,
    screen_h: i32,
    gap: i32,
    work_x: i32,
    work_y: i32,
) -> Vec<ZoneRect> {
    let g = gap.max(0);
    let usable_w = (screen_w - 2 * g).max(100);
    let usable_h = (screen_h - 2 * g).max(100);
    let x0 = work_x + g;
    let y0 = work_y + g;

    match preset {
        "3col" => {
            let w = (usable_w - 2 * g) / 3;
            vec![
                ZoneRect { index: 0, x: x0, y: y0, width: w, height: usable_h },
                ZoneRect { index: 1, x: x0 + w + g, y: y0, width: w, height: usable_h },
                ZoneRect { index: 2, x: x0 + 2 * (w + g), y: y0, width: usable_w - 2 * (w + g), height: usable_h },
            ]
        }
        "2x2" => {
            let w = (usable_w - g) / 2;
            let h = (usable_h - g) / 2;
            vec![
                ZoneRect { index: 0, x: x0, y: y0, width: w, height: h },
                ZoneRect { index: 1, x: x0 + w + g, y: y0, width: usable_w - w - g, height: h },
                ZoneRect { index: 2, x: x0, y: y0 + h + g, width: w, height: usable_h - h - g },
                ZoneRect { index: 3, x: x0 + w + g, y: y0 + h + g, width: usable_w - w - g, height: usable_h - h - g },
            ]
        }
        "priority" => {
            let w_side = ((usable_w - 2 * g) as f64 * 0.25) as i32;
            let w_mid = usable_w - 2 * w_side - 2 * g;
            vec![
                ZoneRect { index: 0, x: x0, y: y0, width: w_side, height: usable_h },
                ZoneRect { index: 1, x: x0 + w_side + g, y: y0, width: w_mid, height: usable_h },
                ZoneRect { index: 2, x: x0 + w_side + w_mid + 2 * g, y: y0, width: w_side, height: usable_h },
            ]
        }
        "left_main" => {
            let w_left = ((usable_w - g) as f64 * 0.65) as i32;
            let w_right = usable_w - w_left - g;
            let h_half = (usable_h - g) / 2;
            vec![
                ZoneRect { index: 0, x: x0, y: y0, width: w_left, height: usable_h },
                ZoneRect { index: 1, x: x0 + w_left + g, y: y0, width: w_right, height: h_half },
                ZoneRect { index: 2, x: x0 + w_left + g, y: y0 + h_half + g, width: w_right, height: usable_h - h_half - g },
            ]
        }
        _ => {
            let w = (usable_w - g) / 2;
            vec![
                ZoneRect { index: 0, x: x0, y: y0, width: w, height: usable_h },
                ZoneRect { index: 1, x: x0 + w + g, y: y0, width: usable_w - w - g, height: usable_h },
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_all_presets() {
        assert_eq!(compute_zones("2col", 1920, 1080, 8, 0, 0).len(), 2);
        assert_eq!(compute_zones("3col", 1920, 1080, 8, 0, 0).len(), 3);
        assert_eq!(compute_zones("2x2", 1920, 1080, 8, 0, 0).len(), 4);
        assert_eq!(compute_zones("priority", 1920, 1080, 8, 0, 0).len(), 3);
        assert_eq!(compute_zones("left_main", 1920, 1080, 8, 0, 0).len(), 3);
    }
}
