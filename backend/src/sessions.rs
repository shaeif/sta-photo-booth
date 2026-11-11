//! Kiosk session API: `POST /api/kiosk/sessions` registers a new `pending` session.

use axum::{Json, extract::State, http::StatusCode};
use mongodb::bson::{DateTime, Document, doc};
use serde::{Deserialize, Serialize};

use crate::AppState;

pub const COLLECTION: &str = "sessions";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterSession {
    uuid: String,
    full_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    uuid: String,
    full_name: String,
    status: &'static str,
}

pub async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterSession>,
) -> (StatusCode, Json<SessionView>) {
    let full_name = req.full_name.trim().to_owned();
    state
        .db
        .collection::<Document>(COLLECTION)
        .insert_one(doc! {
            "uuid": &req.uuid,
            "fullName": &full_name,
            "status": "pending",
            "files": [],
            "createdAt": DateTime::now(),
        })
        .await
        .unwrap();
    (
        StatusCode::CREATED,
        Json(SessionView {
            uuid: req.uuid,
            full_name,
            status: "pending",
        }),
    )
}
