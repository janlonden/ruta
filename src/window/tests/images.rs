//! Screenshot tests of the images that programs draw with Kitty's graphics protocol, sixel and
//! iTerm2's inline files.

use super::*;
use crate::locking::lock;

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };

/// A command of Kitty's graphics protocol that transmits and displays `png` at the cursor.
fn display(controls: &str, png: &[u8]) -> String {
    format!(
        "\x1b_Ga=T,f=100,q=2,{controls};{}\x1b\\",
        crate::images::base64_of(png)
    )
}

/// How many character cells of the focused terminal's screen show an image.
fn cells_with_images(this: &RutaWindow, cx: &App) -> usize {
    let id = this.arrangement().focused().unwrap();
    let pty = this.terminal(id).unwrap().read(cx).pty();
    let term = pty.term().lock();
    let images = lock(pty.images());
    term.renderable_content()
        .display_iter
        .filter(|indexed| images.shown(indexed.cell).is_some())
        .count()
}

#[test]
fn an_image_at_four_by_two_character_cells_covers_the_text_under_it_at_a_positive_z_index() {
    let folder = testing::folder("shot-image");
    let (mut cx, window) = screenshot_window(&folder);
    let (pty_size, foreground) = window
        .read_with(&cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            (
                this.terminal(id).unwrap().read(cx).pty().size(),
                look::theme(cx).foreground,
            )
        })
        .unwrap();
    // An image of exactly 4 by 2 character cells, so that it fills them.
    let (width, height) = (
        4 * u32::from(pty_size.cell_width),
        2 * u32::from(pty_size.cell_height),
    );
    // Text, and an image over it at the cursor on its first character, then the same with the
    // image under the text. The cursor stays hidden and goes below both.
    let output = [
        "\x1b[?25l\x1b[2J\x1b[3;3HXXXX\x1b[4;3HXXXX\x1b[3;3H",
        &display("c=4,r=2,z=1,C=1", &testing::png(width, height, RED)),
        "\x1b[3;13HYYYY\x1b[4;13HYYYY\x1b[3;13H",
        &display("c=4,r=2,z=-1,C=1", &testing::png(width, height, BLUE)),
        "\x1b[6;1H",
    ]
    .concat();
    std::fs::write(folder.join("image.out"), output).unwrap();
    window
        .read_with(&cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            let pty = this.terminal(id).unwrap().read(cx).pty();
            pty.write(b"clear; cat image.out\r".to_vec());
        })
        .unwrap();
    wait_until("cat shows both images", &mut cx, window, |this, cx| {
        cells_with_images(this, cx) == 16
    });
    let image = screenshot(&mut cx, window);
    dump(&image, "image");

    let (xs, ys) = extent(&image, RED);
    let cell_width = character_cell_width(&mut cx, window);
    // GPUI snaps an image's edges to device pixels, and a column of 7.4 logical pixels starts
    // inside a device pixel, which the edge of the image only partly covers.
    assert!(
        (ys.len() as f32 - 2. * 18. * SCALE).abs() <= 1.,
        "the red image spans rows {ys:?}"
    );
    assert!(
        (xs.len() as f32 - 4. * cell_width * SCALE).abs() <= 3.,
        "the red image spans columns {xs:?}, not 4 of {cell_width}"
    );
    let all_red = ys.clone().all(|y| {
        xs.clone()
            .all(|x| image.get_pixel(x, y).0[..3] == [255, 0, 0])
    });
    assert!(all_red, "the text under the red image shows through");

    let (xs, ys) = extent(&image, BLUE);
    let foreground = rgb(look::hsla(foreground));
    let text = ys
        .clone()
        .flat_map(|y| xs.clone().map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let [r, g, b, _] = image.get_pixel(x, y).0;
            near_rgb(Rgb { r, g, b }, foreground)
        })
        .count();
    assert!(text > 0, "the text over the blue image doesn't show");
}

#[test]
fn an_image_draws_once_its_decode_in_the_background_has_finished() {
    let folder = testing::folder("shot-image-decode");
    let (mut cx, window) = screenshot_window(&folder);
    let red_pixels = |image: &RgbaImage| {
        image
            .pixels()
            .filter(|pixel| pixel.0[..3] == [255, 0, 0])
            .count()
    };
    // The image goes straight into the terminal, so that no frame is drawn between its
    // arrival and the frame below.
    window
        .read_with(&cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            let pty = this.terminal(id).unwrap().read(cx).pty();
            let output = display("C=1", &testing::png(32, 32, RED));
            let mut term = pty.term().lock();
            lock(pty.images()).advance(
                &mut Processor::<StdSyncHandler>::new(),
                &mut term,
                format!("\x1b[?25l\x1b[2J\x1b[3;3H{output}").as_bytes(),
                crate::images::Forwarding::Off,
            );
        })
        .unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })
    .unwrap();
    let before = screenshot(&mut cx, window);
    assert_eq!(red_pixels(&before), 0, "the frame waited for the decode");

    repaint(&mut cx, window);
    let after = screenshot(&mut cx, window);
    assert!(red_pixels(&after) > 0, "the decoded image doesn't show");
}

/// Whether two colors are within a step of rounding of each other.
fn near_rgb(one: Rgb, other: Rgb) -> bool {
    one.r.abs_diff(other.r) <= 2 && one.g.abs_diff(other.g) <= 2 && one.b.abs_diff(other.b) <= 2
}

/// The width of a character cell of the focused terminal in logical pixels.
fn character_cell_width(cx: &mut HeadlessAppContext, window: WindowHandle<RutaWindow>) -> f32 {
    window
        .read_with(cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            this.terminal(id).unwrap().read(cx).character_cell_width()
        })
        .unwrap()
}

#[test]
fn raw_pixels_with_zlib_compression_show_as_an_image() {
    let folder = testing::folder("shot-image-raw");
    let (mut cx, window) = screenshot_window(&folder);
    let green = [0u8, 255, 0, 255];
    let pixels: Vec<u8> = green.repeat(16 * 16);
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&pixels, 6);
    let output = format!(
        "\x1b[?25l\x1b[2J\x1b[3;3H\x1b_Ga=T,f=32,s=16,v=16,o=z,q=2;{}\x1b\\\x1b[6;1H",
        crate::images::base64_of(&compressed)
    );
    std::fs::write(folder.join("image.out"), output).unwrap();
    window
        .read_with(&cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            let pty = this.terminal(id).unwrap().read(cx).pty();
            pty.write(b"clear; cat image.out\r".to_vec());
        })
        .unwrap();
    wait_until("cat shows the image", &mut cx, window, |this, cx| {
        cells_with_images(this, cx) > 0
    });
    let image = screenshot(&mut cx, window);
    let (xs, ys) = extent(&image, Rgb { r: 0, g: 255, b: 0 });
    // The image has 16 pixels a side, which the terminal draws as about 16 logical pixels:
    // the PTY gives programs the size of a character cell in whole pixels.
    assert!((ys.len() as f32 - 16. * SCALE).abs() <= 1., "rows {ys:?}");
    assert!(
        (xs.len() as f32 - 16. * SCALE).abs() <= 3.,
        "columns {xs:?}"
    );
}

#[test]
fn a_sixel_image_shows_at_its_size_in_pixels() {
    let folder = testing::folder("shot-image-sixel");
    let (mut cx, window) = screenshot_window(&folder);
    // 16 pixels wide and 12 high, in two bands of green.
    let output =
        "\x1b[?25l\x1b[2J\x1b[3;3H\x1bP0;1q\"1;1;16;12#1;2;0;100;0#1!16~-!16~\x1b\\\x1b[6;1H";
    std::fs::write(folder.join("image.out"), output).unwrap();
    window
        .read_with(&cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            let pty = this.terminal(id).unwrap().read(cx).pty();
            pty.write(b"clear; cat image.out\r".to_vec());
        })
        .unwrap();
    wait_until("cat shows the image", &mut cx, window, |this, cx| {
        cells_with_images(this, cx) > 0
    });
    let image = screenshot(&mut cx, window);
    let (xs, ys) = extent(&image, Rgb { r: 0, g: 255, b: 0 });
    assert!((ys.len() as f32 - 12. * SCALE).abs() <= 1., "rows {ys:?}");
    assert!(
        (xs.len() as f32 - 16. * SCALE).abs() <= 3.,
        "columns {xs:?}"
    );
}

/// An inline file of iTerm2 with the arguments `arguments` and the contents `file`.
fn inline_file(arguments: &str, file: &[u8]) -> String {
    format!(
        "\x1b]1337;File={arguments}:{}\x07",
        crate::images::base64_of(file)
    )
}

#[test]
fn inline_files_of_iterm2_show_a_gif_and_a_jpeg_at_their_own_size() {
    let folder = testing::folder("shot-image-inline");
    let (mut cx, window) = screenshot_window(&folder);
    let file = |color: [u8; 3], format: image::ImageFormat| {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(24, 24, image::Rgb(color))
            .write_to(&mut bytes, format)
            .unwrap();
        bytes.into_inner()
    };
    let output = [
        "\x1b[?25l\x1b[2J\x1b[3;3H",
        &inline_file("inline=1", &file([255, 0, 0], image::ImageFormat::Gif)),
        "\x1b[3;13H",
        &inline_file("inline=1", &file([0, 0, 255], image::ImageFormat::Jpeg)),
        "\x1b[8;1H",
    ]
    .concat();
    std::fs::write(folder.join("image.out"), output).unwrap();
    window
        .read_with(&cx, |this, cx| {
            let id = this.arrangement().focused().unwrap();
            let pty = this.terminal(id).unwrap().read(cx).pty();
            pty.write(b"clear; cat image.out\r".to_vec());
        })
        .unwrap();
    wait_until("cat shows both images", &mut cx, window, |this, cx| {
        cells_with_images(this, cx) > 0
    });
    let image = screenshot(&mut cx, window);
    dump(&image, "image-inline");

    let width = image.width() as f32 / SCALE;
    let height = image.height() as f32 / SCALE;
    // JPEG's compression moves a color a few steps.
    for (name, color) in [("gif", [255, 0, 0]), ("jpeg", [0, 0, 255])] {
        let (xs, ys) = extent_where(&image, 0.0..width, 0.0..height, |pixel| {
            [pixel.r, pixel.g, pixel.b]
                .iter()
                .zip(color)
                .all(|(&got, wanted)| got.abs_diff(wanted) <= 16)
        });
        assert!(
            (ys.len() as f32 - 24. * SCALE).abs() <= 1.,
            "the {name} spans rows {ys:?}"
        );
        assert!(
            (xs.len() as f32 - 24. * SCALE).abs() <= 3.,
            "the {name} spans columns {xs:?}"
        );
    }
}
