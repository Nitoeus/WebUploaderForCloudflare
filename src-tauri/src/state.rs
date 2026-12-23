use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio_util::sync::CancellationToken;

use crate::message::{Message, Result};
use crate::models::{Account, AppData, Settings, Site};
use crate::services::checks::Checker;
use crate::services::cloudflare::Cloudflare;
use crate::services::{secrets, store};

pub struct AppState {
    data_dir: PathBuf,
    /// `None` until the file could be read; see `with_data`.
    data: Mutex<Option<AppData>>,
    token: Mutex<Option<String>>,
    running: Mutex<HashMap<String, CancellationToken>>,
    http: reqwest::Client,
    pub checker: Checker,
}

/// A poisoned lock only means another command panicked; the data itself is replaced as a whole.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> io::Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        let http = Cloudflare::http_client().map_err(io::Error::other)?;
        let checker = Checker::new().map_err(io::Error::other)?;
        Ok(Self {
            data: Mutex::new(store::load(&data_dir).ok()),
            token: Mutex::new(secrets::load(&data_dir)),
            running: Mutex::default(),
            data_dir,
            http,
            checker,
        })
    }

    /// Gives access to the data, reading the file first if that failed before. While it stays
    /// unreadable every use fails, so the saved list cannot be replaced by an empty one.
    fn with_data<T>(&self, action: impl FnOnce(&mut AppData) -> Result<T>) -> Result<T> {
        let mut data = lock(&self.data);
        if data.is_none() {
            let loaded = store::load(&self.data_dir);
            *data = Some(loaded.map_err(|e| Message::new("error.dataUnreadable").with("detail", e))?);
        }
        action(data.as_mut().expect("loaded above"))
    }

    pub fn data(&self) -> Result<AppData> {
        self.with_data(|data| Ok(data.clone()))
    }

    pub fn settings(&self) -> Result<Settings> {
        self.with_data(|data| Ok(data.settings.clone()))
    }

    pub fn site(&self, id: &str) -> Result<Site> {
        self.with_data(|data| {
            let site = data.sites.iter().find(|site| site.id == id);
            site.cloned().ok_or_else(|| Message::new("error.siteNotFound"))
        })
    }

    /// Changes the data and saves it. Memory keeps the old data when the file cannot be written.
    pub fn update<T>(&self, change: impl FnOnce(&mut AppData) -> Result<T>) -> Result<T> {
        self.with_data(|data| {
            let mut next = data.clone();
            let value = change(&mut next)?;
            store::save(&self.data_dir, &next)
                .map_err(|e| Message::new("error.saveFailed").with("detail", e))?;
            *data = next;
            Ok(value)
        })
    }

    pub fn update_site(&self, id: &str, change: impl FnOnce(&mut Site)) -> Result<()> {
        self.update(|data| {
            let site = data.sites.iter_mut().find(|site| site.id == id);
            change(site.ok_or_else(|| Message::new("error.siteNotFound"))?);
            Ok(())
        })
    }

    pub fn token(&self) -> Option<String> {
        lock(&self.token).clone()
    }

    pub fn set_token(&self, token: Option<String>) -> Result<()> {
        match &token {
            Some(value) => secrets::save(&self.data_dir, value),
            None => secrets::clear(&self.data_dir),
        }
        .map_err(|e| Message::new("error.tokenStorage").with("detail", e))?;
        *lock(&self.token) = token;
        // The old account may not belong to the new token.
        self.update(|data| {
            data.settings.account_id = None;
            Ok(())
        })
    }

    pub fn cloudflare(&self) -> Result<Cloudflare> {
        let token = self.token().ok_or_else(|| Message::new("error.noToken"))?;
        Ok(Cloudflare::new(self.http.clone(), token))
    }

    /// The chosen account, or the token's first one, which is then remembered.
    pub async fn account_id(&self, cloudflare: &Cloudflare) -> Result<String> {
        if let Some(id) = self.settings()?.account_id {
            return Ok(id);
        }
        let Account { id, .. } = cloudflare.accounts().await?.remove(0);
        // Ignore the answer when the token was replaced while waiting for it.
        if self.token().as_deref() == Some(cloudflare.token()) {
            self.update(|data| {
                data.settings.account_id = Some(id.clone());
                Ok(())
            })?;
        }
        Ok(id)
    }

    /// Marks a site as publishing. `None` when it already is.
    pub fn start_publish(&self, id: &str) -> Option<RunGuard<'_>> {
        let mut running = lock(&self.running);
        if running.contains_key(id) {
            return None;
        }
        let cancel = CancellationToken::new();
        running.insert(id.to_owned(), cancel.clone());
        Some(RunGuard { state: self, id: id.to_owned(), cancel })
    }

    pub fn is_publishing(&self, id: &str) -> bool {
        lock(&self.running).contains_key(id)
    }

    pub fn is_any_publishing(&self) -> bool {
        !lock(&self.running).is_empty()
    }

    pub fn cancel_publish(&self, id: &str) {
        if let Some(cancel) = lock(&self.running).get(id) {
            cancel.cancel();
        }
    }
}

/// Clears the "publishing" mark when dropped, however the publish ends.
pub struct RunGuard<'a> {
    state: &'a AppState,
    id: String,
    pub cancel: CancellationToken,
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        lock(&self.state.running).remove(&self.id);
    }
}
