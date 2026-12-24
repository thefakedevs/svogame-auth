use axum::Json;
use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;

use crate::app::state::AppStateExtractor;
use crate::services::restrictions::RestrictionKind;
use crate::services::squads::{
    SQUAD_IMAGE_MAX_BYTES, SQUAD_IMAGE_MAX_HEIGHT, SQUAD_IMAGE_MAX_WIDTH, SQUAD_INVITE_TTL_HOURS,
    SQUAD_MAX_MEMBERS, SQUAD_NAME_MAX_CHARS, SQUAD_NAME_MIN_CHARS, SQUAD_NAME_REGEX,
};

#[derive(Serialize, ToSchema)]
pub struct ShopConfigResponse {
    pub enabled: bool,
}

#[utoipa::path(
    get,
    path = "/api/meta/shop",
    responses((status = 200, description = "Public web storefront availability", body = ShopConfigResponse)),
    tag = "meta"
)]
pub async fn get_shop_config(State(state): AppStateExtractor) -> Json<ShopConfigResponse> {
    Json(ShopConfigResponse {
        enabled: state.read().await.config.shop.storefront_enabled,
    })
}

#[derive(Serialize, ToSchema)]
pub struct RestrictionMetaResponse {
    pub key: &'static str,
    pub locale: RestrictionLocale,
}

#[derive(Serialize, ToSchema)]
pub struct RestrictionLocale {
    pub en: RestrictionLocaleEntry,
}

#[derive(Serialize, ToSchema)]
pub struct RestrictionLocaleEntry {
    pub title: &'static str,
    pub description: &'static str,
}

#[derive(Serialize, ToSchema)]
pub struct SquadConfigResponse {
    #[serde(rename = "maxMembers")]
    pub max_members: u64,
    #[serde(rename = "inviteTtlHours")]
    pub invite_ttl_hours: i64,
    #[serde(rename = "nameMinChars")]
    pub name_min_chars: usize,
    #[serde(rename = "nameMaxChars")]
    pub name_max_chars: usize,
    #[serde(rename = "nameRegex")]
    pub name_regex: &'static str,
    #[serde(rename = "imageMaxBytes")]
    pub image_max_bytes: usize,
    #[serde(rename = "imageMaxWidth")]
    pub image_max_width: u32,
    #[serde(rename = "imageMaxHeight")]
    pub image_max_height: u32,
}

#[utoipa::path(
    get,
    path = "/api/meta/restrictions",
    responses(
        (status = 200, description = "Restriction metadata dictionary used by clients to render localized titles and descriptions.", body = [RestrictionMetaResponse])
    ),
    tag = "meta"
)]
pub async fn get_restrictions_meta() -> Json<Vec<RestrictionMetaResponse>> {
    Json(
        RestrictionKind::ALL
            .into_iter()
            .map(|kind| RestrictionMetaResponse {
                key: kind.as_str(),
                locale: RestrictionLocale {
                    en: RestrictionLocaleEntry {
                        title: kind.title_en(),
                        description: kind.description_en(),
                    },
                },
            })
            .collect(),
    )
}

#[utoipa::path(
    get,
    path = "/api/meta/squads/config",
    responses(
        (status = 200, description = "Public squad configuration such as member cap, invite TTL, name validation and image limits.", body = SquadConfigResponse)
    ),
    tag = "meta"
)]
pub async fn get_squads_config() -> Json<SquadConfigResponse> {
    Json(SquadConfigResponse {
        max_members: SQUAD_MAX_MEMBERS,
        invite_ttl_hours: SQUAD_INVITE_TTL_HOURS,
        name_min_chars: SQUAD_NAME_MIN_CHARS,
        name_max_chars: SQUAD_NAME_MAX_CHARS,
        name_regex: SQUAD_NAME_REGEX,
        image_max_bytes: SQUAD_IMAGE_MAX_BYTES,
        image_max_width: SQUAD_IMAGE_MAX_WIDTH,
        image_max_height: SQUAD_IMAGE_MAX_HEIGHT,
    })
}
