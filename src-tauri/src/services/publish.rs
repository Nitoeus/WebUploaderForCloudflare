use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use tokio_util::sync::CancellationToken;

use super::runner::{Outcome, RunOptions, RunResult};
use super::wrangler;
use crate::message::{Message, Result};
use crate::models::{Access, DeployKind, HttpResult, PublishEvent, Site, Step, StepState};

const BUILD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const WHOAMI_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const DEPLOY_TIMEOUT: Duration = Duration::from_secs(20 * 60);
const VERIFY_ATTEMPTS: u32 = 3;

pub type Emit<'a> = &'a (dyn Fn(PublishEvent) + Send + Sync);

/// The outside world as the publish flow sees it; replaced in tests.
pub trait Environment: Sync {
    fn has_npx(&self) -> bool;
    fn run(&self, command: &str, options: RunOptions, on_line: &(dyn Fn(&str) + Send + Sync)) -> impl Future<Output = RunResult> + Send;
    fn check(&self, url: &str) -> impl Future<Output = HttpResult> + Send;
    /// `Err` stops the publish.
    fn check_access(&self, account: &str, site: &Site) -> impl Future<Output = Result<Access>> + Send;
}

pub struct Publisher<'a, E> {
    pub environment: E,
    pub site: &'a Site,
    pub token: Option<String>,
    pub account: Option<String>,
    pub cancel: CancellationToken,
    pub retry_delay: Duration,
    pub emit: Emit<'a>,
}

/// What a publish needs, checked before anything runs.
struct Plan {
    folder: PathBuf,
    token: String,
}

/// How far a publish got. The final message has already been sent as an event.
#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub deployed: bool,
    pub ok: bool,
}

impl<E: Environment> Publisher<'_, E> {
    /// build, deploy, verify. Stops at the first failing step.
    pub async fn publish(&self) -> Report {
        let mut deployed = false;
        let result = self.steps(&mut deployed).await;
        let ok = result.is_ok();
        let message = result.err().unwrap_or_else(|| Message::new("publish.success"));
        (self.emit)(PublishEvent::Done { ok, message });
        Report { deployed, ok }
    }

    async fn steps(&self, deployed: &mut bool) -> Result<()> {
        let plan = self.plan()?;
        if let Some(command) = &self.site.build_command {
            self.step(Step::Build, self.build(&plan, command)).await?;
        }
        self.step(Step::Deploy, self.deploy(&plan)).await?;
        *deployed = true;
        self.step(Step::Verify, self.verify()).await
    }

    fn plan(&self) -> Result<Plan> {
        let site = self.site;
        if site.deploy_kind == DeployKind::Monitor {
            return Err(Message::new("publish.monitorOnly"));
        }
        let folder = site.folder.as_deref().ok_or_else(|| Message::new("publish.noFolder"))?;
        if !Path::new(folder).is_dir() {
            return Err(Message::new("publish.folderMissing").with("folder", folder));
        }
        let name = site.cf_name.as_deref().unwrap_or_default();
        if !wrangler::is_valid_name(name) {
            return Err(Message::new("site.invalidName").with("name", name));
        }
        if !wrangler::is_safe_argument(site.output_dir()) {
            return Err(Message::new("site.invalidOutputDir"));
        }
        let token = self.token.clone().ok_or_else(|| Message::new("error.noToken"))?;
        if !self.environment.has_npx() {
            return Err(Message::new("publish.noNode"));
        }
        Ok(Plan { folder: folder.into(), token })
    }

    fn deploy_command(&self, production_branch: Option<String>) -> String {
        let name = self.site.cf_name.as_deref().unwrap_or_default();
        if self.site.deploy_kind != DeployKind::Pages {
            // --name wins over whatever name the folder's config holds.
            return format!("npx --yes wrangler deploy --name \"{name}\"");
        }
        let output = self.site.output_dir();
        let command = format!("npx --yes wrangler pages deploy \"{output}\" --project-name \"{name}\"");
        // Otherwise wrangler takes the folder's git branch, which may only make a preview.
        match production_branch.filter(|branch| wrangler::is_safe_argument(branch)) {
            Some(branch) => format!("{command} --branch \"{branch}\""),
            None => {
                self.note(Some(Message::new("log.branchUnknown")));
                command
            }
        }
    }

    async fn step(&self, step: Step, work: impl Future<Output = Result<()>>) -> Result<()> {
        (self.emit)(PublishEvent::Step { step, state: StepState::Run });
        let result = work.await;
        let state = if result.is_ok() { StepState::Ok } else { StepState::Fail };
        (self.emit)(PublishEvent::Step { step, state });
        result
    }

    async fn build(&self, plan: &Plan, command: &str) -> Result<()> {
        // The build runs project code, so it does not get the token.
        let (code, output) = self.run(plan, command, vec![], BUILD_TIMEOUT).await?;
        if code == 0 { Ok(()) } else { Err(wrangler::explain_build(&output)) }
    }

    async fn deploy(&self, plan: &Plan) -> Result<()> {
        let account = self.account.as_deref();
        let mut env = vec![("CLOUDFLARE_API_TOKEN", plan.token.clone())];
        if let Some(account) = account {
            env.push(("CLOUDFLARE_ACCOUNT_ID", account.to_owned()));
        }

        let (code, output) = self.run(plan, "npx --yes wrangler whoami", env.clone(), WHOAMI_TIMEOUT).await?;
        if let Some(problem) = wrangler::whoami_problem(code, &output, account) {
            return Err(problem);
        }
        let access = match account {
            Some(account) => self.environment.check_access(account, self.site).await?,
            None => Access::default(),
        };
        self.note(access.note);
        if self.site.deploy_kind == DeployKind::Worker {
            let written = wrangler::ensure_config(&plan.folder, self.site, account, Utc::now().date_naive());
            self.note(written.map_err(|e| Message::new("publish.configFailed").with("detail", e))?);
        }

        let command = self.deploy_command(access.production_branch);
        let (code, output) = self.run(plan, &command, env, DEPLOY_TIMEOUT).await?;
        if code == 0 {
            return Ok(());
        }
        Err(wrangler::explain_deploy(&output, self.site.deploy_kind, account.unwrap_or("?")))
    }

    async fn verify(&self) -> Result<()> {
        let paths = if self.site.check_paths.is_empty() { &["/".to_owned()][..] } else { &self.site.check_paths };
        for path in paths {
            let url = format!("https://{}/{}", self.site.host(), path.trim_start_matches('/'));
            tokio::select! {
                result = self.verify_page(&url) => result?,
                _ = self.cancel.cancelled() => return Err(Message::new("publish.verifyCancelled")),
            }
        }
        Ok(())
    }

    async fn verify_page(&self, url: &str) -> Result<()> {
        let mut attempt = 1;
        loop {
            let result = self.environment.check(url).await;
            let answer = result.status.map_or_else(|| "-".into(), |status| status.to_string());
            if result.ok {
                self.log(&format!("✓ {url} → {answer} ({} ms)", result.ms));
                return Ok(());
            }
            self.log(&format!("✗ {url} → {answer} ({attempt}/{VERIFY_ATTEMPTS})"));
            if attempt == VERIFY_ATTEMPTS {
                return Err(match result.status {
                    Some(status) => Message::new("publish.pageStatus").with("url", url).with("status", status),
                    None => Message::new("publish.pageUnreachable").with("url", url),
                });
            }
            attempt += 1;
            tokio::time::sleep(self.retry_delay).await;
        }
    }

    /// Runs one command in the site's folder and returns its exit code and output.
    async fn run(&self, plan: &Plan, command: &str, env: Vec<(&'static str, String)>, timeout: Duration) -> Result<(i32, String)> {
        if self.cancel.is_cancelled() {
            return Err(Message::new("publish.cancelled"));
        }
        self.log(&format!("> {command}"));
        let options = RunOptions {
            cwd: plan.folder.clone(),
            env,
            secrets: vec![plan.token.clone()],
            timeout,
            cancel: self.cancel.clone(),
        };
        let result = self.environment.run(command, options, &|line| self.log(line)).await;
        match result.outcome {
            Outcome::Exited(code) => Ok((code, result.output)),
            Outcome::Cancelled => Err(Message::new("publish.cancelled")),
            Outcome::TimedOut => Err(Message::new("publish.timedOut").with("minutes", timeout.as_secs() / 60)),
        }
    }

    fn log(&self, line: &str) {
        (self.emit)(PublishEvent::Log { line: line.to_owned() });
    }

    fn note(&self, message: Option<Message>) {
        if let Some(message) = message {
            (self.emit)(PublishEvent::Note { message });
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Mutex;

    pub fn site() -> Site {
        Site {
            id: "s".into(),
            name: "s".into(),
            domains: vec!["s.com".into()],
            folder: None,
            build_command: Some("npm run build".into()),
            output_dir: Some("dist".into()),
            deploy_kind: DeployKind::Worker,
            cf_name: Some("s".into()),
            check_paths: vec!["/".into(), "/a".into()],
            last_publish_at: None,
        }
    }

    /// Fake world: a command containing `fail_on` exits with 1 and `output`.
    #[derive(Default)]
    struct Fake {
        no_node: bool,
        fail_on: Option<(&'static str, &'static str)>,
        denied: bool,
        branch: Option<&'static str>,
        page_status: Option<u16>,
        cancel_during: Option<(&'static str, CancellationToken)>,
        commands: Mutex<Vec<(String, Vec<&'static str>)>>,
        checked: Mutex<Vec<String>>,
    }

    impl Environment for &Fake {
        fn has_npx(&self) -> bool {
            !self.no_node
        }

        async fn run(&self, command: &str, options: RunOptions, _: &(dyn Fn(&str) + Send + Sync)) -> RunResult {
            let names = options.env.iter().map(|(name, _)| *name).collect();
            self.commands.lock().unwrap().push((command.to_owned(), names));
            if let Some((part, cancel)) = &self.cancel_during {
                if command.contains(part) {
                    cancel.cancel();
                    return RunResult { outcome: Outcome::Cancelled, output: String::new() };
                }
            }
            match self.fail_on {
                Some((part, output)) if command.contains(part) => {
                    RunResult { outcome: Outcome::Exited(1), output: output.into() }
                }
                _ => RunResult { outcome: Outcome::Exited(0), output: String::new() },
            }
        }

        async fn check(&self, url: &str) -> HttpResult {
            self.checked.lock().unwrap().push(url.to_owned());
            let status = self.page_status.unwrap_or(200);
            HttpResult { ok: status == 200, status: Some(status), ms: 5, error: None }
        }

        async fn check_access(&self, account: &str, site: &Site) -> Result<Access> {
            if self.denied {
                return Err(wrangler::missing_permission(site.deploy_kind, account));
            }
            Ok(Access { note: None, production_branch: self.branch.map(Into::into) })
        }
    }

    impl Fake {
        fn commands(&self) -> Vec<String> {
            self.commands.lock().unwrap().iter().map(|(command, _)| command.clone()).collect()
        }
    }

    struct Published {
        report: Report,
        events: Vec<PublishEvent>,
        folder: tempfile::TempDir,
    }

    impl Published {
        fn message(&self) -> &'static str {
            match self.events.last() {
                Some(PublishEvent::Done { message, .. }) => message.key,
                other => panic!("the last event must be done, got {other:?}"),
            }
        }
    }

    async fn publish_with(fake: &Fake, change: impl FnOnce(&mut Site), token: Option<&str>) -> Published {
        let folder = tempfile::tempdir().unwrap();
        let mut site = Site { folder: Some(folder.path().display().to_string()), ..site() };
        change(&mut site);
        let events = Mutex::new(vec![]);
        let cancel = fake.cancel_during.as_ref().map(|(_, c)| c.clone()).unwrap_or_default();
        let report = Publisher {
            environment: fake,
            site: &site,
            token: token.map(Into::into),
            account: Some("A".into()),
            cancel,
            retry_delay: Duration::ZERO,
            emit: &|event| events.lock().unwrap().push(event),
        }
        .publish()
        .await;
        Published { report, events: events.into_inner().unwrap(), folder }
    }

    async fn publish(fake: &Fake) -> Published {
        publish_with(fake, |_| {}, Some("t")).await
    }

    #[tokio::test]
    async fn runs_every_step_in_order() {
        let fake = Fake::default();
        let done = publish(&fake).await;
        assert_eq!(done.report, Report { deployed: true, ok: true });
        assert_eq!(done.message(), "publish.success");
        assert_eq!(
            *fake.commands.lock().unwrap(),
            [
                ("npm run build".into(), vec![]),
                ("npx --yes wrangler whoami".into(), vec!["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"]),
                (
                    "npx --yes wrangler deploy --name \"s\"".to_string(),
                    vec!["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"]
                ),
            ]
        );
        assert_eq!(*fake.checked.lock().unwrap(), ["https://s.com/", "https://s.com/a"]);
        assert!(done.folder.path().join("wrangler.jsonc").exists());
    }

    #[tokio::test]
    async fn refuses_to_start_when_something_is_missing() {
        type Change = fn(&mut Site);
        let cases: [(Change, Option<&str>, &str); 6] = [
            (|s| s.folder = Some("C:/no/such/folder".into()), Some("t"), "publish.folderMissing"),
            (|s| s.folder = None, Some("t"), "publish.noFolder"),
            (|s| s.deploy_kind = DeployKind::Monitor, Some("t"), "publish.monitorOnly"),
            (|s| s.cf_name = Some("a\" & del x".into()), Some("t"), "site.invalidName"),
            (|s| s.output_dir = Some("x\" & del x".into()), Some("t"), "site.invalidOutputDir"),
            (|_| {}, None, "error.noToken"),
        ];
        for (change, token, expected) in cases {
            let fake = Fake::default();
            let done = publish_with(&fake, change, token).await;
            assert_eq!(done.message(), expected);
            assert!(!done.report.ok && fake.commands().is_empty());
        }
        let fake = Fake { no_node: true, ..Default::default() };
        assert_eq!(publish(&fake).await.message(), "publish.noNode");
        assert!(fake.commands().is_empty());
    }

    #[tokio::test]
    async fn does_not_deploy_after_a_failed_build() {
        let fake = Fake { fail_on: Some(("build", "a.ts(1,1): error TS2322")), ..Default::default() };
        let done = publish(&fake).await;
        assert_eq!(done.message(), "publish.typescript");
        assert_eq!(fake.commands().len(), 1);
        assert!(done.events.contains(&PublishEvent::Step { step: Step::Build, state: StepState::Fail }));
    }

    #[tokio::test]
    async fn does_not_deploy_without_permission() {
        let fake = Fake { denied: true, ..Default::default() };
        assert_eq!(publish(&fake).await.message(), "publish.noWorkerPermission");
        assert!(!fake.commands().iter().any(|c| c.contains("deploy")));
    }

    #[tokio::test]
    async fn explains_a_rejected_deploy() {
        let fake = Fake { fail_on: Some(("deploy", "No access to the specified resource.")), ..Default::default() };
        let done = publish(&fake).await;
        assert_eq!(done.message(), "publish.noWorkerPermission");
        assert!(!done.report.deployed);
    }

    #[tokio::test]
    async fn publishes_pages_without_a_wrangler_config() {
        let fake = Fake { branch: Some("live"), ..Default::default() };
        let done = publish_with(&fake, |s| s.deploy_kind = DeployKind::Pages, Some("t")).await;
        assert_eq!(
            fake.commands()[2],
            "npx --yes wrangler pages deploy \"dist\" --project-name \"s\" --branch \"live\""
        );
        assert!(!done.folder.path().join("wrangler.jsonc").exists());
    }

    #[tokio::test]
    async fn tells_when_the_live_branch_is_unknown_or_unsafe() {
        for branch in [None, Some("a\" & del x")] {
            let fake = Fake { branch, ..Default::default() };
            let done = publish_with(&fake, |s| s.deploy_kind = DeployKind::Pages, Some("t")).await;
            assert_eq!(fake.commands()[2], "npx --yes wrangler pages deploy \"dist\" --project-name \"s\"");
            assert!(done.events.contains(&PublishEvent::Note { message: Message::new("log.branchUnknown") }));
        }
    }

    #[tokio::test]
    async fn a_failing_page_still_counts_as_deployed() {
        let fake = Fake { page_status: Some(404), ..Default::default() };
        let done = publish(&fake).await;
        assert_eq!(done.message(), "publish.pageStatus");
        assert_eq!(done.report, Report { deployed: true, ok: false });
        assert_eq!(fake.checked.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn cancelling_stops_the_remaining_steps() {
        let fake = Fake { cancel_during: Some(("build", CancellationToken::new())), ..Default::default() };
        let done = publish(&fake).await;
        assert_eq!(done.message(), "publish.cancelled");
        assert_eq!(fake.commands().len(), 1);
    }
}
