//! Pen on paper. The view describes the page as a list of `Item`s; `draw` spawns
//! the new ones and erases those that are gone, and `flow` animates the pen.

use crate::game::Rng;
use bevy::{
    prelude::*,
    render::{mesh::PrimitiveTopology, render_asset::RenderAssetUsages, view::NoFrustumCulling},
    sprite::{Anchor, MaterialMesh2dBundle, Mesh2dHandle},
    utils::HashMap,
};
use std::{
    f32::consts::TAU,
    hash::{DefaultHasher, Hash, Hasher},
};

pub type Stroke = Vec<Vec2>;

pub enum Shape {
    /// Pen strokes of a given width. A stroke with a single point is a dot.
    Ink(Vec<Stroke>, f32),
    /// Text starting at a point, vertically centered on it, with its font size.
    Text(String, Vec2, f32),
}

pub struct Item {
    pub shape: Shape,
    pub color: Color,
    pub z: f32,
    /// Seconds before the pen starts and seconds it takes.
    pub delay: f32,
    pub seconds: f32,
}

impl Item {
    /// Same look, same key: that's how `draw` knows what is already there.
    fn key(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let mut numbers = vec![self.z];
        numbers.extend(self.color.as_rgba_f32());
        match &self.shape {
            Shape::Ink(strokes, width) => {
                numbers.push(*width);
                numbers.extend(strokes.iter().flatten().flat_map(|p| p.to_array()));
            }
            Shape::Text(text, at, size) => {
                numbers.extend([at.x, at.y, *size]);
                text.hash(&mut hasher);
            }
        }
        for number in numbers {
            number.to_bits().hash(&mut hasher);
        }
        hasher.finish()
    }
}

/// Ink still being drawn.
#[derive(Component)]
pub struct Wet {
    strokes: Vec<Stroke>,
    width: f32,
    delay: f32,
    seconds: f32,
    elapsed: f32,
}

pub fn draw(
    mut commands: Commands,
    page: Res<crate::view::Page>,
    mut drawn: Local<HashMap<u64, Entity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let mut before = std::mem::take(&mut *drawn);
    for item in &page.items {
        let key = item.key();
        if drawn.contains_key(&key) {
            continue;
        }
        let entity = before
            .remove(&key)
            .unwrap_or_else(|| spawn(item, &mut commands, &mut meshes, &mut materials));
        drawn.insert(key, entity);
    }
    for entity in before.into_values() {
        commands.entity(entity).despawn();
    }
}

pub fn spawn(
    item: &Item,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
) -> Entity {
    match &item.shape {
        Shape::Ink(strokes, width) => {
            let animated = item.delay + item.seconds > 0.0;
            let mut entity = commands.spawn((
                MaterialMesh2dBundle {
                    mesh: Mesh2dHandle(meshes.add(mesh(strokes, *width))),
                    material: materials.add(item.color),
                    transform: Transform::from_xyz(0.0, 0.0, item.z),
                    visibility: if animated {
                        Visibility::Hidden
                    } else {
                        Visibility::Visible
                    },
                    ..default()
                },
                NoFrustumCulling,
            ));
            if animated {
                entity.insert(Wet {
                    strokes: strokes.clone(),
                    width: *width,
                    delay: item.delay,
                    seconds: item.seconds.max(0.01),
                    elapsed: 0.0,
                });
            }
            entity.id()
        }
        Shape::Text(text, at, size) => {
            // Rasterized at twice the size so it stays sharp in big windows.
            let style = TextStyle {
                font_size: size * 2.0,
                color: item.color,
                ..default()
            };
            commands
                .spawn(Text2dBundle {
                    text: Text::from_section(text, style),
                    text_anchor: Anchor::CenterLeft,
                    transform: Transform::from_translation(at.extend(item.z))
                        .with_scale(Vec3::splat(0.5)),
                    ..default()
                })
                .id()
        }
    }
}

pub fn flow(
    mut commands: Commands,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut wet: Query<(Entity, &mut Wet, &Mesh2dHandle, &mut Visibility)>,
) {
    for (entity, mut ink, handle, mut visibility) in &mut wet {
        ink.elapsed += time.delta_seconds();
        let done = (ink.elapsed - ink.delay) / ink.seconds;
        if done <= 0.0 {
            continue;
        }
        *visibility = Visibility::Visible;
        meshes.insert(&handle.0, mesh(&upto(&ink.strokes, done), ink.width));
        if done >= 1.0 {
            commands.entity(entity).remove::<Wet>();
        }
    }
}

/// The first part of some strokes, as a fraction of their total length.
fn upto(strokes: &[Stroke], fraction: f32) -> Vec<Stroke> {
    let length = |s: &Stroke| s.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
    let mut left = strokes.iter().map(length).sum::<f32>() * fraction.min(1.0);
    let mut inked = vec![];
    for stroke in strokes {
        let mut part = vec![stroke[0]];
        for pair in stroke.windows(2) {
            let step = pair[0].distance(pair[1]);
            if step > left {
                part.push(pair[0].lerp(pair[1], left / step));
                inked.push(part);
                return inked;
            }
            left -= step;
            part.push(pair[1]);
        }
        inked.push(part);
    }
    inked
}

/// A quad per segment and a disc per point, which gives round joins and tips.
fn mesh(strokes: &[Stroke], width: f32) -> Mesh {
    const SIDES: usize = 12;
    let radius = width / 2.0;
    let mut corners: Vec<Vec2> = vec![];
    for stroke in strokes {
        for pair in stroke.windows(2) {
            let side = (pair[1] - pair[0]).normalize_or_zero().perp() * radius;
            let [a, b, c, d] = [
                pair[0] - side,
                pair[1] - side,
                pair[1] + side,
                pair[0] + side,
            ];
            corners.extend([a, b, c, a, c, d]);
        }
        for &point in stroke {
            let rim = |i| point + Vec2::from_angle(i as f32 * TAU / SIDES as f32) * radius;
            corners.extend((0..SIDES).flat_map(|i| [point, rim(i), rim(i + 1)]));
        }
    }
    let positions: Vec<_> = corners.iter().map(|p| [p.x, p.y, 0.0]).collect();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
}

/// A path as an unsteady hand would draw it. Same seed, same hand.
pub fn pen(path: &[Vec2], seed: u64) -> Stroke {
    let mut rng = Rng(seed);
    let mut stroke = vec![path[0]];
    for pair in path.windows(2) {
        let length = pair[0].distance(pair[1]);
        let side = (pair[1] - pair[0]).normalize_or_zero().perp();
        let steps = (length / 10.0).ceil().max(2.0) as usize;
        let bow = rng.wobble() * length.sqrt() * 0.13;
        let ripple = rng.wobble() * length.sqrt() * 0.08;
        stroke.extend((1..=steps).map(|i| {
            let t = i as f32 / steps as f32;
            let off = bow * (t * TAU / 2.0).sin() + ripple * (t * TAU * 1.5).sin();
            pair[0].lerp(pair[1], t) + side * off
        }));
    }
    stroke
}

/// A quick circle around something, with its ends not quite meeting.
pub fn circled(area: Rect, seed: u64) -> Stroke {
    let mut rng = Rng(seed);
    let start = 1.9 + rng.wobble() * 0.3;
    let grow = 0.07 + rng.wobble() * 0.02;
    let at = |i: usize| {
        let t = i as f32 / 40.0;
        let angle = start + t * TAU * 1.06;
        area.center() + Vec2::from_angle(angle) * area.half_size() * (1.0 - grow * (0.5 - t))
    };
    (0..=40).map(at).collect()
}

/// Shading that fills an area without lifting the pen, leaning either way.
pub fn scribble(area: Rect, gap: f32, rising: bool, seed: u64) -> Stroke {
    let mut rng = Rng(seed);
    let size = area.size();
    let turns = ((size.x + size.y) / gap) as usize;
    let mut stroke = vec![];
    for i in 0..turns {
        let d = (i as f32 + 0.5) / turns as f32 * (size.x + size.y);
        let up = Vec2::new((d - size.y).max(0.0), d.min(size.y));
        let down = Vec2::new(d.min(size.x), (d - size.x).max(0.0));
        let legs = if i % 2 == 0 { [up, down] } else { [down, up] };
        for leg in legs {
            let mut point = leg + Vec2::new(rng.wobble(), rng.wobble()) * gap * 0.22;
            if rising {
                point.x = size.x - point.x;
            }
            stroke.push(area.min + point);
        }
    }
    stroke
}

/// Letters made the way the game is played: joining dots on a 3 by 5 grid.
/// Each pair of digits is a dot (column, row from the bottom).
fn glyph(letter: char) -> &'static str {
    match letter {
        'A' => "00 03 14 23 20|02 22",
        'B' => "00 04 14 23 12 02|12 21 10 00",
        'C' => "24 04 00 20",
        'D' => "00 04 14 23 21 10 00",
        'E' => "24 04 00 20|02 12",
        'I' => "04 24|14 10|00 20",
        'L' => "04 00 20",
        'M' => "00 04 12 24 20",
        'N' => "00 04 20 24",
        'O' => "00 04 24 20 00",
        'R' => "00 04 24 22 02 20",
        'S' | '5' => "24 04 02 22 20 00",
        'T' => "04 24|14 10",
        'U' => "04 00 20 24",
        'V' => "04 10 24",
        'W' => "04 00 12 20 24",
        'X' => "04 20|00 24",
        'Y' => "04 12 24|12 10",
        '&' => "20 03 14 23 01 10 22",
        '0' => "01 04 14 23 20 10 01",
        '1' => "03 14 10|00 20",
        '2' => "04 24 22 02 00 20",
        '3' => "04 24 20 00|02 22",
        '4' => "04 02 22|24 20",
        '6' => "24 04 00 20 22 02",
        '7' => "04 24 10",
        '8' => "00 04 24 20 00|02 22",
        '9' => "22 02 04 24 20 00",
        _ => "",
    }
}

/// Paths for a line of lettering whose bottom left corner is `at`, where `unit`
/// is the distance between dots.
pub fn letters(text: &str, at: Vec2, unit: f32) -> Vec<Stroke> {
    let mut paths = vec![];
    for (i, letter) in text.chars().enumerate() {
        let corner = at + Vec2::new(i as f32 * 3.0 * unit, 0.0);
        let dot = |pair: &str| {
            let digit = |i: usize| (pair.as_bytes()[i] - b'0') as f32;
            corner + Vec2::new(digit(0), digit(1)) * unit
        };
        debug_assert!(letter == ' ' || !glyph(letter).is_empty(), "no {letter}");
        let strokes = glyph(letter).split('|').filter(|s| !s.is_empty());
        paths.extend(strokes.map(|s| s.split(' ').map(dot).collect()));
    }
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pen_ends_where_the_path_does() {
        let path = [Vec2::ZERO, Vec2::new(100.0, 0.0), Vec2::new(100.0, 80.0)];
        let stroke = pen(&path, 3);
        assert!(stroke[stroke.len() - 1].distance(path[2]) < 0.01);
        let half = upto(std::slice::from_ref(&stroke), 0.5);
        assert!(half[0].len() < stroke.len());
        assert_eq!(upto(&[stroke.clone(), path.to_vec()], 1.0)[0], stroke);
    }

    #[test]
    fn scribbles_stay_inside_the_box() {
        let area = Rect::new(0.0, 0.0, 100.0, 60.0);
        for rising in [true, false] {
            for point in scribble(area, 10.0, rising, 1) {
                assert!(area.inset(3.0).contains(point), "{point}");
            }
        }
    }
}
