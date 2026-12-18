//! API tests for QXV P2P.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use qxv_p2p::app;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn get(path: &str) -> (StatusCode, Value) {
    let response = app()
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, json)
}

async fn post_json(path: &str, payload: Value) -> (StatusCode, Value) {
    let response = app()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
async fn health_returns_ok() {
    let (status, json) = get("/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], "0.1.0");
}

// ---------- Offers ----------

#[tokio::test]
async fn offer_valid() {
    let (status, json) = post_json(
        "/offers",
        json!({
            "seller": "@seller",
            "asset": "QXV",
            "fiat": "USD",
            "amount": "1000",
            "price": "1.5",
            "min_limit": "10",
            "max_limit": "500"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert!(json["offer_id"].is_string());
    assert!(json["reason"].is_null());
}

#[tokio::test]
async fn offer_invalid_seller_no_at() {
    let (_, json) = post_json(
        "/offers",
        json!({
            "seller": "seller",
            "asset": "QXV",
            "fiat": "USD",
            "amount": "1000",
            "price": "1.5",
            "min_limit": "10",
            "max_limit": "500"
        }),
    )
    .await;
    assert_eq!(json["status"], "rejected");
    assert_eq!(json["reason"], "invalid_seller");
}

#[tokio::test]
async fn offer_unsupported_asset() {
    let (_, json) = post_json(
        "/offers",
        json!({
            "seller": "@seller",
            "asset": "DOGE",
            "fiat": "USD",
            "amount": "1000",
            "price": "1.5",
            "min_limit": "10",
            "max_limit": "500"
        }),
    )
    .await;
    assert_eq!(json["reason"], "unsupported_asset");
}

#[tokio::test]
async fn offer_unsupported_fiat() {
    let (_, json) = post_json(
        "/offers",
        json!({
            "seller": "@seller",
            "asset": "QXV",
            "fiat": "XYZ",
            "amount": "1000",
            "price": "1.5",
            "min_limit": "10",
            "max_limit": "500"
        }),
    )
    .await;
    assert_eq!(json["reason"], "unsupported_fiat");
}

#[tokio::test]
async fn offer_invalid_amount() {
    let (_, json) = post_json(
        "/offers",
        json!({
            "seller": "@seller",
            "asset": "QXV",
            "fiat": "USD",
            "amount": "0",
            "price": "1.5",
            "min_limit": "10",
            "max_limit": "500"
        }),
    )
    .await;
    assert_eq!(json["reason"], "invalid_amount");
}

#[tokio::test]
async fn offer_invalid_price() {
    let (_, json) = post_json(
        "/offers",
        json!({
            "seller": "@seller",
            "asset": "QXV",
            "fiat": "USD",
            "amount": "1000",
            "price": "-1",
            "min_limit": "10",
            "max_limit": "500"
        }),
    )
    .await;
    assert_eq!(json["reason"], "invalid_price");
}

#[tokio::test]
async fn offer_min_gt_max() {
    let (_, json) = post_json(
        "/offers",
        json!({
            "seller": "@seller",
            "asset": "QXV",
            "fiat": "USD",
            "amount": "1000",
            "price": "1.5",
            "min_limit": "500",
            "max_limit": "10"
        }),
    )
    .await;
    assert_eq!(json["reason"], "min_gt_max");
}

#[tokio::test]
async fn offers_list_empty() {
    let (status, json) = get("/offers").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["offers"].as_array().unwrap().len(), 0);
}

// ---------- Trades ----------

async fn make_offer(router: &axum::Router) -> String {
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/offers")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "seller": "@seller",
                        "asset": "QXV",
                        "fiat": "USD",
                        "amount": "1000",
                        "price": "1.5",
                        "min_limit": "10",
                        "max_limit": "500"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    j["offer_id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn trade_valid() {
    let router = app();
    let offer_id = make_offer(&router).await;

    let r = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/trades")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "offer_id": offer_id,
                        "buyer": "@buyer",
                        "arbiter": "@arbiter",
                        "amount": "100"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "ok");
    assert!(j["trade_id"].is_string());
    assert!(j["escrow_tx_hash"].is_string());
}

#[tokio::test]
async fn trade_offer_not_found() {
    let (_, json) = post_json(
        "/trades",
        json!({
            "offer_id": "offer-nope",
            "buyer": "@buyer",
            "arbiter": "@arbiter",
            "amount": "100"
        }),
    )
    .await;
    assert_eq!(json["reason"], "offer_not_found");
}

#[tokio::test]
async fn trade_buyer_is_seller_rejected() {
    let router = app();
    let offer_id = make_offer(&router).await;
    let r = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/trades")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "offer_id": offer_id,
                        "buyer": "@seller",
                        "arbiter": "@arbiter",
                        "amount": "100"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["reason"], "buyer_is_seller");
}

#[tokio::test]
async fn trade_arbiter_is_party_rejected() {
    let router = app();
    let offer_id = make_offer(&router).await;
    let r = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/trades")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "offer_id": offer_id,
                        "buyer": "@buyer",
                        "arbiter": "@buyer",
                        "amount": "100"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["reason"], "arbiter_is_party");
}

#[tokio::test]
async fn trade_amount_exceeds_offer_rejected() {
    let router = app();
    let offer_id = make_offer(&router).await;
    let r = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/trades")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "offer_id": offer_id,
                        "buyer": "@buyer",
                        "arbiter": "@arbiter",
                        "amount": "5000"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["reason"], "amount_exceeds_offer");
}

// ---------- Full lifecycle ----------

#[tokio::test]
async fn full_lifecycle_offer_trade_release_reputation() {
    let router = app();
    let offer_id = make_offer(&router).await;

    // 1. Create trade
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/trades")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "offer_id": offer_id,
                        "buyer": "@buyer",
                        "arbiter": "@arbiter",
                        "amount": "100"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    let trade_id = j["trade_id"].as_str().unwrap().to_string();

    // 2. Release by buyer
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/trades/{}/release", trade_id))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "actor": "@buyer" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "ok");

    // 3. Reputation of seller: 1 completed
    let r = router
        .oneshot(
            Request::builder()
                .uri("/reputation/@seller")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["completed_trades"], 1);
    assert_eq!(j["disputed_trades"], 0);
}

#[tokio::test]
async fn release_wrong_actor_rejected() {
    let router = app();
    let offer_id = make_offer(&router).await;
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/trades")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "offer_id": offer_id,
                        "buyer": "@buyer",
                        "arbiter": "@arbiter",
                        "amount": "100"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    let trade_id = j["trade_id"].as_str().unwrap().to_string();

    // Release by seller (not buyer) -> rejected
    let r = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/trades/{}/release", trade_id))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "actor": "@seller" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "rejected");
    assert_eq!(j["reason"], "not_buyer");
}

#[tokio::test]
async fn dispute_and_resolve_by_arbiter() {
    let router = app();
    let offer_id = make_offer(&router).await;
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/trades")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "offer_id": offer_id,
                        "buyer": "@buyer",
                        "arbiter": "@arbiter",
                        "amount": "100"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    let trade_id = j["trade_id"].as_str().unwrap().to_string();

    // Dispute by buyer
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/trades/{}/dispute", trade_id))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "actor": "@buyer" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "ok");

    // Resolve by non-arbiter -> rejected
    let r = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/trades/{}/resolve", trade_id))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "arbiter": "@buyer", "resolution": "release" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["reason"], "not_arbiter");

    // Resolve by arbiter -> ok
    let r = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/trades/{}/resolve", trade_id))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "arbiter": "@arbiter", "resolution": "release" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let b = r.into_body().collect().await.unwrap().to_bytes();
    let j: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(j["status"], "ok");
}
