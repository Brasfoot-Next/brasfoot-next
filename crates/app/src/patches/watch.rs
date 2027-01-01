//! Not in the original: the official database kept current while the app is open. The app updates
//! itself but the database only did when asked, and who did not ask met clubs without crests (in
//! a room opened with a newer database, say). Every [`CHECK_EVERY`] seconds, from the start,
//! GitHub is asked for a newer version, which is downloaded (only the chunks that changed) with
//! its progress in a notice. A crest that is not found asks at once, and then the database is
//! downloaded even when this device never had it. The teams of a career do not change.

use super::download::{self, Http};
use super::{Library, Location, Source, SourceList, Status, sleep, spawn};
use crate::glyphs;
use crate::notices::{self, Action, Kind, Notice, Request, Text};

/// An hour: GitHub answers 60 requests an hour without an account.
const CHECK_EVERY: u64 = 60 * 60;
/// The wait before asking again for a crest's sake, after a failure (offline, say).
const RETRY: u64 = 60;
/// The notices of the database: one at a time.
const TOPIC: &str = "database";

/// The official database of the list, when it is in use: one turned off or removed stays so.
fn official_in_use(list: &SourceList) -> Option<&Source> {
    list.sources.iter().find(|s| s.enabled && s.location.is_official())
}

/// Whether the official database in use has to be downloaded to be at `latest`. One this device
/// never had only when a crest is missing (`wanted`).
fn is_news(list: &SourceList, latest: &str, wanted: bool) -> bool {
    official_in_use(list).is_some_and(|s| s.installed.as_ref().map_or(wanted, |i| i.version.as_deref() != Some(latest)))
}

impl Library {
    /// Starts to watch the official database, for as long as the app is open.
    pub fn watched(self) -> Self {
        // development: no notices from the network
        if std::env::var_os("BF_NO_FEED").is_none() {
            let this = self.clone();
            spawn(move || async move {
                loop {
                    while !this.ready() {
                        sleep(1).await;
                    }
                    // offline, say: asked again at the next turn
                    let _ = this.check_official(false).await;
                    sleep(CHECK_EVERY).await;
                }
            });
        }
        self
    }

    fn downloading(&self, location: &Location) -> bool {
        self.job(location).is_some_and(|j| j.result.lock().is_ok_and(|r| r.is_none()))
    }

    /// A club's crest is not in the database: the official one is checked now, once.
    pub(crate) fn crest_missing(&self) {
        {
            let mut s = self.lock();
            if self.detached || s.list.is_none() || s.composing || s.crest_sought {
                return;
            }
            s.crest_sought = true;
        }
        if std::env::var_os("BF_NO_FEED").is_some() {
            return;
        }
        let this = self.clone();
        spawn(move || async move {
            if this.check_official(true).await.is_err() {
                sleep(RETRY).await;
                this.lock().crest_sought = false;
            }
        });
    }

    /// Downloads the official database when there is a newer one. `Err` when GitHub did not answer.
    async fn check_official(&self, wanted: bool) -> Result<(), ()> {
        let Some(location) = self.list().as_ref().and_then(official_in_use).filter(|s| wanted || s.installed.is_some()).map(|s| s.location.clone()) else { return Ok(()) };
        let Location::GitHub { owner, repo } = &location else { return Ok(()) };
        let latest = download::latest_version(&Http, owner, repo).await.map_err(|e| log::info!("the official database was not checked: {e:?}"))?;
        // the list again: it can have changed during the request
        let Some(list) = self.list() else { return Ok(()) };
        if self.downloading(&location) || official_in_use(&list).is_none() {
            return Ok(());
        }
        if is_news(&list, &latest, wanted) {
            self.update_official();
        } else {
            self.lock().status.insert(location.key(), Status::UpToDate);
        }
        Ok(())
    }

    /// Updates the official database, telling how it goes in a notice.
    pub fn update_official(&self) {
        let Some(location) = self.list().as_ref().and_then(official_in_use).map(|s| s.location.clone()) else { return };
        self.install(&location);
        let Some(job) = self.job(&location) else { return };
        notices::push(Notice::new(Kind::Info, Text::key("notice-database-updating")).icon(glyphs::DATABASE).progress(job.progress.clone()).about(TOPIC).sticky());
        let this = self.clone();
        spawn(move || async move {
            let updated = loop {
                if let Some(result) = job.result.lock().ok().and_then(|r| r.clone()) {
                    break result.is_ok();
                }
                sleep(1).await;
            };
            // the pictures change once the database is put together again
            while !this.ready() {
                sleep(1).await;
            }
            notices::push(if updated {
                Notice::new(Kind::Success, Text::key("notice-database-updated")).body(Text::key("notice-database-updated-body")).about(TOPIC)
            } else {
                Notice::new(Kind::Error, Text::key("notice-database-failed"))
                    .body(Text::key("notice-database-failed-body"))
                    .action(Text::key("patches-retry"), Action::App(Request::UpdateDatabase))
                    .about(TOPIC)
                    .sticky()
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patches::Installed;

    fn list(enabled: bool, version: Option<&str>) -> SourceList {
        let mut list = SourceList::default();
        list.sources[0].enabled = enabled;
        let manifest = neofoot_datapack::read::read_manifest(&{
            let mut tree = neofoot_datapack::tree::MemTree::default();
            tree.insert("manifest.toml".to_owned(), b"format = 1\nid = \"a/b\"\nkind = \"base\"\nname = \"Fulano\"\n".to_vec());
            tree
        });
        list.sources[0].installed = version.map(|v| Installed { manifest: manifest.unwrap(), version: Some(v.to_owned()), chunks: Vec::new() });
        list
    }

    #[test]
    fn a_new_version_is_news_only_to_who_uses_the_official_database() {
        assert!(is_news(&list(true, Some("old")), "new", false));
        assert!(!is_news(&list(true, Some("new")), "new", true));
        assert!(!is_news(&list(false, Some("old")), "new", true), "turned off");
        assert!(!is_news(&list(true, None), "new", false), "never downloaded");
        assert!(is_news(&list(true, None), "new", true), "never downloaded, and a crest is missing");
    }
}
