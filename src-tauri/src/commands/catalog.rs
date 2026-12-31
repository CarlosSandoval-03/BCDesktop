//! SIA catalog: cascading dropdowns and the course table of a career.

use bc_core::model::{CareerRef, CourseSummary};
use bc_core::sia::DropdownOption;
use chrono::Duration;
use serde::Serialize;
use tauri::State;

use super::CmdResult;
use crate::state::AppState;

const DROPDOWN_TTL_DAYS: i64 = 7;
const COURSES_TTL_HOURS: i64 = 6;

/// Ask the SIA and keep the answer under `key` for `ttl`.
async fn fetch_and_store<T, F>(state: &AppState, key: &str, ttl: Duration, fetch: F) -> CmdResult<T>
where
    T: Serialize,
    F: std::future::Future<Output = CmdResult<T>>,
{
    let value = fetch.await?;
    state.db().cache_put(key, &value, ttl)?;
    Ok(value)
}

async fn cached<T, F>(
    state: &AppState,
    key: String,
    ttl: Duration,
    force: bool,
    fetch: F,
) -> CmdResult<T>
where
    T: Serialize + serde::de::DeserializeOwned,
    F: std::future::Future<Output = CmdResult<T>>,
{
    if !force {
        if let Some(v) = state.db().cache_get::<T>(&key)? {
            return Ok(v);
        }
    }
    fetch_and_store(state, &key, ttl, fetch).await
}

#[tauri::command]
pub async fn catalog_levels(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> CmdResult<Vec<DropdownOption>> {
    let s = state.inner();
    cached(
        s,
        "catalog:levels".into(),
        Duration::days(DROPDOWN_TTL_DAYS),
        force.unwrap_or(false),
        s.sia.levels(),
    )
    .await
}

#[tauri::command]
pub async fn catalog_campuses(
    state: State<'_, AppState>,
    level: String,
    force: Option<bool>,
) -> CmdResult<Vec<DropdownOption>> {
    let s = state.inner();
    cached(
        s,
        format!("catalog:campuses:{level}"),
        Duration::days(DROPDOWN_TTL_DAYS),
        force.unwrap_or(false),
        s.sia.campuses(&level),
    )
    .await
}

#[tauri::command]
pub async fn catalog_faculties(
    state: State<'_, AppState>,
    level: String,
    campus: String,
    force: Option<bool>,
) -> CmdResult<Vec<DropdownOption>> {
    let s = state.inner();
    let key = format!("catalog:faculties:{level}:{campus}");
    cached(
        s,
        key,
        Duration::days(DROPDOWN_TTL_DAYS),
        force.unwrap_or(false),
        s.sia.faculties(&level, &campus),
    )
    .await
}

#[tauri::command]
pub async fn catalog_plans(
    state: State<'_, AppState>,
    level: String,
    campus: String,
    faculty: String,
    force: Option<bool>,
) -> CmdResult<Vec<DropdownOption>> {
    let s = state.inner();
    let key = format!("catalog:plans:{level}:{campus}:{faculty}");
    cached(
        s,
        key,
        Duration::days(DROPDOWN_TTL_DAYS),
        force.unwrap_or(false),
        s.sia.plans(&level, &campus, &faculty),
    )
    .await
}

#[derive(Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CareerCourses {
    pub career: CareerRef,
    pub courses: Vec<CourseSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCourses {
    #[serde(flatten)]
    pub listing: CareerCourses,
    /// The listing is a saved one past its time. The interface shows it and asks again with
    /// `force`, so the student does not wait for the SIA to see a list that rarely changes.
    pub stale: bool,
}

/// The course table of a career. Without `force` it answers with the saved listing even after it
/// expired, marked as stale; it only waits for the SIA when nothing is saved or `force` is set.
#[tauri::command]
pub async fn catalog_courses(
    state: State<'_, AppState>,
    career: CareerRef,
    force: Option<bool>,
) -> CmdResult<CatalogCourses> {
    let s = state.inner();
    let key = format!("catalog:courses:{}", career.key());
    if !force.unwrap_or(false) {
        if let Some(saved) = s.db().cache_entry::<CareerCourses>(&key)? {
            return Ok(CatalogCourses {
                listing: saved.value,
                stale: saved.is_expired,
            });
        }
    }
    let fetch = async {
        let listing = s.sia.list_courses(&career).await?;
        Ok(CareerCourses {
            career: listing.career,
            courses: listing.courses,
        })
    };
    let ttl = Duration::hours(COURSES_TTL_HOURS);
    let listing = fetch_and_store(s, &key, ttl, fetch).await?;
    Ok(CatalogCourses {
        listing,
        stale: false,
    })
}

#[tauri::command(async)]
pub fn sia_cancel(state: State<'_, AppState>) {
    state.cancel.cancel();
}
