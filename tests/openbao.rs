use fake::Fake;
use ourpanel::adapters::openbao::{TokenError, TokenFile};
use std::{fs, io};

#[tokio::test]
async fn running_readers_pick_up_a_replacement_without_restarting() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("token");
    let next = directory.path().join("replacement");
    let suffix: String = 24_usize.fake();
    let original = format!("first-{suffix}");
    let replacement = format!("second-{suffix}");
    fs::write(&path, &original).unwrap();
    let reader = TokenFile::new(path.clone());
    let other = reader.clone();

    let before = reader.read().await.unwrap();
    fs::write(&next, &replacement).unwrap();
    fs::rename(next, path).unwrap();
    let after = other.read().await.unwrap();

    assert_eq!(
        (
            before.as_bytes() == original.as_bytes(),
            after.as_bytes() == replacement.as_bytes()
        ),
        (true, true)
    );
}

#[tokio::test]
async fn missing_file_cannot_fall_back_to_an_old_token() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("token");
    fs::write(&path, 24_usize.fake::<String>()).unwrap();
    let reader = TokenFile::new(path.clone());
    reader.read().await.unwrap();

    fs::remove_file(path).unwrap();
    let failure = reader.read().await.err();

    assert_eq!(failure, Some(TokenError::Read(io::ErrorKind::NotFound)));
}

#[tokio::test]
async fn a_directory_is_not_a_token_source() {
    let directory = tempfile::tempdir().unwrap();
    let reader = TokenFile::new(directory.path().to_owned());

    let failure = reader.read().await.err();

    assert_eq!(failure, Some(TokenError::NotFile));
}
