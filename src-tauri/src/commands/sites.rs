use std::path::Path;

use serde::Serialize;
use tauri::State;

use crate::message::{Message, Result};
use crate::models::{Changes, DeployKind, Deployment, Detection, Settings, Site, SiteStatus};
use crate::services::{checks, domain, wrangler};
use crate::state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    sites: Vec<Site>,
    settings: Settings,
    has_token: bool,
}

#[tauri::command]
pub fn get_state(state: State<'_, AppState>) -> Result<Snapshot> {
    let data = state.data()?;
    Ok(Snapshot { sites: data.sites, settings: data.settings, has_token: state.token().is_some() })
}

#[tauri::command]
pub fn save_site(state: State<'_, AppState>, mut site: Site) -> Result<()> {
    validate(&site)?;
    state.update(|data| {
        match data.sites.iter_mut().find(|known| known.id == site.id) {
            Some(known) => {
                // The form may be older than the last publish.
                site.last_publish_at = known.last_publish_at;
                *known = site;
            }
            None => data.sites.push(site),
        }
        Ok(())
    })
}


fn validate(site: &Site) -> Result<()> {
    if site.domains.is_empty() {
        return Err(Message::new("site.noDomain"));
    }
    if let Some(bad) = site.domains.iter().find(|domain| domain::to_ascii(domain).is_none()) {
        return Err(Message::new("site.invalidDomain").with("domain", bad));
    }
    if site.deploy_kind == DeployKind::Monitor {
        return Ok(());
    }
    if site.folder.is_none() {
        return Err(Message::new("site.noFolder"));
    }
    let name = site.cf_name.as_deref().unwrap_or_default();
    if !wrangler::is_valid_name(name) {
        return Err(Message::new("site.invalidName").with("name", name));
    }
    if !wrangler::is_safe_argument(site.output_dir()) {
        return Err(Message::new("site.invalidOutputDir"));
    }
    Ok(())
}

#[tauri::command]
pub fn remove_site(state: State<'_, AppState>, id: String) -> Result<()> {
    if state.is_publishing(&id) {
        return Err(Message::new("error.sitePublishing"));
    }
    state.update(|data| {
        data.sites.retain(|site| site.id != id);
        Ok(())
    })
}

#[tauri::command]
pub async fn site_status(state: State<'_, AppState>, id: String) -> Result<SiteStatus> {
    let site = state.site(&id)?;
    let url = format!("https://{}/", site.host());
    let (http, cert_expiry, deployment) = tokio::join!(
        state.checker.check(&url),
        state.checker.certificate_expiry(site.host()),
        last_deployment(&state, &site),
    );
    let (last_deploy, last_deploy_error) = match deployment {
        Ok(found) => (found, None),
        Err(message) => (None, Some(message)),
    };
    let folder = site.folder.as_deref().map(Path::new);
    let folder_missing = folder.is_some_and(|folder| !folder.is_dir());
    let changes = match folder {
        Some(folder) if !folder_missing => Some(unpublished_changes(folder, &site, &last_deploy).await),
        _ => None,
    };
    Ok(SiteStatus { http, cert_expiry, last_deploy, last_deploy_error, changes, folder_missing })
}

async fn unpublished_changes(folder: &Path, site: &Site, last_deploy: &Option<Deployment>) -> Changes {
    let since = site.last_publish_at.max(last_deploy.as_ref().map(|deploy| deploy.at));
    checks::local_changes(folder, since).await
}

async fn last_deployment(state: &AppState, site: &Site) -> Result<Option<Deployment>> {
    if site.deploy_kind == DeployKind::Monitor || state.token().is_none() {
        return Ok(None);
    }
    let cloudflare = state.cloudflare()?;
    let account = state.account_id(&cloudflare).await?;
    cloudflare.last_deployment(&account, site).await
}

#[tauri::command]
pub async fn detect_hosting(state: State<'_, AppState>, domain: String) -> Result<Detection> {
    let host = domain::to_ascii(&domain)
        .ok_or_else(|| Message::new("site.invalidDomain").with("domain", &domain))?;
    let cloudflare = state.cloudflare()?;
    let account = state.account_id(&cloudflare).await?;
    cloudflare.detect_hosting(&account, &host).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::publish::tests::site;

    #[test]
    fn validates_sites() {
        let good = Site { folder: Some("C:/x".into()), ..site() };
        assert!(validate(&good).is_ok());
        assert!(validate(&Site { domains: vec!["çiçek.com".into()], ..good.clone() }).is_ok());
        let key = |site: Site| validate(&site).unwrap_err().key;
        assert_eq!(key(Site { domains: vec![], ..good.clone() }), "site.noDomain");
        assert_eq!(key(Site { domains: vec!["a b.com".into()], ..good.clone() }), "site.invalidDomain");
        assert_eq!(key(Site { domains: vec!["x@evil.com".into()], ..good.clone() }), "site.invalidDomain");
        assert_eq!(key(Site { folder: None, ..good.clone() }), "site.noFolder");
        assert_eq!(key(Site { cf_name: None, ..good }), "site.invalidName");
        let monitor = Site { deploy_kind: DeployKind::Monitor, cf_name: None, ..site() };
        assert!(validate(&monitor).is_ok());
    }
}
