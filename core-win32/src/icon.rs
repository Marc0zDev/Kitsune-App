//! Ícone do Kitsune: uma raposa desenhada em código, em qualquer tamanho.

type Point = (f32, f32);

const ORANGE: [u8; 3] = [255, 122, 26];
const CREAM: [u8; 3] = [255, 241, 224];
const DARK: [u8; 3] = [24, 24, 27];

/// Camadas em ordem de desenho, num quadro de 64x64.
const LAYERS: [(&[Point], [u8; 3]); 8] = [
    (
        &[
            (7.0, 4.0),
            (25.0, 18.0),
            (39.0, 18.0),
            (57.0, 4.0),
            (59.0, 33.0),
            (32.0, 61.0),
            (5.0, 33.0),
        ],
        ORANGE,
    ),
    (&[(12.0, 13.0), (21.0, 21.0), (13.0, 27.0)], DARK),
    (&[(52.0, 13.0), (43.0, 21.0), (51.0, 27.0)], DARK),
    (&[(5.0, 33.0), (25.0, 41.0), (32.0, 61.0)], CREAM),
    (&[(59.0, 33.0), (39.0, 41.0), (32.0, 61.0)], CREAM),
    (&[(15.0, 31.0), (27.0, 36.0), (18.0, 37.0)], DARK),
    (&[(49.0, 31.0), (37.0, 36.0), (46.0, 37.0)], DARK),
    (&[(27.0, 53.0), (37.0, 53.0), (32.0, 61.0)], DARK),
];

pub fn rgba(size: u32) -> Vec<u8> {
    tinted(size, ORANGE)
}

/// RGBA com alfa não pré-multiplicado, `size` x `size`, com a pelagem na cor `fur`.
pub fn tinted(size: u32, fur: [u8; 3]) -> Vec<u8> {
    const SAMPLES: u32 = 4;
    let step = 64.0 / (size * SAMPLES) as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut hits) = ([0u32; 3], 0);
            for i in 0..SAMPLES * SAMPLES {
                let px = ((x * SAMPLES + i % SAMPLES) as f32 + 0.5) * step;
                let py = ((y * SAMPLES + i / SAMPLES) as f32 + 0.5) * step;
                if let Some((_, color)) = LAYERS.iter().rev().find(|(p, _)| contains(p, (px, py))) {
                    let color = if *color == ORANGE { &fur } else { color };
                    hits += 1;
                    for (total, channel) in sum.iter_mut().zip(color) {
                        *total += u32::from(*channel);
                    }
                }
            }
            let color = sum.map(|total| (total / hits.max(1)) as u8);
            out.extend([
                color[0],
                color[1],
                color[2],
                (hits * 255 / (SAMPLES * SAMPLES)) as u8,
            ]);
        }
    }
    out
}

fn contains(polygon: &[Point], (x, y): Point) -> bool {
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for &current in polygon {
        let ((x1, y1), (x2, y2)) = (previous, current);
        if (y1 > y) != (y2 > y) && x < (x2 - x1) * (y - y1) / (y2 - y1) + x1 {
            inside = !inside;
        }
        previous = current;
    }
    inside
}
