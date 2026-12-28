//! The list on GitHub for a repository whose cached list is cut off: with
//! drafts, labels or sort set, the cache would leave matches out (the web's
//! `searchPrs`). And telling the server a pull request is about to exist.

use gpui::Context;
use nerve_client::contracts::operations::{GithubPrExpect, GithubPrList};
use nerve_client::contracts::{GithubPr, GithubPrExpectRequest, GithubPrListParams};
use serde_json::json;

use super::PrModel;
use super::filters::FilterConfig;

pub(super) struct Search {
    filters: FilterConfig,
    pub prs: Vec<GithubPr>,
    loading: bool,
    /// The repository's snapshot changed since.
    pub stale: bool,
}

impl PrModel {
    /// The project's filters, when they narrow or reorder the list.
    pub(super) fn narrowing(&self) -> Option<FilterConfig> {
        let preferences = self.preferences.get(self.project.as_ref()?)?;
        let filters = preferences.filters.normalized();
        (filters != FilterConfig::default()).then_some(filters)
    }

    /// Asks GitHub for every cut-off repository whose answer is missing or
    /// old.
    pub(super) fn search_truncated(&mut self, cx: &mut Context<Self>) {
        let (Some(project), Some(filters)) = (self.project.clone(), self.narrowing()) else {
            return;
        };
        let wanted: Vec<String> = self
            .groups
            .iter()
            .map(|g| g.repository.clone())
            .filter(|repo| self.snapshot(repo).is_some_and(|s| s.truncated))
            .filter(|repo| {
                self.searches
                    .get(repo)
                    .is_none_or(|s| s.filters != filters || (s.stale && !s.loading))
            })
            .collect();
        for repo in wanted {
            let search = self.searches.entry(repo.clone()).or_insert_with(|| Search {
                filters: filters.clone(),
                prs: Vec::new(),
                loading: false,
                stale: false,
            });
            if search.filters != filters {
                search.filters = filters.clone();
                search.prs.clear();
            }
            search.loading = true;
            search.stale = false;
            let params = serde_json::from_value::<GithubPrListParams>(json!({
                "projectId": project,
                "repo": repo,
                "filters": {
                    "author": "any",
                    "reviewRequested": false,
                    "title": "",
                    "drafts": filters.drafts,
                    "sort": filters.sort,
                    "labels": filters.labels,
                },
            }));
            let params = match params {
                Ok(params) => params,
                Err(e) => {
                    tracing::warn!("github.pr.list: {e}");
                    continue;
                }
            };
            let (workbench, project, asked) =
                (self.workbench.clone(), project.clone(), filters.clone());
            cx.spawn(async move |this, cx| {
                let reply = workbench.request::<GithubPrList>(&params).await;
                let _ = this.update(cx, |this, cx| {
                    if this.project.as_ref() != Some(&project) {
                        return;
                    }
                    let Some(search) = this.searches.get_mut(&repo) else {
                        return;
                    };
                    if search.filters != asked {
                        return;
                    }
                    search.loading = false;
                    match reply {
                        Ok(reply) => search.prs = reply.prs,
                        Err(e) => tracing::warn!("github.pr.list: {e}"),
                    }
                    // What changed while it ran is asked for again.
                    this.search_truncated(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// `branch` of `repo` is about to get a pull request: the server looks
    /// for it sooner.
    pub fn expect(&mut self, repo: &str, branch: &str, cx: &mut Context<Self>) {
        let Some(project_id) = self.project.clone() else {
            return;
        };
        let workbench = self.workbench.clone();
        let params = GithubPrExpectRequest {
            project_id,
            repo: repo.to_string(),
            branch: branch.to_string(),
        };
        cx.spawn(async move |_, _| {
            if let Err(e) = workbench.request::<GithubPrExpect>(&params).await {
                tracing::debug!("github.pr.expect: {e}");
            }
        })
        .detach();
    }
}
