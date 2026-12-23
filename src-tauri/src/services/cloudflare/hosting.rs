use serde::Deserialize;

use super::client::Cloudflare;
use crate::message::{Message, Result};
use crate::models::{DeployKind, Detection};

#[derive(Deserialize)]
struct WorkerDomain {
    hostname: String,
    service: String,
}

#[derive(Deserialize)]
struct Project {
    name: String,
    #[serde(default)]
    domains: Vec<String>,
}

#[derive(Deserialize)]
struct Zone {
    id: String,
}

#[derive(Deserialize)]
struct Route {
    pattern: String,
    script: Option<String>,
}

fn without_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// The host and its parents, longest first: `a.b.com` gives `a.b.com`, `b.com`.
fn zone_candidates(host: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(host), |name| name.split_once('.').map(|(_, parent)| parent))
        .filter(|name| name.contains('.'))
}

fn route_covers(pattern: &str, host: &str) -> bool {
    let target = pattern.split_once("://").map_or(pattern, |(_, rest)| rest).split('/').next().unwrap_or_default();
    match target.strip_prefix('*') {
        Some(suffix) => host.ends_with(suffix) || host == suffix.trim_start_matches('.'),
        None => without_www(target) == host,
    }
}

impl Cloudflare {
    /// Works out how a domain is hosted: Worker domain, Pages, Worker route, or none of these.
    pub async fn detect_hosting(&self, account: &str, domain: &str) -> Result<Detection> {
        let domain = domain.trim().to_lowercase();
        let host = without_www(&domain);
        let same = |other: &str| without_www(&other.to_lowercase()) == host;

        let path = ["accounts", account, "workers", "domains"];
        let domains: Vec<WorkerDomain> = self.get(&path, &[], "Workers Scripts: Read").await?;
        if let Some(found) = domains.into_iter().find(|d| same(&d.hostname)) {
            return Ok(detected(DeployKind::Worker, "detect.workerDomain", found.service));
        }

        let path = ["accounts", account, "pages", "projects"];
        let projects: Vec<Project> = self.list(&path, "Cloudflare Pages: Read").await?;
        if let Some(found) = projects.into_iter().find(|p| p.domains.iter().any(|d| same(d))) {
            return Ok(detected(DeployKind::Pages, "detect.pages", found.name));
        }

        let Some(zone) = self.zone(host).await? else {
            return Ok(monitor("detect.notInAccount"));
        };
        let routes: Vec<Route> = self.get(&["zones", &zone.id, "workers", "routes"], &[], "Workers Routes: Read").await?;
        let script = routes.into_iter().filter(|r| route_covers(&r.pattern, host)).find_map(|r| r.script);
        Ok(match script {
            Some(name) => detected(DeployKind::Worker, "detect.workerRoute", name),
            None => monitor("detect.nothingAttached"),
        })
    }

    async fn zone(&self, host: &str) -> Result<Option<Zone>> {
        for name in zone_candidates(host) {
            let zones: Vec<Zone> = self.get(&["zones"], &[("name", name)], "Zone: Read").await?;
            if let Some(zone) = zones.into_iter().next() {
                return Ok(Some(zone));
            }
        }
        Ok(None)
    }
}

fn detected(kind: DeployKind, key: &'static str, name: String) -> Detection {
    Detection { kind, note: Message::new(key).with("name", &name), cf_name: Some(name) }
}

fn monitor(key: &'static str) -> Detection {
    Detection { kind: DeployKind::Monitor, cf_name: None, note: Message::new(key) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::test_server::{serve, Route as TestRoute};

    const DOMAINS: &str = "/accounts/A/workers/domains";
    const PROJECTS: &str = "/accounts/A/pages/projects";

    fn ok(prefix: &'static str, result: &str) -> TestRoute {
        (prefix, 200, format!(r#"{{"success":true,"errors":[],"result":{result}}}"#))
    }

    async fn detect(routes: Vec<TestRoute>, domain: &str) -> Result<Detection> {
        Cloudflare::for_test(serve(routes).await).detect_hosting("A", domain).await
    }

    #[tokio::test]
    async fn finds_a_worker_domain() {
        let found = detect(vec![ok(DOMAINS, r#"[{"hostname":"x.com","service":"x"}]"#)], "www.X.com").await.unwrap();
        assert_eq!((found.kind, found.cf_name.as_deref()), (DeployKind::Worker, Some("x")));
    }

    #[tokio::test]
    async fn finds_a_pages_project() {
        let routes = vec![ok(DOMAINS, "[]"), ok(PROJECTS, r#"[{"name":"p","domains":["p.pages.dev","x.com"]}]"#)];
        let found = detect(routes, "x.com").await.unwrap();
        assert_eq!((found.kind, found.cf_name.as_deref()), (DeployKind::Pages, Some("p")));
    }

    #[tokio::test]
    async fn finds_a_worker_route_for_a_subdomain() {
        let routes = vec![
            ok(DOMAINS, "[]"),
            ok(PROJECTS, "[]"),
            ok("/zones?name=blog.x.com", "[]"),
            ok("/zones?name=x.com", r#"[{"id":"Z","name":"x.com"}]"#),
            ok("/zones/Z/workers/routes", r#"[{"pattern":"other.com/*","script":"o"},{"pattern":"blog.x.com/*","script":"w"}]"#),
        ];
        assert_eq!(detect(routes, "blog.x.com").await.unwrap().cf_name.as_deref(), Some("w"));
    }

    #[tokio::test]
    async fn falls_back_to_monitoring() {
        let found = detect(vec![ok(DOMAINS, "[]"), ok(PROJECTS, "[]"), ok("/zones", "[]")], "x.com").await.unwrap();
        assert_eq!((found.kind, found.note.key), (DeployKind::Monitor, "detect.notInAccount"));
    }

    #[tokio::test]
    async fn names_the_missing_permission() {
        let body = r#"{"success":false,"errors":[{"code":10000,"message":"Authentication error"}]}"#;
        let error = detect(vec![(DOMAINS, 403, body.into())], "x.com").await.unwrap_err();
        assert_eq!(error.key, "cloudflare.denied");
        assert_eq!(error.params["permission"], "Workers Scripts: Read");
    }

    #[test]
    fn matches_route_patterns() {
        assert!(route_covers("*x.com/*", "x.com"));
        assert!(route_covers("*.x.com/*", "blog.x.com"));
        assert!(route_covers("https://www.x.com/api", "x.com"));
        assert!(!route_covers("blog.x.com/*", "x.com"));
    }
}
