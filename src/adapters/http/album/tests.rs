use super::*;
use fake::{Fake, Faker};
use image::{Rgb, RgbImage};

#[test]
fn reencoding_discards_the_original_jpeg_comment_in_both_sizes() {
    let pixels = RgbImage::from_pixel(2, 2, Rgb(Faker.fake()));
    let mut input = Vec::new();
    JpegEncoder::new(&mut input).encode_image(&pixels).unwrap();
    let comment = b"synthetic metadata";
    let length = (comment.len() as u16 + 2).to_be_bytes();
    input.splice(2..2, [&[0xff, 0xfe][..], &length, comment].concat());

    let (full, preview) = normalize(&input).unwrap();

    for bytes in [full, preview] {
        assert!(!bytes.windows(comment.len()).any(|w| w == comment));
    }
}

#[test]
fn reject_jpegs_exceeding_the_long_edge_limit() {
    let pixels = RgbImage::from_pixel(1921, 1, Rgb(Faker.fake()));
    let mut input = Vec::new();
    JpegEncoder::new(&mut input).encode_image(&pixels).unwrap();

    let photo = normalize(&input);

    assert!(photo.is_none());
}

#[test]
fn reject_truncated_images() {
    let input = [0xff, 0xd8, 0xff, 0xe0];

    let photo = normalize(&input);

    assert!(photo.is_none());
}
