//! The images of a terminal as its view draws them: GPUI's decodes of them, which become
//! textures, and the runs of character cells that show them, under the backgrounds, under the
//! text or over it by their z-index. This module is in the shell.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Bounds, Context, Pixels, RenderImage, SvgRenderer, Window, point, px,
    size,
};

use crate::character_cells::CharacterCellSize;
use crate::images::{self, Area, FileFormat, Image, ImageKey, Images, PlacementKey, Shown};

use super::TerminalView;

/// Below this z-index an image goes under the backgrounds of the character cells too, as in
/// Kitty's protocol.
const UNDER_BACKGROUNDS: i32 = i32::MIN / 2;

/// The decodes of a terminal's images, kept until the image leaves the terminal.
#[derive(Default)]
pub(super) struct Decodes {
    /// The version of the images that the keys below were checked against.
    version: Option<u64>,
    decoded: HashMap<ImageKey, Decode>,
}

/// GPUI's decode of one image. An image draws nothing until its decode has finished, as the
/// preview's body is empty until then (`docs/design.md`, Look).
enum Decode {
    /// The decode runs on the background executor.
    Running,
    /// The decode, or `None` for an image that GPUI can't decode, which then draws nothing and
    /// isn't tried again.
    Done(Option<Arc<RenderImage>>),
}

/// A character cell that shows part of an image.
pub(super) struct Part {
    row: usize,
    column: usize,
    placement_key: PlacementKey,
    key: ImageKey,
    placement: images::Placement,
    size: (u32, u32),
    /// The cell's column and row in the placement.
    at: (u32, u32),
}

impl Part {
    pub(super) fn new(row: usize, column: usize, shown: &Shown) -> Part {
        Part {
            row,
            column,
            placement_key: shown.placement_key,
            key: shown.key,
            placement: *shown.placement,
            size: (shown.image.width, shown.image.height),
            at: (shown.column, shown.row),
        }
    }
}

/// What a frame needs of the images besides the parts: the images to decode, and, after a
/// change, the keys of all the images that the terminal holds.
pub(super) struct Wanted {
    missing: Vec<(ImageKey, Image)>,
    held: Option<(u64, Vec<ImageKey>)>,
}

impl Wanted {
    /// What the frame with `parts` needs of `images`.
    pub(super) fn of(images: &Images, parts: &[Part], decodes: &Decodes) -> Wanted {
        let version = images.version();
        let held = (decodes.version != Some(version)).then(|| (version, images.keys().collect()));
        let mut missing: Vec<(ImageKey, Image)> = Vec::new();
        for part in parts {
            if decodes.decoded.contains_key(&part.key)
                || missing.iter().any(|(key, _)| *key == part.key)
            {
                continue;
            }
            if let Some(image) = images.image(part.key) {
                missing.push((part.key, image.clone()));
            }
        }
        Wanted { missing, held }
    }
}

/// One image drawn in a run of character cells.
pub(super) struct Drawn {
    z: i32,
    key: ImageKey,
    shown: Bounds<Pixels>,
    image: Bounds<Pixels>,
    data: Arc<RenderImage>,
}

/// The images of a frame in the order they are painted.
#[derive(Default)]
pub(super) struct Layers {
    pub(super) under_backgrounds: Vec<Drawn>,
    pub(super) under_text: Vec<Drawn>,
    pub(super) over_text: Vec<Drawn>,
}

impl Decodes {
    /// Starts the decodes of the images that `wanted` misses, and drops the decodes and the
    /// textures of the images that the terminal no longer holds.
    pub(super) fn update(
        &mut self,
        wanted: Wanted,
        window: &mut Window,
        cx: &mut Context<TerminalView>,
    ) {
        if let Some((version, held)) = wanted.held {
            let gone: Vec<ImageKey> = self
                .decoded
                .keys()
                .filter(|key| !held.contains(key))
                .copied()
                .collect();
            for key in gone {
                if let Some(Decode::Done(Some(data))) = self.decoded.remove(&key) {
                    cx.drop_image(data, Some(window));
                }
            }
            self.version = Some(version);
        }
        for (key, image) in wanted.missing {
            self.decoded.insert(key, Decode::Running);
            let svg_renderer = cx.svg_renderer();
            let decoding = cx.background_spawn(async move { decode(&image, svg_renderer) });
            cx.spawn(async move |view, cx| {
                let decoded = decoding.await;
                // A terminal that closed has dropped its decodes, and this one with them.
                let _ = view.update(cx, |view, cx| {
                    view.decodes.finish(key, decoded);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Keeps the finished decode of the image `key`. An image that left the terminal while
    /// its decode ran has no entry any longer, and its decode is dropped.
    fn finish(&mut self, key: ImageKey, decoded: Option<Arc<RenderImage>>) {
        if let Some(decode) = self.decoded.get_mut(&key) {
            *decode = Decode::Done(decoded);
        }
    }

    /// Drops the textures of every decode, for a terminal that closes.
    pub(super) fn drop_all(&mut self, cx: &mut App) {
        let done = self.decoded.drain().filter_map(|(_, decode)| match decode {
            Decode::Done(data) => data,
            Decode::Running => None,
        });
        for data in done {
            cx.drop_image(data, None);
        }
    }

    /// The images that `parts` show, with the first cell of the text at `origin`.
    pub(super) fn layers(
        &self,
        parts: &[Part],
        origin: gpui::Point<Pixels>,
        cell: CharacterCellSize,
    ) -> Layers {
        let mut layers = Layers::default();
        let mut start = 0;
        while start < parts.len() {
            let first = &parts[start];
            let length = parts[start..]
                .iter()
                .enumerate()
                .take_while(|(index, part)| {
                    part.row == first.row
                        && part.placement_key == first.placement_key
                        && part.column == first.column + index
                        && part.at == (first.at.0 + *index as u32, first.at.1)
                })
                .count();
            start += length;
            let Some(Decode::Done(Some(data))) = self.decoded.get(&first.key) else {
                continue;
            };
            let cell_origin = (
                f32::from(origin.x) + first.column as f32 * cell.width,
                f32::from(origin.y) + first.row as f32 * cell.height,
            );
            let Some(drawing) = images::drawing(
                &first.placement,
                first.size,
                first.at,
                cell_origin,
                length as u32,
                (cell.width, cell.height),
            ) else {
                continue;
            };
            let drawn = Drawn {
                z: first.placement.z,
                key: first.key,
                shown: bounds(drawing.shown),
                image: bounds(drawing.image),
                data: Arc::clone(data),
            };
            let layer = match drawn.z {
                z if z < UNDER_BACKGROUNDS => &mut layers.under_backgrounds,
                z if z < 0 => &mut layers.under_text,
                _ => &mut layers.over_text,
            };
            layer.push(drawn);
        }
        for layer in [
            &mut layers.under_backgrounds,
            &mut layers.under_text,
            &mut layers.over_text,
        ] {
            // An image with a higher z-index goes over one with a lower, and of two with the
            // same z-index the newer goes over, as Kitty orders them by id.
            layer.sort_by_key(|drawn| (drawn.z, drawn.key));
        }
        layers
    }
}

/// Paints the images of `layer`.
pub(super) fn paint(layer: &mut Vec<Drawn>, window: &mut Window) {
    for drawn in layer.drain(..) {
        // An image that fails to paint is missing from this frame only, as a line of text
        // that fails to paint is.
        let _ = window.paint_image(
            drawn.shown,
            drawn.image,
            gpui::Corners::default(),
            drawn.data,
            0,
            false,
        );
    }
}

fn bounds(area: Area) -> Bounds<Pixels> {
    Bounds::new(
        point(px(area.left), px(area.top)),
        size(px(area.width), px(area.height)),
    )
}

/// GPUI's decode of `image`, or `None` when GPUI can't decode it. It runs on the background
/// executor, because a large image takes long to decode.
fn decode(image: &Image, svg_renderer: SvgRenderer) -> Option<Arc<RenderImage>> {
    let (format, bytes) = image.to_file();
    let format = match format {
        FileFormat::Png => gpui::ImageFormat::Png,
        FileFormat::Jpeg => gpui::ImageFormat::Jpeg,
        FileFormat::Gif => gpui::ImageFormat::Gif,
        FileFormat::Pam => gpui::ImageFormat::Pnm,
    };
    gpui::Image::from_bytes(format, bytes)
        .to_image_data(svg_renderer)
        .ok()
}
