//! Test data: generation, export and validation of Brazilian documents.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use common::{TestApp, TestUser};
use http_body_util::BodyExt;
use qa_hub_api::{
    config::{Config, LogFormat},
    http,
    state::AppState,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const VALID_CPF: &str = "529.982.247-25";

/// A file download: status, headers and the body as text.
struct Download {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
}

impl Download {
    fn header(&self, name: header::HeaderName) -> &str {
        self.headers
            .get(name)
            .map(|value| value.to_str().unwrap())
            .unwrap_or_default()
    }
}

/// `TestApp` decodes every body as JSON; exports are files, so they go
/// through a router of their own on the same database.
async fn post_raw(db: &PgPool, path: &str, body: String, cookie: &str) -> Download {
    let config = Config {
        database_url: String::new(),
        bind_addr: ([127, 0, 0, 1], 0).into(),
        session_ttl: Duration::from_secs(3600),
        cors_origins: Vec::new(),
        cookie_secure: false,
        log_format: LogFormat::Pretty,
    };
    let router: Router = http::router(AppState::new(db.clone(), config));
    let request = Request::builder()
        .method(Method::POST)
        .uri(path)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, body.len())
        .body(Body::from(body))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Download {
        status,
        headers,
        text: String::from_utf8(bytes.to_vec()).unwrap(),
    }
}

async fn signed_in(db: PgPool) -> (TestApp, TestUser) {
    let app = TestApp::new(db);
    let user = app.register("Tess Data").await;
    (app, user)
}

/// Field names of a `validation_failed` response, sorted.
fn fields(body: &Value) -> Vec<String> {
    let mut names: Vec<String> = body["error"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["field"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

#[sqlx::test]
async fn every_route_requires_a_session(db: PgPool) {
    let app = TestApp::new(db);

    assert_eq!(
        app.get("/v1/test-data/kinds", None).await.status,
        StatusCode::UNAUTHORIZED
    );
    for (path, body) in [
        (
            "/v1/test-data/generate",
            json!({ "kind": "cpf", "count": 1 }),
        ),
        ("/v1/test-data/export", json!({ "kind": "cpf", "count": 1 })),
        ("/v1/test-data/validate", json!({ "value": VALID_CPF })),
        (
            "/v1/test-data/validate-batch",
            json!({ "values": [VALID_CPF] }),
        ),
    ] {
        let response = app.post(path, body, None).await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(response.error_code(), "unauthorized");
    }
}

#[sqlx::test]
async fn kinds_describe_each_generator_and_its_options(db: PgPool) {
    let (app, user) = signed_in(db).await;

    let response = app.get("/v1/test-data/kinds", Some(&user.cookie)).await;

    assert_eq!(response.status, StatusCode::OK);
    let body = &response.body;
    assert_eq!(body["max_batch"], 10_000);
    assert_eq!(body["max_validate_batch"], 1000);
    let kinds = body["kinds"].as_array().unwrap();
    assert_eq!(kinds.len(), 16);

    let find = |name: &str| kinds.iter().find(|k| k["kind"] == name).unwrap();
    let option = |kind: &Value, name: &str| {
        kind["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["name"] == name)
            .cloned()
            .unwrap()
    };

    let cpf = find("cpf");
    assert_eq!(kinds[0]["kind"], "cpf");
    assert_eq!(cpf["category"], "personal_documents");
    assert_eq!(cpf["output"], "text");
    assert_eq!(cpf["is_validatable"], true);
    assert_eq!(option(cpf, "masked")["control"], "toggle");
    let uf = option(cpf, "uf");
    assert_eq!(uf["control"], "select");
    assert_eq!(uf["choices"].as_array().unwrap().len(), 27);
    assert!(
        uf["choices"]
            .as_array()
            .unwrap()
            .contains(&json!({ "value": "SP", "label": "São Paulo" }))
    );

    let ie = find("inscricao_estadual");
    let ie_uf = option(ie, "uf");
    let ie_states: Vec<&str> = ie_uf["choices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["value"].as_str().unwrap())
        .collect();
    assert_eq!(ie_states, ["SP", "RJ", "MG"]);

    let person = find("person");
    assert_eq!(person["output"], "record");
    assert_eq!(person["is_validatable"], false);
    assert_eq!(option(person, "min_age")["default"], 18);
    assert_eq!(option(person, "max_age")["max"], 120);
    assert!(
        person["columns"]
            .as_array()
            .unwrap()
            .contains(&json!("address_cep"))
    );

    assert!(find("cnh")["options"].as_array().unwrap().is_empty());
    assert_eq!(
        option(find("plate"), "plate_format")["choices"][1]["value"],
        "mercosul"
    );
}

#[sqlx::test]
async fn a_seed_reproduces_the_batch(db: PgPool) {
    let (app, user) = signed_in(db).await;
    let request = json!({ "kind": "cpf", "count": 5, "seed": 42, "options": { "masked": true } });

    let first = app
        .post(
            "/v1/test-data/generate",
            request.clone(),
            Some(&user.cookie),
        )
        .await;
    let second = app
        .post("/v1/test-data/generate", request, Some(&user.cookie))
        .await;
    let other = app
        .post(
            "/v1/test-data/generate",
            json!({ "kind": "cpf", "count": 5, "seed": 43, "options": { "masked": true } }),
            Some(&user.cookie),
        )
        .await;

    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(first.body["kind"], "cpf");
    assert_eq!(first.body["seed"], 42);
    let items = first.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 5);
    for item in items {
        let cpf = item.as_str().unwrap();
        assert_eq!(cpf.len(), 14, "{cpf} is not masked");
    }
    assert_eq!(first.body["items"], second.body["items"]);
    assert_ne!(first.body["items"], other.body["items"]);
}

#[sqlx::test]
async fn a_batch_without_a_seed_returns_what_reproduces_it(db: PgPool) {
    let (app, user) = signed_in(db).await;

    let first = app
        .post(
            "/v1/test-data/generate",
            json!({ "kind": "person", "count": 3, "options": { "uf": "MG" } }),
            Some(&user.cookie),
        )
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let seed = first.body["seed"].as_u64().unwrap();
    assert!(seed < 1 << 53, "the seed must survive JavaScript numbers");
    let reference_date = first.body["reference_date"].as_str().unwrap();

    let again = app
        .post(
            "/v1/test-data/generate",
            json!({
                "kind": "person",
                "count": 3,
                "seed": seed,
                "options": { "uf": "MG", "reference_date": reference_date }
            }),
            Some(&user.cookie),
        )
        .await;
    assert_eq!(again.body["items"], first.body["items"]);

    let person = &first.body["items"][0];
    assert_eq!(person["address"]["uf"], "MG");
    for field in ["name", "birth_date", "cpf", "rg", "email", "mobile_phone"] {
        assert!(person[field].is_string(), "{field} missing: {person}");
    }
}

#[sqlx::test]
async fn the_batch_size_is_capped(db: PgPool) {
    let (app, user) = signed_in(db).await;

    let too_many = app
        .post(
            "/v1/test-data/generate",
            json!({ "kind": "cpf", "count": 10_001 }),
            Some(&user.cookie),
        )
        .await;
    let none = app
        .post(
            "/v1/test-data/generate",
            json!({ "kind": "cpf", "count": 0 }),
            Some(&user.cookie),
        )
        .await;
    // The largest batch runs on the blocking pool and still answers.
    let largest = app
        .post(
            "/v1/test-data/generate",
            json!({ "kind": "cpf", "count": 10_000, "seed": 1 }),
            Some(&user.cookie),
        )
        .await;

    assert_eq!(too_many.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(fields(&too_many.body), ["count"]);
    assert_eq!(
        too_many.body["error"]["fields"][0]["message"],
        "must be between 1 and 10000"
    );
    assert_eq!(fields(&none.body), ["count"]);
    assert_eq!(largest.status, StatusCode::OK);
    assert_eq!(largest.body["items"].as_array().unwrap().len(), 10_000);
}

#[sqlx::test]
async fn invalid_options_are_reported_per_field(db: PgPool) {
    let (app, user) = signed_in(db).await;
    let generate = |body: Value| {
        let app = &app;
        let cookie = user.cookie.clone();
        async move {
            app.post("/v1/test-data/generate", body, Some(&cookie))
                .await
        }
    };

    let ages = generate(json!({
        "kind": "person", "count": 1, "options": { "min_age": 60, "max_age": 30 }
    }))
    .await;
    assert_eq!(ages.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(ages.error_code(), "validation_failed");
    assert_eq!(fields(&ages.body), ["options.min_age"]);

    let several = generate(json!({
        "kind": "passport",
        "count": 1,
        "seed": 9_007_199_254_740_992_u64,
        "options": { "uf": "XX", "colour": "red", "masked": "yes" }
    }))
    .await;
    assert_eq!(several.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        fields(&several.body),
        [
            "kind",
            "options.colour",
            "options.masked",
            "options.uf",
            "seed"
        ]
    );

    let ie = generate(json!({
        "kind": "inscricao_estadual", "count": 1, "options": { "uf": "BA" }
    }))
    .await;
    assert_eq!(fields(&ie.body), ["options.uf"]);

    let malformed = generate(json!({ "kind": "cpf", "count": "ten" })).await;
    assert_eq!(malformed.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn csv_export_flattens_records_into_columns(db: PgPool) {
    let (app, user) = signed_in(db).await;

    let csv = post_raw(
        &app.db,
        "/v1/test-data/export?format=csv",
        json!({ "kind": "person", "count": 3, "seed": 7, "options": { "masked": true } })
            .to_string(),
        &user.cookie,
    )
    .await;

    assert_eq!(csv.status, StatusCode::OK, "{}", csv.text);
    assert_eq!(csv.header(header::CONTENT_TYPE), "text/csv; charset=utf-8");
    assert_eq!(
        csv.header(header::CONTENT_DISPOSITION),
        "attachment; filename=\"test-data-person-3-seed-7.csv\""
    );
    let lines: Vec<&str> = csv.text.split_terminator("\r\n").collect();
    assert_eq!(lines.len(), 4);
    assert_eq!(
        lines[0],
        "name,sex,birth_date,age,cpf,rg,email,mobile_phone,address_street,address_number,\
         address_complement,address_neighborhood,address_city,address_uf,address_cep"
    );

    // The file holds the same people as the JSON batch with that seed.
    let batch = app
        .post(
            "/v1/test-data/generate",
            json!({ "kind": "person", "count": 3, "seed": 7, "options": { "masked": true } }),
            Some(&user.cookie),
        )
        .await;
    let first_name = batch.body["items"][0]["name"].as_str().unwrap();
    assert!(lines[1].starts_with(first_name), "{}", lines[1]);
}

#[sqlx::test]
async fn sql_and_json_exports(db: PgPool) {
    let (app, user) = signed_in(db).await;
    let body = json!({ "kind": "cpf", "count": 2, "seed": 5 }).to_string();

    let sql = post_raw(
        &app.db,
        "/v1/test-data/export?format=sql&table=qa.customers",
        body.clone(),
        &user.cookie,
    )
    .await;
    assert_eq!(sql.status, StatusCode::OK, "{}", sql.text);
    assert!(
        sql.header(header::CONTENT_DISPOSITION)
            .ends_with("filename=\"test-data-cpf-2-seed-5.sql\"")
    );
    let lines: Vec<&str> = sql.text.lines().collect();
    assert_eq!(lines[0], "INSERT INTO qa.customers (cpf) VALUES");
    assert!(lines[1].starts_with("  ('") && lines[1].ends_with("'),"));
    assert!(lines[2].ends_with("');"));

    let default_table = post_raw(
        &app.db,
        "/v1/test-data/export?format=sql",
        body.clone(),
        &user.cookie,
    )
    .await;
    assert!(
        default_table
            .text
            .starts_with("INSERT INTO cpf (cpf) VALUES")
    );

    let json_file = post_raw(
        &app.db,
        "/v1/test-data/export?format=json",
        body.clone(),
        &user.cookie,
    )
    .await;
    assert_eq!(json_file.header(header::CONTENT_TYPE), "application/json");
    let items: Vec<String> = serde_json::from_str(&json_file.text).unwrap();
    assert_eq!(items.len(), 2);

    let injected = post_raw(
        &app.db,
        "/v1/test-data/export?format=sql&table=x;drop%20table%20users",
        body.clone(),
        &user.cookie,
    )
    .await;
    assert_eq!(injected.status, StatusCode::UNPROCESSABLE_ENTITY);
    let error: Value = serde_json::from_str(&injected.text).unwrap();
    assert_eq!(fields(&error), ["table"]);

    let unknown_format = post_raw(
        &app.db,
        "/v1/test-data/export?format=xlsx",
        body,
        &user.cookie,
    )
    .await;
    assert_eq!(unknown_format.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test]
async fn a_valid_value_is_normalized_with_its_details(db: PgPool) {
    let (app, user) = signed_in(db).await;

    let response = app
        .post(
            "/v1/test-data/validate",
            json!({ "kind": "cpf", "value": "52998224725" }),
            Some(&user.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    let body = &response.body;
    assert_eq!(body["valid"], true);
    assert_eq!(body["kind"], "cpf");
    assert_eq!(body["value"], "52998224725");
    assert_eq!(body["formatted"], VALID_CPF);
    assert_eq!(body["details"]["fiscal_region"], 7);
    assert_eq!(body["details"]["states"], json!(["ES", "RJ"]));
    assert!(body.get("error").is_none());
}

#[sqlx::test]
async fn an_invalid_value_is_explained_with_a_stable_code(db: PgPool) {
    let (app, user) = signed_in(db).await;
    let validate = |kind: &'static str, value: &'static str| {
        let app = &app;
        let cookie = user.cookie.clone();
        async move {
            app.post(
                "/v1/test-data/validate",
                json!({ "kind": kind, "value": value }),
                Some(&cookie),
            )
            .await
        }
    };

    let check_digit = validate("cpf", "529.982.247-24").await;
    assert_eq!(check_digit.status, StatusCode::OK);
    assert_eq!(check_digit.body["valid"], false);
    assert_eq!(check_digit.body["kind"], "cpf");
    assert_eq!(check_digit.body["error"]["code"], "bad_check_digit");
    assert_eq!(
        check_digit.body["error"]["message"],
        "the check digit does not match"
    );

    let short = validate("cpf", "529.982").await;
    assert_eq!(short.body["error"]["code"], "wrong_length");
    assert_eq!(short.body["error"]["expected_length"], "11");
    assert_eq!(short.body["error"]["found_length"], 6);

    let repeated = validate("cpf", "111.111.111-11").await;
    assert_eq!(repeated.body["error"]["code"], "repeated_sequence");

    let letter = validate("cpf", "529.98x.247-25").await;
    assert_eq!(letter.body["error"]["code"], "invalid_character");
    assert_eq!(letter.body["error"]["character"], "x");

    let empty = validate("cnpj", "  ").await;
    assert_eq!(empty.body["error"]["code"], "empty");

    // Records have no rule: asking for one is a request error.
    let record = validate("person", "Maria").await;
    assert_eq!(record.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(fields(&record.body), ["kind"]);
}

#[sqlx::test]
async fn without_a_kind_the_value_is_detected(db: PgPool) {
    let (app, user) = signed_in(db).await;
    let detect = |value: &'static str| {
        let app = &app;
        let cookie = user.cookie.clone();
        async move {
            app.post(
                "/v1/test-data/validate",
                json!({ "value": value }),
                Some(&cookie),
            )
            .await
            .body
        }
    };

    let cnpj = detect("11.222.333/0001-81").await;
    assert_eq!(cnpj["valid"], true);
    assert_eq!(cnpj["kind"], "cnpj");
    assert_eq!(cnpj["details"]["branch"], "0001");

    let masked_cpf = detect(VALID_CPF).await;
    assert_eq!(masked_cpf["kind"], "cpf");

    let plate = detect("BRA2E19").await;
    assert_eq!(plate["kind"], "plate");
    assert_eq!(plate["details"]["format"], "mercosul");

    // Nothing validates, but the value has a CPF's shape: the reason names it.
    let near_miss = detect("529.982.247-24").await;
    assert_eq!(near_miss["valid"], false);
    assert_eq!(near_miss["kind"], "cpf");
    assert_eq!(near_miss["error"]["code"], "bad_check_digit");

    let nothing = detect("not a document").await;
    assert_eq!(nothing["valid"], false);
    assert_eq!(nothing["kind"], Value::Null);
    assert_eq!(nothing["error"]["code"], "unrecognized");
}

#[sqlx::test]
async fn a_batch_gets_one_result_per_value(db: PgPool) {
    let (app, user) = signed_in(db).await;

    let response = app
        .post(
            "/v1/test-data/validate-batch",
            json!({ "kind": "cpf", "values": [VALID_CPF, "529.982.247-24", "123"] }),
            Some(&user.cookie),
        )
        .await;

    assert_eq!(response.status, StatusCode::OK, "{}", response.body);
    let body = &response.body;
    assert_eq!(body["valid_count"], 1);
    assert_eq!(body["invalid_count"], 2);
    let results = body["results"].as_array().unwrap();
    assert_eq!(results[0]["input"], VALID_CPF);
    assert_eq!(results[0]["valid"], true);
    assert_eq!(results[1]["error"]["code"], "bad_check_digit");
    assert_eq!(results[2]["error"]["code"], "wrong_length");

    let detected = app
        .post(
            "/v1/test-data/validate-batch",
            json!({ "values": ["01310-100", "11.222.333/0001-81"] }),
            Some(&user.cookie),
        )
        .await;
    let kinds: Vec<&Value> = detected.body["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| &result["kind"])
        .collect();
    assert_eq!(kinds, [&json!("cep"), &json!("cnpj")]);
}

#[sqlx::test]
async fn batch_limits_are_enforced(db: PgPool) {
    let (app, user) = signed_in(db).await;

    let too_many = app
        .post(
            "/v1/test-data/validate-batch",
            json!({ "values": vec![VALID_CPF; 1001] }),
            Some(&user.cookie),
        )
        .await;
    assert_eq!(too_many.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(fields(&too_many.body), ["values"]);

    let empty = app
        .post(
            "/v1/test-data/validate-batch",
            json!({ "values": [] }),
            Some(&user.cookie),
        )
        .await;
    assert_eq!(fields(&empty.body), ["values"]);

    let long = app
        .post(
            "/v1/test-data/validate-batch",
            json!({ "values": [VALID_CPF, "9".repeat(300)] }),
            Some(&user.cookie),
        )
        .await;
    assert_eq!(fields(&long.body), ["values[1]"]);

    // The body itself is bounded, before any JSON is parsed.
    let huge = post_raw(
        &app.db,
        "/v1/test-data/validate-batch",
        json!({ "values": ["1".repeat(600 * 1024)] }).to_string(),
        &user.cookie,
    )
    .await;
    assert_eq!(huge.status, StatusCode::PAYLOAD_TOO_LARGE);
    let error: Value = serde_json::from_str(&huge.text).unwrap();
    assert_eq!(error["error"]["code"], "payload_too_large");
}

#[test]
fn every_route_is_documented() {
    let doc = serde_json::to_value(http::openapi()).unwrap();
    let paths = doc["paths"].as_object().unwrap();
    for expected in [
        "/v1/test-data/kinds",
        "/v1/test-data/generate",
        "/v1/test-data/export",
        "/v1/test-data/validate",
        "/v1/test-data/validate-batch",
    ] {
        assert!(paths.contains_key(expected), "missing path {expected}");
    }
    let schemas = doc["components"]["schemas"].as_object().unwrap();
    for schema in [
        "DataKind",
        "GeneratedItem",
        "GeneratedPerson",
        "InvalidCode",
    ] {
        assert!(schemas.contains_key(schema), "missing schema {schema}");
    }
}
