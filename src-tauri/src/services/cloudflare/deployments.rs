use chrono::{DateTime, Utc};
use serde::Deserialize;

use super::client::Cloudflare;
use crate::message::{Message, Result};
use crate::models::{Access, DeployKind, Deployment, Site};
use crate::services::wrangler::missing_permission;

#[derive(Deserialize)]
struct WorkerDeployments {
    #[serde(default)]
    deployments: Vec<WorkerDeployment>,
}

#[derive(Deserialize)]
struct WorkerDeployment {
    id: String,
    created_on: DateTime<Utc>,
    #[serde(default)]
    versions: Vec<WorkerVersion>,
}

#[derive(Deserialize)]
struct WorkerVersion {
    version_id: String,
}

#[derive(Deserialize)]
struct PagesDeployment {
    id: String,
    short_id: Option<String>,
    created_on: DateTime<Utc>,
}

#[derive(Deserialize)]
struct Project {
    production_branch: Option<String>,
}

#[derive(Deserialize)]
struct Script {
    id: String,
}

impl Cloudflare {
    pub async fn last_deployment(&self, account: &str, site: &Site) -> Result<Option<Deployment>> {
        let Some(name) = site.cf_name.as_deref() else {
            return Ok(None);
        };
        match site.deploy_kind {
            DeployKind::Monitor => Ok(None),
            DeployKind::Worker => {
                let path = ["accounts", account, "workers", "scripts", name, "deployments"];
                let found: WorkerDeployments = self.get(&path, &[], "Workers Scripts: Edit").await?;
                Ok(found.deployments.into_iter().next().map(|d| Deployment {
                    id: d.versions.into_iter().next().map_or(d.id, |v| v.version_id),
                    at: d.created_on,
                }))
            }
            DeployKind::Pages => {
                let path = ["accounts", account, "pages", "projects", name, "deployments"];
                let found: Vec<PagesDeployment> = self.get(&path, &[("env", "production")], "Cloudflare Pages: Read").await?;
                Ok(found
                    .into_iter()
                    .next()
                    .map(|d| Deployment { id: d.short_id.unwrap_or(d.id), at: d.created_on }))
            }
        }
    }

    /// Before publishing: can the token reach the site's Worker or Pages project? `Err` stops the
    /// publish.
    pub async fn check_publish_access(&self, account: &str, site: &Site) -> Result<Access> {
        let name = site.cf_name.as_deref().unwrap_or_default();
        let checked = match site.deploy_kind {
            DeployKind::Monitor => return Ok(Access::default()),
            DeployKind::Worker => self
                .get(&["accounts", account, "workers", "scripts"], &[], "")
                .await
                .map(|scripts: Vec<Script>| {
                    let exists = scripts.iter().any(|script| script.id == name);
                    let key = if exists { "log.workerFound" } else { "log.workerNew" };
                    Access { note: Some(Message::new(key).with("name", name)), production_branch: None }
                }),
            DeployKind::Pages => self
                .get(&["accounts", account, "pages", "projects", name], &[], "")
                .await
                .map(|project: Project| Access { note: None, production_branch: project.production_branch }),
        };
        match checked {
            Ok(access) => Ok(access),
            Err(e) if e.denied => Err(missing_permission(site.deploy_kind, account)),
            Err(e) if e.not_found && site.deploy_kind == DeployKind::Pages => {
                Err(Message::new("publish.noPagesProject").with("name", name))
            }
            // Network trouble and the like: let wrangler try and report.
            Err(_) => Ok(Access { note: Some(Message::new("log.accessUnchecked")), production_branch: None }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::publish::tests::site;
    use crate::services::test_server::serve;

    fn pages() -> Site {
        Site { deploy_kind: DeployKind::Pages, cf_name: Some("p".into()), ..site() }
    }

    #[tokio::test]
    async fn reads_the_latest_deployments() {
        let worker = r#"{"success":true,"result":{"deployments":[{"id":"d1","created_on":"2026-12-01T00:00:00Z","versions":[{"version_id":"v1"}]}]}}"#;
        let page = r#"{"success":true,"result":[{"id":"abc","short_id":"ab","created_on":"2026-12-02T00:00:00Z"}]}"#;
        let api = Cloudflare::for_test(
            serve(vec![
                ("/accounts/A/workers/scripts/s/deployments", 200, worker.into()),
                ("/accounts/A/pages/projects/p/deployments", 200, page.into()),
            ])
            .await,
        );
        assert_eq!(api.last_deployment("A", &site()).await.unwrap().unwrap().id, "v1");
        assert_eq!(api.last_deployment("A", &pages()).await.unwrap().unwrap().id, "ab");
    }

    #[tokio::test]
    async fn reads_the_live_branch_of_a_pages_project() {
        let project = r#"{"success":true,"result":{"name":"p","production_branch":"live"}}"#;
        let api = Cloudflare::for_test(serve(vec![("/accounts/A/pages/projects/p", 200, project.into())]).await);
        let access = api.check_publish_access("A", &pages()).await.unwrap();
        assert_eq!(access.production_branch.as_deref(), Some("live"));
    }

    #[tokio::test]
    async fn explains_missing_access() {
        let denied = r#"{"success":false,"errors":[{"code":10000,"message":"Authentication error"}]}"#;
        let api = Cloudflare::for_test(serve(vec![("/accounts/A/workers", 403, denied.into())]).await);
        assert_eq!(api.check_publish_access("A", &site()).await.unwrap_err().key, "publish.noWorkerPermission");
        assert_eq!(api.check_publish_access("A", &pages()).await.unwrap_err().key, "publish.noPagesProject");
    }
}
