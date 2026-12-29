//! Line icons drawn on a 16 by 16 grid, so that they share weight and follow the theme.

use eframe::egui::{
    Atom, Button, Color32, Id, Painter, Rect, Response, Shape, Stroke, Ui, WidgetInfo, WidgetType,
    pos2, vec2,
};

use super::theme;

pub(super) const SIZE: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Icon {
    Back,
    Refresh,
    Open,
    Export,
    Filter,
    Search,
    Analysis,
    Live,
    Options,
    Everything,
    Windows,
    Apps,
    Archive,
    Folder,
    Log,
    File,
    Close,
    Collapsed,
    Expanded,
    Checked,
    Unchecked,
    Critical,
    Error,
    Warning,
    Information,
    Verbose,
}

impl Icon {
    pub(super) fn level(level: Option<u8>) -> Self {
        match level {
            Some(1) => Self::Critical,
            Some(2) => Self::Error,
            Some(3) => Self::Warning,
            Some(0 | 4) => Self::Information,
            _ => Self::Verbose,
        }
    }
}

/// Paints an icon in the center of an area.
pub(super) fn paint(painter: &Painter, area: Rect, icon: Icon, color: Color32) {
    let origin = area.center() - vec2(SIZE, SIZE) / 2.0;
    let at = |(x, y): (f32, f32)| origin + vec2(x, y);
    let stroke = Stroke::new(1.4_f32, color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|point| at(*point)).collect(),
            stroke,
        ));
    };
    let outline = |points: &[(f32, f32)]| {
        painter.add(Shape::closed_line(
            points.iter().map(|point| at(*point)).collect(),
            stroke,
        ));
    };
    let ring = |center, radius| {
        painter.circle_stroke(at(center), radius, stroke);
    };
    let dot = |center, radius| {
        painter.circle_filled(at(center), radius, color);
    };
    let arc = |center: (f32, f32), radius: f32, from: f32, to: f32| {
        const STEPS: u8 = 16;
        let points = (0..=STEPS)
            .map(|step| {
                let angle = (from + (to - from) * f32::from(step) / f32::from(STEPS)).to_radians();
                at(center) + vec2(angle.cos(), angle.sin()) * radius
            })
            .collect();
        painter.add(Shape::line(points, stroke));
    };
    match icon {
        Icon::Back => {
            line(&[(13.5, 8.0), (3.0, 8.0)]);
            line(&[(7.0, 3.5), (2.5, 8.0), (7.0, 12.5)]);
        }
        Icon::Refresh => {
            arc((8.0, 8.0), 5.3, -20.0, 280.0);
            line(&[(13.6, 2.6), (13.2, 6.4), (9.6, 5.4)]);
        }
        Icon::Open => {
            line(&[
                (2.0, 13.0),
                (2.0, 3.0),
                (6.3, 3.0),
                (7.8, 5.0),
                (12.5, 5.0),
                (12.5, 7.3),
            ]);
            outline(&[(2.0, 13.0), (4.2, 7.3), (14.8, 7.3), (12.6, 13.0)]);
        }
        Icon::Export => {
            line(&[(8.0, 10.0), (8.0, 1.8)]);
            line(&[(4.8, 5.0), (8.0, 1.8), (11.2, 5.0)]);
            line(&[(2.5, 9.5), (2.5, 14.0), (13.5, 14.0), (13.5, 9.5)]);
        }
        Icon::Filter => outline(&[
            (2.0, 2.8),
            (14.0, 2.8),
            (9.5, 8.3),
            (9.5, 13.2),
            (6.5, 11.4),
            (6.5, 8.3),
        ]),
        Icon::Search => {
            ring((6.8, 6.8), 4.4);
            line(&[(10.1, 10.1), (14.0, 14.0)]);
        }
        Icon::Analysis => {
            line(&[(2.0, 14.0), (14.5, 14.0)]);
            line(&[(4.0, 11.6), (4.0, 8.0)]);
            line(&[(8.0, 11.6), (8.0, 2.5)]);
            line(&[(12.0, 11.6), (12.0, 5.5)]);
        }
        Icon::Live => {
            dot((8.0, 8.0), 2.0);
            arc((8.0, 8.0), 5.4, -50.0, 50.0);
            arc((8.0, 8.0), 5.4, 130.0, 230.0);
        }
        Icon::Options => {
            for (y, x) in [(3.5, 10.5), (8.0, 5.5), (12.5, 9.0)] {
                line(&[(2.0, y), (x - 1.9, y)]);
                line(&[(x + 1.9, y), (14.0, y)]);
                ring((x, y), 1.8);
            }
        }
        Icon::Everything => {
            ring((8.0, 8.0), 6.0);
            line(&[(2.0, 8.0), (14.0, 8.0)]);
            arc((3.6, 8.0), 7.4, -54.0, 54.0);
            arc((12.4, 8.0), 7.4, 126.0, 234.0);
        }
        Icon::Windows => {
            outline(&[(1.8, 2.8), (14.2, 2.8), (14.2, 10.8), (1.8, 10.8)]);
            line(&[(8.0, 10.8), (8.0, 13.8)]);
            line(&[(5.0, 13.8), (11.0, 13.8)]);
        }
        Icon::Apps => {
            for (x, y) in [(2.2, 2.2), (9.2, 2.2), (2.2, 9.2), (9.2, 9.2)] {
                outline(&[(x, y), (x + 4.6, y), (x + 4.6, y + 4.6), (x, y + 4.6)]);
            }
        }
        Icon::Archive => {
            outline(&[(1.8, 2.8), (14.2, 2.8), (14.2, 6.0), (1.8, 6.0)]);
            line(&[(2.9, 6.0), (2.9, 13.4), (13.1, 13.4), (13.1, 6.0)]);
            line(&[(6.3, 8.8), (9.7, 8.8)]);
        }
        Icon::Folder => outline(&[
            (1.8, 3.2),
            (6.2, 3.2),
            (7.8, 5.2),
            (14.2, 5.2),
            (14.2, 13.0),
            (1.8, 13.0),
        ]),
        Icon::Log => {
            outline(&[(3.0, 2.0), (13.0, 2.0), (13.0, 14.0), (3.0, 14.0)]);
            for y in [5.3, 8.0, 10.7] {
                line(&[(5.5, y), (10.5, y)]);
            }
        }
        Icon::File => {
            outline(&[
                (3.0, 2.0),
                (9.4, 2.0),
                (13.0, 5.6),
                (13.0, 14.0),
                (3.0, 14.0),
            ]);
            line(&[(9.2, 2.2), (9.2, 5.8), (12.8, 5.8)]);
        }
        Icon::Close => {
            line(&[(4.5, 4.5), (11.5, 11.5)]);
            line(&[(11.5, 4.5), (4.5, 11.5)]);
        }
        Icon::Collapsed => line(&[(6.2, 4.4), (9.8, 8.0), (6.2, 11.6)]),
        Icon::Expanded => line(&[(4.4, 6.2), (8.0, 9.8), (11.6, 6.2)]),
        Icon::Checked | Icon::Unchecked => {
            outline(&[(2.5, 2.5), (13.5, 2.5), (13.5, 13.5), (2.5, 13.5)]);
            if icon == Icon::Checked {
                line(&[(4.8, 8.2), (7.2, 10.6), (11.3, 5.4)]);
            }
        }
        // Each level has its own shape, so that color is not the only difference.
        Icon::Critical | Icon::Error => {
            let inside = if icon == Icon::Critical {
                dot((8.0, 8.0), 6.4);
                Stroke::new(1.7_f32, theme::base())
            } else {
                ring((8.0, 8.0), 5.7);
                stroke
            };
            for points in [[(5.7, 5.7), (10.3, 10.3)], [(10.3, 5.7), (5.7, 10.3)]] {
                painter.line_segment(points.map(at), inside);
            }
        }
        Icon::Warning => {
            outline(&[(8.0, 2.2), (14.4, 13.4), (1.6, 13.4)]);
            line(&[(8.0, 6.2), (8.0, 9.6)]);
            dot((8.0, 11.5), 0.9);
        }
        Icon::Information => {
            ring((8.0, 8.0), 5.7);
            line(&[(8.0, 7.4), (8.0, 11.0)]);
            dot((8.0, 5.2), 0.9);
        }
        Icon::Verbose => {
            ring((8.0, 8.0), 5.7);
            for x in [5.5, 8.0, 10.5] {
                dot((x, 8.0), 0.8);
            }
        }
    }
}

/// Button with an icon and, if there is room for it, its label.
///
/// The label always reaches the screen reader. The tooltip is up to the caller.
pub(super) fn button(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    compact: bool,
    selected: bool,
) -> Response {
    let id = Id::new("icon");
    let space = Atom::custom(id, vec2(SIZE, SIZE));
    let button = if compact {
        Button::new(space)
    } else {
        Button::new((space, label))
    };
    let output = button.selected(selected).atom_ui(ui);
    let color = match (ui.is_enabled(), selected) {
        (false, _) => theme::hint(),
        (true, true) => theme::accent(),
        (true, false) => theme::ink(),
    };
    if let Some(area) = output.rect(id) {
        paint(ui.painter(), area, icon, color);
    }
    output
        .response
        .widget_info(|| WidgetInfo::selected(WidgetType::Button, ui.is_enabled(), selected, label));
    output.response
}

/// Pixels of the window icon: a trace over a dark tile.
pub(crate) fn window() -> eframe::egui::IconData {
    const SIDE: u32 = 64;
    const TRACE: [(f32, f32); 6] = [
        (10.0, 36.0),
        (21.0, 36.0),
        (28.0, 15.0),
        (37.0, 50.0),
        (43.0, 36.0),
        (54.0, 36.0),
    ];
    let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for index in 0..SIDE * SIDE {
        let point = pos2((index % SIDE) as f32 + 0.5, (index / SIDE) as f32 + 0.5);
        let tile = Rect::from_min_max(pos2(14.0, 14.0), pos2(50.0, 50.0));
        // Distance to a rounded square and to the trace, softened over one pixel.
        let inside = (14.0 - tile.distance_to_pos(point)).clamp(0.0, 1.0);
        let distance = TRACE
            .windows(2)
            .map(|pair| {
                let (start, end) = (pos2(pair[0].0, pair[0].1), pos2(pair[1].0, pair[1].1));
                let along =
                    ((point - start).dot(end - start) / (end - start).length_sq()).clamp(0.0, 1.0);
                point.distance(start + (end - start) * along)
            })
            .fold(f32::MAX, f32::min);
        let trace = (3.6 - distance).clamp(0.0, 1.0);
        let mix = |tile: f32, trace_color: f32| (tile + (trace_color - tile) * trace) as u8;
        rgba.extend([
            mix(19.0, 118.0),
            mix(48.0, 228.0),
            mix(56.0, 198.0),
            (inside * 255.0) as u8,
        ]);
    }
    eframe::egui::IconData {
        rgba,
        width: SIDE,
        height: SIDE,
    }
}
