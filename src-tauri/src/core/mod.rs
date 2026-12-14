pub mod capture;
pub mod clipboard;
pub mod drawing;
pub mod ocr;
pub mod storage;
pub mod translation;

/// Annotation model shared with the overlay frontend.
///
/// The overlay renders annotations on a canvas at full resolution and exports
/// a PNG; this module only describes the shapes so that exports can be
/// validated and logged.
pub mod annotations {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
    pub struct Point {
        pub x: f32,
        pub y: f32,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(tag = "kind", rename_all = "lowercase")]
    pub enum Annotation {
        Pen {
            points: Vec<Point>,
            color: String,
            width: f32,
        },
        Arrow {
            from: Point,
            to: Point,
            color: String,
            width: f32,
        },
        Text {
            at: Point,
            text: String,
            color: String,
            size: f32,
        },
    }

    /// Bounding box of all annotations, used by tests and diagnostics.
    pub fn bounds(items: &[Annotation]) -> Option<(f32, f32, f32, f32)> {
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        let mut seen = false;
        let mut visit = |x: f32, y: f32| {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        };
        for item in items {
            match item {
                Annotation::Pen { points, .. } => {
                    for p in points {
                        seen = true;
                        visit(p.x, p.y);
                    }
                }
                Annotation::Arrow { from, to, .. } => {
                    seen = true;
                    visit(from.x, from.y);
                    visit(to.x, to.y);
                }
                Annotation::Text { at, .. } => {
                    seen = true;
                    visit(at.x, at.y);
                }
            }
        }
        if seen {
            Some((min_x, min_y, max_x, max_y))
        } else {
            None
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn bounds_cover_all_shapes() {
            let items = vec![
                Annotation::Pen {
                    points: vec![Point { x: 10.0, y: 20.0 }, Point { x: 30.0, y: 5.0 }],
                    color: "#fff".into(),
                    width: 3.0,
                },
                Annotation::Arrow {
                    from: Point { x: 100.0, y: 100.0 },
                    to: Point { x: 50.0, y: 60.0 },
                    color: "#68A7FF".into(),
                    width: 4.0,
                },
            ];
            let (x0, y0, x1, y1) = bounds(&items).unwrap();
            assert_eq!((x0, y0), (10.0, 5.0));
            assert_eq!((x1, y1), (100.0, 100.0));
        }

        #[test]
        fn empty_bounds_is_none() {
            assert!(bounds(&[]).is_none());
        }
    }
}
