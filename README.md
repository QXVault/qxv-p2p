# qxv-p2p

P2P exchange for **QXV — Quantum X Vault**: escrow, reputation, QRNG arbitration.

> Stage 0: axum HTTP service with in-memory store + validation + tests. Stage 2: PostgreSQL, on-chain P2PEscrow.sol, QRNG arbiter selection, disputes.

## Status

🟡 **Stage 0 (Foundation).** Validated endpoints + in-memory store. On-chain escrow integration, PostgreSQL, QRNG arbitration — Stage 2+.

## Endpoints

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/health` | Service health |
| POST | `/offers` | Create P2P offer |
| GET | `/offers` | List active offers |
| POST | `/trades` | Create trade against offer |
| POST | `/trades/{id}/release` | Buyer releases escrow |
| POST | `/trades/{id}/refund` | Seller refunds escrow |
| POST | `/trades/{id}/dispute` | Open dispute (buyer or seller) |
| POST | `/trades/{id}/resolve` | Arbiter resolves (release / refund / split) |
| GET | `/reputation/{name}` | Reputation for @name |

## Validation rules

- **offer:** seller starts with `@`; asset in ASSETS; fiat in FIATS; amount positive u128; price positive f64; min_limit <= max_limit.
- **trade:** buyer starts with `@`; arbiter starts with `@`; amount positive u128; offer exists and is active; buyer != seller; arbiter != buyer and != seller; amount <= offer.amount.
- **release:** status is `pending`; actor is buyer.
- **refund:** status is `pending`; actor is seller.
- **dispute:** status is `pending`; actor is buyer or seller.
- **resolve:** status is `disputed`; arbiter matches; resolution is `release` / `refund` / `split`.

## Assets & fiats

- **Assets:** QXV, wQXV, QC20, BTC, ETH, USDT.
- **Fiats:** USD, EUR, RUB, KZT, AED.

## Quick start

~~~bash
cargo build
BIND_ADDR=0.0.0.0:8085 cargo run
cargo test
~~~

## Tests

**17 tests passed:**

- `health_returns_ok`
- Offers: `offer_valid`, `offer_invalid_seller_no_at`, `offer_unsupported_asset`, `offer_unsupported_fiat`, `offer_invalid_amount`, `offer_invalid_price`, `offer_min_gt_max`, `offers_list_empty`
- Trades: `trade_valid`, `trade_offer_not_found`, `trade_buyer_is_seller_rejected`, `trade_arbiter_is_party_rejected`, `trade_amount_exceeds_offer_rejected`
- Actions: `release_wrong_actor_rejected`, `dispute_and_resolve_by_arbiter`
- Lifecycle: `full_lifecycle_offer_trade_release_reputation`

## Architecture

See [qxv-docs/docs/24-p2p.md](https://github.com/QXVault/qxv-docs/blob/main/docs/24-p2p.md).

**Stage 2+ roadmap:**

- **PostgreSQL** — persistent store (`p2p_offers`, `p2p_trades`, `disputes`, `reputation`)
- **On-chain escrow** — integrate `qxv-contracts/P2PEscrow.sol` (createTrade / fund / release / refund / dispute / resolveDispute)
- **QRNG arbiter selection** — pick arbiter from pool via QRNG (qxv-qrng-oracle)
- **Reputation score** — computed from completed/disputed/volume
- **Jurisdictions** — UAE, Switzerland, Kazakhstan

## Related

- [`qxv-docs/docs/24-p2p.md`](https://github.com/QXVault/qxv-docs/blob/main/docs/24-p2p.md)
- [`qxv-contracts/P2PEscrow.sol`](https://github.com/QXVault/qxv-contracts/blob/main/src/P2PEscrow.sol)
- [`qxv-exchange`](https://github.com/QXVault/qxv-exchange) — CEX
- [`qxv-fiat-gateway`](https://github.com/QXVault/qxv-fiat-gateway) — fiat gateway

## License

MIT (to be added at testnet stage).
