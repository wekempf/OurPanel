use super::sessions::{self, Manager};
use super::setup::State;
use crate::{application::sessions::Session, identity::AccountId, session::Requirement};
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Extension},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use png::{BitDepth, ColorType, Decoder, Encoder, Limits};
use std::{io::Cursor, sync::Arc};
use tokio::sync::Semaphore;

const SIZE: usize = 128;
const PIXELS: usize = SIZE * SIZE * 4;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const BUSY: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
static WORKERS: Semaphore = Semaphore::const_new(2);

pub(super) fn routes(manager: Manager) -> Router {
    let router = Router::new()
        .route("/account/picture", get(read).post(save).delete(remove))
        .layer(DefaultBodyLimit::max(64 * 1024));
    sessions::protect(router, manager, Requirement::Account)
}
fn owner(session: &Session, headers: &HeaderMap) -> Result<AccountId, StatusCode> {
    let id = session.account().ok_or(StatusCode::UNAUTHORIZED)?;
    if headers
        .get("x-picture-owner")
        .is_some_and(|value| value.as_bytes() == id.url_segment().as_bytes())
    {
        Ok(id)
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
async fn read(
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let id = owner(&session, &headers)?;
    let revision = headers
        .get("x-picture-revision")
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.len() == 36)
        .ok_or(StatusCode::BAD_REQUEST)?;
    let bytes = state
        .installation
        .database
        .picture(id, revision.to_owned())
        .await
        .map_err(|_| BUSY)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        bytes,
    )
        .into_response())
}
async fn save(
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, StatusCode> {
    let id = owner(&session, &headers)?;
    if !headers
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v == "image/png")
    {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let permit = WORKERS.try_acquire().map_err(|_| BUSY)?;
    let png = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        normalize(&body)
    })
    .await
    .map_err(|_| BUSY)?
    .ok_or(INVALID)?;
    state
        .installation
        .database
        .set_picture(id, Some(png))
        .await
        .map_err(|_| BUSY)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn remove(
    Extension(state): Extension<Arc<State>>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    let id = owner(&session, &headers)?;
    state
        .installation
        .database
        .set_picture(id, None)
        .await
        .map_err(|_| BUSY)?;
    Ok(StatusCode::NO_CONTENT)
}

fn normalize(input: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = Decoder::new(Cursor::new(input));
    decoder.set_limits(Limits { bytes: 512 * 1024 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let info = decoder.read_header_info().ok()?;
    if info.size() != (128, 128)
        || info.bit_depth != BitDepth::Eight
        || info.color_type != ColorType::Rgba
        || info.interlaced
    {
        return None;
    }
    let mut reader = decoder.read_info().ok()?;
    if reader.info().animation_control.is_some() || reader.output_buffer_size() != Some(PIXELS) {
        return None;
    }
    let mut pixels = vec![0; PIXELS];
    reader.next_frame(&mut pixels).ok()?;
    reader.finish().ok()?;
    // Cap coverage rather than multiplying alpha: an already antialiased
    // browser crop must not acquire a second translucent rim.
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let x = (i % SIZE) as f64 - 63.5;
        let y = (i / SIZE) as f64 - 63.5;
        let coverage = ((64.5 - x.hypot(y)).clamp(0., 1.) * 255.).round() as u8;
        pixel[3] = pixel[3].min(coverage);
        if pixel[3] == 0 {
            pixel.fill(0);
        }
    }
    let mut result = Vec::new();
    let mut encoder = Encoder::new(&mut result, 128, 128);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fake::Fake;

    #[test]
    fn normalization_clears_corners_and_hidden_colors_without_darkening_a_soft_edge() {
        let mut rgba = vec![255; PIXELS];
        let center = 4 * (64 * SIZE + 64);
        rgba[center + 3] = 0;
        let edge = 4 * 64;
        rgba[edge + 3] = 90;
        let mut input = Vec::new();
        let mut encoder = Encoder::new(&mut input, 128, 128);
        encoder.set_color(ColorType::Rgba);
        encoder
            .add_text_chunk("Title".into(), 12_usize.fake())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&rgba).unwrap();
        writer.finish().unwrap();

        let normalized = normalize(&input).unwrap();
        let mut reader = Decoder::new(Cursor::new(normalized)).read_info().unwrap();
        reader.next_frame(&mut rgba).unwrap();

        assert_eq!(
            (
                &rgba[..4],
                &rgba[center..center + 4],
                rgba[edge + 3],
                reader.info().uncompressed_latin1_text.len()
            ),
            (&[0_u8; 4][..], &[0_u8; 4][..], 90, 0)
        );
    }

    #[test]
    fn a_non_square_png_is_rejected_before_normalization() {
        let mut input = Vec::new();
        let mut encoder = Encoder::new(&mut input, 128, 129);
        encoder.set_color(ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&vec![0; 128 * 129 * 4]).unwrap();
        writer.finish().unwrap();

        let result = normalize(&input);

        assert!(result.is_none());
    }
}
