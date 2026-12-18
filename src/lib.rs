//! QXV P2P — escrow, reputation, QRNG arbitration.
//!
//! Stage 0: axum HTTP service + in-memory store + validation + tests.
//! Stage 2: PostgreSQL, on-chain escrow (P2PEscrow.sol), QRNG arbiter selection.

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sha3::{Digest, Sha3_256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct AppState {
    pub inner: Arc<Mutex<P2pState>>,
}

#[derive(Default)]
pub struct P2pState {
    pub offers: HashMap<String, Offer>,
    pub trades: HashMap<String, Trade>,
    pub reputation: HashMap<String, Reputation>,
    pub next_offer_id: u64,
    pub next_trade_id: u64,
}

#[derive(Clone, Serialize)]
pub struct Offer {
    pub id: String,
    pub seller: String,
    pub asset: String,
    pub fiat: String,
    pub amount: String,
    pub price: String,
    pub min_limit: String,
    pub max_limit: String,
    pub status: String,
}

#[derive(Clone, Serialize)]
pub struct Trade {
    pub id: String,
    pub offer_id: String,
    pub buyer: String,
    pub seller: String,
    pub arbiter: String,
    pub amount: String,
    pub fiat_amount: String,
    pub status: String,
    pub escrow_tx_hash: String,
}

#[derive(Clone, Serialize, Default)]
pub struct Reputation {
    pub completed_trades: u64,
    pub disputed_trades: u64,
}

const ASSETS: [&str; 6] = ["QXV", "wQXV", "QC20", "BTC", "ETH", "USDT"];
const FIATS: [&str; 5] = ["USD", "EUR", "RUB", "KZT", "AED"];

pub fn app() -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/offers", post(post_offer).get(list_offers))
        .route("/trades", post(post_trade))
        .route("/trades/{id}/release", post(release))
        .route("/trades/{id}/refund", post(refund))
        .route("/trades/{id}/dispute", post(dispute))
        .route("/trades/{id}/resolve", post(resolve))
        .route("/reputation/{name}", get(get_reputation))
        .with_state(AppState::default())
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

// ---------- Offers ----------

#[derive(Deserialize)]
struct OfferRequest {
    seller: String,
    asset: String,
    fiat: String,
    amount: String,
    price: String,
    min_limit: String,
    max_limit: String,
}

#[derive(Serialize)]
struct OfferResponse {
    status: &'static str,
    offer_id: Option<String>,
    reason: Option<String>,
}

async fn post_offer(
    State(state): State<AppState>,
    Json(req): Json<OfferRequest>,
) -> Json<OfferResponse> {
    if !req.seller.starts_with('@') {
        return rejected("invalid_seller");
    }
    if !ASSETS.contains(&req.asset.as_str()) {
        return rejected("unsupported_asset");
    }
    if !FIATS.contains(&req.fiat.as_str()) {
        return rejected("unsupported_fiat");
    }
    if !req.amount.parse::<u128>().is_ok_and(|v| v > 0) {
        return rejected("invalid_amount");
    }
    if !req.price.parse::<f64>().is_ok_and(|v| v > 0.0) {
        return rejected("invalid_price");
    }
    let min_ok = req.min_limit.parse::<f64>().is_ok_and(|v| v > 0.0);
    let max_ok = req.max_limit.parse::<f64>().is_ok_and(|v| v > 0.0);
    if !min_ok || !max_ok {
        return rejected("invalid_limit");
    }
    let min_v: f64 = req.min_limit.parse().unwrap();
    let max_v: f64 = req.max_limit.parse().unwrap();
    if min_v > max_v {
        return rejected("min_gt_max");
    }

    let mut st = state.inner.lock().unwrap();
    st.next_offer_id += 1;
    let id = format!("offer-{}", st.next_offer_id);
    st.offers.insert(
        id.clone(),
        Offer {
            id: id.clone(),
            seller: req.seller,
            asset: req.asset,
            fiat: req.fiat,
            amount: req.amount,
            price: req.price,
            min_limit: req.min_limit,
            max_limit: req.max_limit,
            status: "active".to_string(),
        },
    );
    Json(OfferResponse {
        status: "ok",
        offer_id: Some(id),
        reason: None,
    })
}

fn rejected(reason: &str) -> Json<OfferResponse> {
    Json(OfferResponse {
        status: "rejected",
        offer_id: None,
        reason: Some(reason.to_string()),
    })
}

#[derive(Serialize)]
struct OffersListResponse {
    status: &'static str,
    offers: Vec<Offer>,
}

async fn list_offers(State(state): State<AppState>) -> Json<OffersListResponse> {
    let st = state.inner.lock().unwrap();
    let offers: Vec<Offer> = st
        .offers
        .values()
        .filter(|o| o.status == "active")
        .cloned()
        .collect();
    Json(OffersListResponse {
        status: "ok",
        offers,
    })
}

// ---------- Trades ----------

#[derive(Deserialize)]
struct TradeRequest {
    offer_id: String,
    buyer: String,
    arbiter: String,
    amount: String,
}

#[derive(Serialize)]
struct TradeResponse {
    status: &'static str,
    trade_id: Option<String>,
    escrow_tx_hash: Option<String>,
    reason: Option<String>,
}

async fn post_trade(
    State(state): State<AppState>,
    Json(req): Json<TradeRequest>,
) -> Json<TradeResponse> {
    if !req.buyer.starts_with('@') {
        return trade_rejected("invalid_buyer");
    }
    if !req.arbiter.starts_with('@') {
        return trade_rejected("invalid_arbiter");
    }
    if !req.amount.parse::<u128>().is_ok_and(|v| v > 0) {
        return trade_rejected("invalid_amount");
    }

    let mut st = state.inner.lock().unwrap();
    let offer = match st.offers.get(&req.offer_id) {
        Some(o) if o.status == "active" => o.clone(),
        _ => return trade_rejected("offer_not_found"),
    };
    if req.buyer == offer.seller {
        return trade_rejected("buyer_is_seller");
    }
    if req.arbiter == req.buyer || req.arbiter == offer.seller {
        return trade_rejected("arbiter_is_party");
    }
    let amount_v: u128 = req.amount.parse().unwrap();
    let offer_amount_v: u128 = offer.amount.parse().unwrap();
    if amount_v > offer_amount_v {
        return trade_rejected("amount_exceeds_offer");
    }
    let price_v: f64 = offer.price.parse().unwrap();
    let fiat_amount = format!("{:.2}", amount_v as f64 * price_v);

    st.next_trade_id += 1;
    let id = format!("trade-{}", st.next_trade_id);
    let escrow_hash = sha3_256_hex(&format!(
        "escrow:{}:{}:{}:{}",
        id, offer.seller, req.buyer, req.amount
    ));
    st.trades.insert(
        id.clone(),
        Trade {
            id: id.clone(),
            offer_id: req.offer_id,
            buyer: req.buyer,
            seller: offer.seller,
            arbiter: req.arbiter,
            amount: req.amount,
            fiat_amount,
            status: "pending".to_string(),
            escrow_tx_hash: escrow_hash.clone(),
        },
    );
    Json(TradeResponse {
        status: "ok",
        trade_id: Some(id),
        escrow_tx_hash: Some(escrow_hash),
        reason: None,
    })
}

fn trade_rejected(reason: &str) -> Json<TradeResponse> {
    Json(TradeResponse {
        status: "rejected",
        trade_id: None,
        escrow_tx_hash: None,
        reason: Some(reason.to_string()),
    })
}

#[derive(Deserialize)]
struct ActorRequest {
    actor: String,
}

#[derive(Serialize)]
struct TradeActionResponse {
    status: &'static str,
    trade_id: String,
    reason: Option<String>,
}

fn action_rejected(trade_id: &str, reason: &str) -> Json<TradeActionResponse> {
    Json(TradeActionResponse {
        status: "rejected",
        trade_id: trade_id.to_string(),
        reason: Some(reason.to_string()),
    })
}

async fn release(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ActorRequest>,
) -> Json<TradeActionResponse> {
    let mut st = state.inner.lock().unwrap();
    let trade = match st.trades.get_mut(&id) {
        Some(t) => t,
        None => return action_rejected(&id, "trade_not_found"),
    };
    if trade.status != "pending" {
        return action_rejected(&id, "wrong_status");
    }
    if trade.buyer != req.actor {
        return action_rejected(&id, "not_buyer");
    }
    trade.status = "released".to_string();
    let seller = trade.seller.clone();
    let rep = st.reputation.entry(seller).or_default();
    rep.completed_trades += 1;
    Json(TradeActionResponse {
        status: "ok",
        trade_id: id,
        reason: None,
    })
}

async fn refund(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ActorRequest>,
) -> Json<TradeActionResponse> {
    let mut st = state.inner.lock().unwrap();
    let trade = match st.trades.get_mut(&id) {
        Some(t) => t,
        None => return action_rejected(&id, "trade_not_found"),
    };
    if trade.status != "pending" {
        return action_rejected(&id, "wrong_status");
    }
    if trade.seller != req.actor {
        return action_rejected(&id, "not_seller");
    }
    trade.status = "refunded".to_string();
    Json(TradeActionResponse {
        status: "ok",
        trade_id: id,
        reason: None,
    })
}

async fn dispute(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ActorRequest>,
) -> Json<TradeActionResponse> {
    let mut st = state.inner.lock().unwrap();
    let (buyer, seller) = match st.trades.get(&id) {
        Some(t) => (t.buyer.clone(), t.seller.clone()),
        None => return action_rejected(&id, "trade_not_found"),
    };
    if st.trades[&id].status != "pending" {
        return action_rejected(&id, "wrong_status");
    }
    if req.actor != buyer && req.actor != seller {
        return action_rejected(&id, "not_party");
    }
    st.trades.get_mut(&id).unwrap().status = "disputed".to_string();
    let rb = st.reputation.entry(buyer).or_default();
    rb.disputed_trades += 1;
    let rs = st.reputation.entry(seller).or_default();
    rs.disputed_trades += 1;
    Json(TradeActionResponse {
        status: "ok",
        trade_id: id,
        reason: None,
    })
}

#[derive(Deserialize)]
struct ResolveRequest {
    arbiter: String,
    resolution: String, // release | refund | split
}

async fn resolve(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ResolveRequest>,
) -> Json<TradeActionResponse> {
    if !["release", "refund", "split"].contains(&req.resolution.as_str()) {
        return action_rejected(&id, "invalid_resolution");
    }
    let mut st = state.inner.lock().unwrap();
    let (buyer, seller, arbiter, status) = match st.trades.get(&id) {
        Some(t) => (
            t.buyer.clone(),
            t.seller.clone(),
            t.arbiter.clone(),
            t.status.clone(),
        ),
        None => return action_rejected(&id, "trade_not_found"),
    };
    if status != "disputed" {
        return action_rejected(&id, "not_disputed");
    }
    if req.arbiter != arbiter {
        return action_rejected(&id, "not_arbiter");
    }
    st.trades.get_mut(&id).unwrap().status = "resolved".to_string();
    if req.resolution == "release" {
        let rep = st.reputation.entry(seller.clone()).or_default();
        rep.completed_trades += 1;
    }
    let _ = buyer;
    let _ = seller;
    Json(TradeActionResponse {
        status: "ok",
        trade_id: id,
        reason: None,
    })
}

// ---------- Reputation ----------

#[derive(Serialize)]
struct ReputationResponse {
    status: &'static str,
    name: String,
    completed_trades: u64,
    disputed_trades: u64,
}

async fn get_reputation(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Json<ReputationResponse> {
    let st = state.inner.lock().unwrap();
    let rep = st.reputation.get(&name).cloned().unwrap_or_default();
    Json(ReputationResponse {
        status: "ok",
        name,
        completed_trades: rep.completed_trades,
        disputed_trades: rep.disputed_trades,
    })
}

fn sha3_256_hex(input: &str) -> String {
    let mut hasher = Sha3_256::new();
    hasher.update(input.as_bytes());
    format!("0x{}", hex::encode(hasher.finalize()))
}
