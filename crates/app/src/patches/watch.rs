//! Not in the original: the official database watched while the app is open. The app updates
//! itself but the database only did from the Patches screen, so most players kept an old one.
//! Every [`CHECK_EVERY`] seconds, from the start, GitHub is asked for a newer version; a notice
//! offers it on any screen, also to who leaves the page open for days. It is never downloaded
//! unasked: it changes the teams of a new game.

use super::download::{self, Http};
use super::{Library, Location, Source, SourceList, Status, sleep, spawn};
use crate::glyphs;
use crate::notices::{self, Action, Kind, Notice, Request, Text};

/// An hour: GitHub answers 60 requests an hour without an account.
const CHECK_EVERY: u64 = 60 * 60;
/// The notices of the database: one at a time.
const TOPIC: &str = "database";

/// The official database of the list, when it is in use and downloaded.
fn official_in_use(list: &SourceList) -> Option<&Source> {
    list.sources.iter().find(|s| s.enabled && s.installed.is_some() && s.location.is_official())
}

/// Whether `latest` is not the version of the official database in use.
fn is_news(list: &SourceList, latest: &str) -> bool {
    official_in_use(list).and_then(|s| s.installed.as_ref()).is_some_and(|i| i.version.as_deref() != Some(latest))
}

/// The id of the notice of a version: closed, that version is not offered again.
fn notice_id(version: &str) -> String {
    format!("database:{version}")
}

fn offer(version: &str) -> Notice {
    Notice::new(Kind::Info, Text::key("notice-database-title"))
        .body(Text::key("notice-database-body"))
        .icon(glyphs::DATABASE)
        .action(Text::key("patches-update"), Action::App(Request::UpdateDatabase))
        .once(&notice_id(version))
        .about(TOPIC)
        .sticky()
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
                    this.check_official().await;
                    sleep(CHECK_EVERY).await;
                }
            });
        }
        self
    }

    fn downloading(&self, location: &Location) -> bool {
        self.job(location).is_some_and(|j| j.result.lock().is_ok_and(|r| r.is_none()))
    }

    async fn check_official(&self) {
        let Some(location) = self.list().as_ref().and_then(official_in_use).map(|s| s.location.clone()) else { return };
        let Location::GitHub { owner, repo } = &location else { return };
        let latest = match download::latest_version(&Http, owner, repo).await {
            Ok(latest) => latest,
            // offline, say: asked again at the next turn
            Err(e) => return log::info!("the official database was not checked: {e:?}"),
        };
        // the list again: it can have changed during the request
        let Some(list) = self.list() else { return };
        if self.downloading(&location) || official_in_use(&list).is_none() {
            return;
        }
        let news = is_news(&list, &latest);
        self.lock().status.insert(location.key(), if news { Status::UpdateAvailable } else { Status::UpToDate });
        if news {
            notices::push(offer(&latest));
        }
    }

    /// Updates the official database (the notice's button), telling how it goes in its place.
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

/// The version was installed, from the notice or from the Patches screen: it is no longer news.
pub(super) fn installed(location: &Location, version: Option<&str>) {
    if let Some(version) = version.filter(|_| location.is_official()) {
        notices::withdraw(&notice_id(version));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patches::Installed;

    fn list(enabled: bool, version: Option<&str>) -> SourceList {
        let mut list = SourceList::default();
        list.sources[0].enabled = enabled;
        let manifest = brasfoot_datapack::read::read_manifest(&{
            let mut tree = brasfoot_datapack::tree::MemTree::default();
            tree.insert("manifest.toml".to_owned(), b"format = 1\nid = \"a/b\"\nkind = \"base\"\nname = \"Fulano\"\n".to_vec());
            tree
        });
        list.sources[0].installed = version.map(|v| Installed { manifest: manifest.unwrap(), version: Some(v.to_owned()), chunks: Vec::new() });
        list
    }

    #[test]
    fn a_new_version_is_news_only_to_who_uses_the_official_database() {
        assert!(is_news(&list(true, Some("old")), "new"));
        assert!(!is_news(&list(true, Some("new")), "new"));
        assert!(!is_news(&list(false, Some("old")), "new"), "turned off");
        assert!(!is_news(&list(true, None), "new"), "never downloaded");
    }
}
