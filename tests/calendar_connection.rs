use axum::{
    Json, Router,
    extract::Path,
    http::{HeaderMap, Method, StatusCode},
    routing::any,
};
use axum_server::tls_rustls::RustlsConfig;
use fake::Fake;
use ourpanel::{
    adapters::{
        bootstrap,
        openbao::Store,
        outbound::{Connection, Policy},
        sqlite::SCHEMA,
    },
    application::connection::{Connections, Secret, Selection, cleanup, stage},
    telemetry::Telemetry,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    net::TcpListener,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[tokio::test]
async fn stale_replacement_cannot_disconnect_or_reactivate_a_retired_reference() {
    let dir = tempfile::tempdir().unwrap();
    let db = SCHEMA.create(&dir.path().join("state.db")).await.unwrap();
    let secret = Uuid::new_v4();
    db.reserve(secret).await.unwrap();
    let selection = || Selection {
        secret,
        reference: 24_usize.fake(),
        name: 12_usize.fake(),
    };
    assert!(db.replace(0, Some(selection())).await.unwrap());

    let stale = db.replace(0, None).await.unwrap();
    let disconnect = db.replace(1, None).await.unwrap();
    let replay = db.replace(2, Some(selection())).await.unwrap();
    let pending = db.retired().await.unwrap();

    assert_eq!(
        (stale, disconnect, replay, pending),
        (false, true, false, vec![secret])
    );
}

#[tokio::test]
async fn failed_external_write_preserves_active_credentials_and_cleanup_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("state.db");
    let db = SCHEMA.create(&database).await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let tls = rcgen::generate_simple_self_signed(vec!["127.0.0.1".into()]).unwrap();
    fs::write(dir.path().join("root.pem"), tls.cert.pem()).unwrap();
    let config = RustlsConfig::from_der(
        vec![tls.cert.der().to_vec()],
        tls.signing_key.serialize_der(),
    )
    .await
    .unwrap();
    let settings = bootstrap::parse(
        &format!(
            r#"
        [lan]
        listen='127.0.0.1:0'
        transport='http'
        [openbao]
        address='https://{}'
        mount='kv'
        prefix='test/calendar'
        token_file='service'
        trusted_ca='root.pem'
    "#,
            listener.local_addr().unwrap()
        ),
        dir.path(),
    )
    .unwrap();
    let connection = Connection::new(Policy::default(), Telemetry::default()).unwrap();
    let store = Store::new(&settings.openbao.unwrap(), connection)
        .await
        .unwrap();
    let token: String = 32_usize.fake();
    let token_file = dir.path().join("service");
    fs::write(&token_file, &token).unwrap();
    let records = Arc::new(Mutex::new(HashMap::<String, Value>::new()));
    let shared = records.clone();
    let authorized = token.clone();
    let app = Router::new().route(
        "/v1/kv/{operation}/test/calendar/{id}",
        any(
            move |method: Method,
                  Path((op, id)): Path<(String, String)>,
                  headers: HeaderMap,
                  body: String| async move {
                if !headers
                    .get("x-vault-token")
                    .is_some_and(|v| v.as_bytes() == token.as_bytes())
                {
                    return (StatusCode::FORBIDDEN, Json(Value::Null));
                }
                let mut records = shared.lock().unwrap();
                match (method, op.as_str()) {
                    (Method::POST, "data") => {
                        let request: Value = serde_json::from_str(&body).unwrap();
                        assert_eq!(request["options"]["cas"], 0);
                        assert!(records.insert(id, request["data"].clone()).is_none());
                        (StatusCode::OK, Json(json!({"data":{"version":1}})))
                    }
                    (Method::GET, "data") => (
                        StatusCode::OK,
                        Json(json!({"data":{"data":records.get(&id)}})),
                    ),
                    (Method::DELETE, "metadata") => {
                        records.remove(&id);
                        (StatusCode::NO_CONTENT, Json(Value::Null))
                    }
                    _ => (StatusCode::BAD_REQUEST, Json(Value::Null)),
                }
            },
        ),
    );
    let server = axum_server::from_tcp_rustls(listener, config)
        .unwrap()
        .serve(app.into_make_service());
    let secret = Secret {
        account: 12_usize.fake(),
        password: 24_usize.fake(),
    };
    let trial = async {
        let selection = stage(&db, &store, &secret, 32_usize.fake(), 12_usize.fake())
            .await
            .unwrap();
        let original = selection.secret;
        assert!(db.replace(0, Some(selection)).await.unwrap());
        fs::write(&token_file, "denied").unwrap();

        let rejected = stage(&db, &store, &secret, 32_usize.fake(), 12_usize.fake())
            .await
            .is_err();
        let active = db.snapshot().await.unwrap().selection.unwrap().secret;
        assert!(db.replace(1, None).await.unwrap());
        let deferred = cleanup(&db, &store).await.is_err();
        let reopened = SCHEMA.open(&database, None).await.unwrap();
        let queued = reopened.retired().await.unwrap();

        fs::write(&token_file, authorized).unwrap();
        cleanup(&reopened, &store).await.unwrap();
        let removed = records.lock().unwrap().is_empty();
        let remaining = reopened.retired().await.unwrap();

        assert_eq!(
            (rejected, active, deferred, queued, removed, remaining),
            (true, original, true, vec![original], true, vec![])
        );
    };
    tokio::select! { result=server=>panic!("fake server stopped: {result:?}"), ()=trial=>() }
}
