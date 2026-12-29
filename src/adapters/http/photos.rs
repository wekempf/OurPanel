use axum::{
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};

pub(super) struct Photo {
    pub id: &'static str,
    pub title: &'static str,
    pub credit: &'static str,
    pub license: &'static str,
    full: &'static [u8],
    preview: &'static [u8],
}

// The Commons page ID is also the stable preference key. See docs/photos.md.
macro_rules! photo {
    ($id:literal, $title:literal, $credit:literal, $license:literal) => {
        Photo {
            id: $id,
            title: $title,
            credit: $credit,
            license: $license,
            full: include_bytes!(concat!("../../../photos/", $id, ".webp")),
            preview: include_bytes!(concat!("../../../photos/", $id, "-small.webp")),
        }
    };
}

pub(super) const STOCK: &[Photo] = &[
    photo!("167711111", "Derwentwater", "Julian Herzog", "CC BY 4.0"),
    photo!(
        "79018080",
        "Towers of Ingushetia",
        "Vyacheslav Argenberg",
        "CC BY 4.0"
    ),
    photo!(
        "102119646",
        "Andaman mangrove",
        "Vyacheslav Argenberg",
        "CC BY 4.0"
    ),
    photo!(
        "71525171",
        "Apple blossoms",
        "George Chernilevsky",
        "Public domain"
    ),
    photo!("131866188", "Aniva Lighthouse", "Pavelappps", "CC BY 4.0"),
    photo!(
        "184786330",
        "Sunset on the Moos",
        "Thomas Heins",
        "CC BY 4.0"
    ),
    photo!("43440391", "Dunes of Ré", "Jebulon", "CC0"),
    photo!(
        "124751480",
        "Gokyo Lake",
        "Vyacheslav Argenberg",
        "CC BY 4.0"
    ),
    photo!("60336752", "Beech and ferns", "W.carter", "CC0"),
    photo!(
        "109534393",
        "De Viron Castle",
        "Trougnouf (Benoit Brummer)",
        "CC BY 4.0"
    ),
    photo!("159299741", "Meadow at sunset", "Flocci Nivis", "CC BY 4.0"),
    photo!("155094123", "Fjallsárlón", "Jakub Hałun", "CC BY 4.0"),
    photo!("36289002", "Fishing boats in Andalusia", "Jebulon", "CC0"),
    photo!(
        "18648310",
        "Winter birches",
        "George Chernilevsky",
        "Public domain"
    ),
    photo!(
        "64188028",
        "Frontignan breakwater",
        "Christian Ferrer",
        "CC BY 4.0"
    ),
    photo!("172501862", "Hollyhock", "George Chernilevsky", "CC BY 4.0"),
    photo!("138088856", "Grand Canyon", "Mgimelfarb", "CC0"),
    photo!(
        "201811187",
        "Wind turbines on the water",
        "Denkrahm",
        "CC BY 4.0"
    ),
    photo!("69136212", "Bilberry and moss", "W.carter", "CC0"),
    photo!("114318341", "Belleville Valley", "DimiTalen", "CC0"),
    photo!(
        "38416506",
        "Frontignan salt ponds",
        "Christian Ferrer",
        "CC BY 4.0"
    ),
    photo!("56567601", "Gullfoss", "Pierre-Selim Huard", "CC BY 4.0"),
    photo!(
        "94716868",
        "High Fens",
        "Trougnouf (Benoit Brummer)",
        "CC BY 4.0"
    ),
    photo!("82991013", "Moon over Brofjorden", "W.carter", "CC0"),
];

pub(super) async fn asset(Path(name): Path<String>) -> Response {
    let Some(stem) = name.strip_suffix(".webp") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let small = stem.strip_suffix("-small");
    let Some(photo) = STOCK.iter().find(|photo| photo.id == small.unwrap_or(stem)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let bytes = if small.is_some() {
        photo.preview
    } else {
        photo.full
    };
    (
        [
            (header::CONTENT_TYPE, "image/webp"),
            (header::CACHE_CONTROL, "private, max-age=86400"),
        ],
        bytes,
    )
        .into_response()
}
