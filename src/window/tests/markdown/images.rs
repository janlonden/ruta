//! Images in Rendered Markdown.

use gpui::{FontWeight, TestAppContext};

use super::*;

#[gpui::test]
fn a_readme_with_remote_and_missing_images_shows_their_alt_text_and_makes_no_request(
    cx: &mut TestAppContext,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui::http_client::{AsyncBody, FakeHttpClient, Response};

    let requests = Arc::new(AtomicUsize::new(0));
    cx.update(|cx| {
        let requests = requests.clone();
        cx.set_http_client(FakeHttpClient::create(move |_| {
            requests.fetch_add(1, Ordering::SeqCst);
            async { Ok(Response::builder().status(404).body(AsyncBody::default())?) }
        }));
    });
    let repo = testing::repo(
        "markdown-remote-image",
        &[(
            "README.md",
            "![Build status](https://example.com/badge.png)\n\n\
             Logo: ![the logo](img/missing.png) here.\n\n\
             ![Coverage][coverage]\n\n\
             [coverage]: https://example.com/coverage.png\n",
        )],
    );
    let (window, mut cx) = open(&repo, cx);
    open_rendered(&window, &["README.md"], &mut cx);
    cx.run_until_parked();
    assert_eq!(
        rendered_text(&window, &mut cx).as_deref(),
        Some("Build status\nLogo: the logo here.\nCoverage\n")
    );
    assert_eq!(requests.load(Ordering::SeqCst), 0);
}

/// A PNG file of one color, `width` by `height` pixels.
fn png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(width, height, image::Rgb(color))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

#[test]
fn a_local_image_shows_at_its_size_a_wide_one_fits_the_line_and_others_show_alt_text() {
    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
    const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };
    let text = "![small](small.png)\n\n\
                ![wide](wide.png)\n\n\
                ![Build status](https://example.com/badge.png)\n\n\
                ![Missing logo](gone.png)\n";
    let small = png(120, 60, [RED.r, RED.g, RED.b]);
    let wide = png(1600, 400, [BLUE.r, BLUE.g, BLUE.b]);
    let (mut cx, window, _) = rendered_shot_with(
        "shot-markdown-images",
        text,
        &[("small.png", &small), ("wide.png", &wide)],
        1800.,
    );
    let mut image = RgbaImage::new(1, 1);
    testing::wait_for("the images load", || {
        repaint(&mut cx, window);
        image = screenshot(&mut cx, window);
        area_has(&image, 263.0..1800.0, 90.0..600.0, is(RED))
            && area_has(&image, 263.0..1800.0, 90.0..600.0, is(BLUE))
    });
    dump(&image, "shot-markdown-images");
    let cell = cx
        .update_window(window.into(), |_, window, cx| {
            crate::look::text_width("0", FontWeight::NORMAL, window, cx)
        })
        .unwrap();
    let logical = |range: Range<u32>| (range.end - range.start) as f32 / SCALE;
    // An edge of an image can fall between device pixels, and blends there.
    let (xs, ys) = extent(&image, RED);
    let (width, height) = (logical(xs), logical(ys));
    assert!(
        (width - 120.).abs() <= 1. && (height - 60.).abs() <= 1.,
        "{width} {height}"
    );
    let (xs, ys) = extent(&image, BLUE);
    let line = 100. * cell;
    let (width, height) = (logical(xs), logical(ys.clone()));
    // GPUI snaps the image's edges to device pixels and draws the image at its aspect ratio
    // inside them, so a device pixel of height moves the width by the aspect ratio in device
    // pixels. An image four times as wide as high keeps that error within 2 px.
    let aspect = 1600. / 400.;
    assert!((width - line).abs() <= aspect / SCALE, "{width} {line}");
    assert!((height - line / aspect).abs() <= 1., "{height}");
    // The alt text of the remote and the missing image shows below the wide image.
    let below = ys.end as f32 / SCALE..590.;
    let (_, text_ys) = extent_where(&image, 263.0..1800.0, below, dark);
    let line_height = cx.update(|cx| crate::look::font_size(cx) * crate::look::LINE_HEIGHT);
    assert!(logical(text_ys) > line_height, "two lines of alt text");
    let shown = window
        .read_with(&cx, |this, cx| {
            this.preview().unwrap().read(cx).rendered_text(cx).unwrap()
        })
        .unwrap();
    assert!(shown.contains("Build status\nMissing logo\n"), "{shown}");
}
