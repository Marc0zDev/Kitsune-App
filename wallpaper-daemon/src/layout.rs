//! Encaixe do vídeo em cada monitor.

use core_win32::Fit;
use windows::Win32::{Foundation::RECT, Media::MediaFoundation::MFVideoNormalizedRect};

/// Recorte do vídeo (0.0-1.0) e retângulo de destino em pixels.
pub fn place(fit: Fit, video: (u32, u32), monitor: RECT) -> (MFVideoNormalizedRect, RECT) {
    let full = MFVideoNormalizedRect {
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 1.0,
    };
    let (w, h) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
    let video_aspect = video.0 as f32 / video.1 as f32;
    // > 1: o vídeo é proporcionalmente mais largo que o monitor.
    let ratio = video_aspect / (w as f32 / h as f32);

    match fit {
        Fit::Stretch => (full, monitor),
        Fit::Cover => {
            let (crop_x, crop_y) = if ratio > 1.0 {
                ((1.0 - 1.0 / ratio) / 2.0, 0.0)
            } else {
                (0.0, (1.0 - ratio) / 2.0)
            };
            let src = MFVideoNormalizedRect {
                left: crop_x,
                top: crop_y,
                right: 1.0 - crop_x,
                bottom: 1.0 - crop_y,
            };
            (src, monitor)
        }
        Fit::Contain => {
            let (bar_x, bar_y) = if ratio > 1.0 {
                (0, ((h as f32 - h as f32 / ratio) / 2.0).round() as i32)
            } else {
                (((w as f32 - w as f32 * ratio) / 2.0).round() as i32, 0)
            };
            let dst = RECT {
                left: monitor.left + bar_x,
                top: monitor.top + bar_y,
                right: monitor.right - bar_x,
                bottom: monitor.bottom - bar_y,
            };
            (full, dst)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn src(r: MFVideoNormalizedRect) -> [f32; 4] {
        [r.left, r.top, r.right, r.bottom]
    }

    #[test]
    fn same_aspect_is_untouched() {
        for fit in [Fit::Cover, Fit::Contain, Fit::Stretch] {
            let (s, d) = place(fit, (3840, 2160), HD);
            assert_eq!(src(s), [0.0, 0.0, 1.0, 1.0]);
            assert_eq!(d, HD);
        }
    }

    #[test]
    fn cover_crops_the_sides_of_a_wide_video() {
        let (s, d) = place(Fit::Cover, (3840, 1080), HD);
        assert_eq!(src(s), [0.25, 0.0, 0.75, 1.0]);
        assert_eq!(d, HD);
    }

    #[test]
    fn contain_letterboxes_and_pillarboxes() {
        let (_, wide) = place(Fit::Contain, (3840, 1080), HD);
        assert_eq!(
            wide,
            RECT {
                top: 270,
                bottom: 810,
                ..HD
            }
        );
        let (_, square) = place(Fit::Contain, (1080, 1080), HD);
        assert_eq!(
            square,
            RECT {
                left: 420,
                right: 1500,
                ..HD
            }
        );
    }

    #[test]
    fn respects_monitor_offset() {
        let second = RECT {
            left: 1920,
            right: 3840,
            ..HD
        };
        let (_, d) = place(Fit::Contain, (1080, 1080), second);
        assert_eq!((d.left, d.right), (2340, 3420));
    }
}
